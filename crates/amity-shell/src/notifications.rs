//! The session's notification service: applications send their notifications to the
//! shell through D-Bus, as the freedesktop.org notification specification says
//! (`org.freedesktop.Notifications` at `/org/freedesktop/Notifications`). They are
//! shown as the shell's own (design screenshot 01) and kept in the notification centre
//! (09). What the user does with one is sent back: an action's key, or that it was
//! closed.
//!
//! Without a session bus, or when another program already shows the session's
//! notifications, the service is not there and the shell says why in its log.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

use iced::futures::{channel::mpsc, SinkExt, Stream, StreamExt};
use zbus::{interface, object_server::SignalEmitter, zvariant::OwnedValue};

/// Where the service is served and the name it has on the bus.
pub const PATH: &str = "/org/freedesktop/Notifications";
const NAME: &str = "org.freedesktop.Notifications";
/// The shell's own name and object on the session bus: what applications' services say
/// when they end (their `ExecStopPost`, `amity_apps::launch`).
const SHELL_NAME: &str = "org.amityos.Shell";
const SHELL_PATH: &str = "/org/amityos/Shell";
/// The desktop portal's back end for the Access dialog (permission prompts).
const PORTAL_NAME: &str = "org.freedesktop.impl.portal.desktop.amity";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// How much of a notification is kept: no application can fill the shell's memory.
const SUMMARY: usize = 200;
const BODY: usize = 1000;
const ACTIONS: usize = 8;

/// A notification an application sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNotification {
    /// The number the service gave it, which the application refers to it by.
    pub id: u32,
    /// Whether it takes the place of one shown before under the same number.
    pub replaces: bool,
    /// The application's name as it gives it ("Files"); may be empty.
    pub app: String,
    pub summary: String,
    /// Its text, without the markup the specification allows (the service does not say
    /// it understands markup, but some applications send it anyway).
    pub body: String,
    /// The actions it offers: the key sent back, and the words on its button.
    pub actions: Vec<(String, String)>,
    /// 0 low, 1 normal, 2 critical.
    pub urgency: u8,
    /// Its category, as the specification names them ("transfer.complete",
    /// "network.error"); empty when it says none.
    pub category: String,
    /// Whether it stays after an action was pressed (`resident`).
    pub resident: bool,
    /// How long it stays at the top right: `None` until it is taken away (critical ones,
    /// and those that ask for that with 0), else what it asks for or 8 seconds.
    pub shown_for: Option<Duration>,
}

/// What the service tells the shell.
#[derive(Clone, Debug)]
pub enum Event {
    /// The service is on the bus; signals go out through this connection.
    Ready(zbus::Connection),
    /// It could not be served, and why.
    Unavailable(String),
    Notify(AppNotification),
    /// An application took one of its notifications back.
    Close(u32),
    /// An application's service ended.
    AppEnded(crate::crash::Ended),
    /// Something to install: a `.flatpakref` file, `remote/id` or an application's id.
    Install(String),
    /// A permission prompt the desktop portal asks for; it waits for the answer.
    Access(std::sync::Arc<AccessAsk>),
    /// What would be lost by signing out or shutting down (design screenshot 14): one of
    /// AmityOS's own applications has a document with changes (it can be asked to save it),
    /// or an application holds back signing out through the desktop portal (with its
    /// reason). `key` names it: the application's bus name and the document, or the
    /// portal's request.
    Unsaved(Unsaved),
    /// What was named so is no longer: saved, or the hold let go.
    Kept(String),
    /// An application asks which file to open or where to save (design screenshot 21);
    /// it waits for the answer.
    Choose(std::sync::Arc<ChooseAsk>),
    /// The portal took back the request of that handle (the application no longer waits).
    ChooseClosed(String),
}

/// A request of the desktop portal's file chooser.
#[derive(Debug)]
pub struct ChooseAsk {
    pub handle: String,
    pub app_id: String,
    pub request: crate::chooser::Request,
    reply: std::sync::Mutex<Option<iced::futures::channel::oneshot::Sender<Chosen>>>,
}

/// The answer to the file chooser: 0 with the files and the kind of file chosen, 1 when
/// the user cancelled, 2 when it could not be asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub code: u32,
    pub paths: Vec<std::path::PathBuf>,
    pub filter: Option<usize>,
}

impl ChooseAsk {
    /// Gives the answer to the portal (once).
    pub fn answer(&self, chosen: Chosen) {
        if let Some(reply) = self.reply.lock().ok().and_then(|mut reply| reply.take()) {
            let _ = reply.send(chosen);
        }
    }

    pub fn cancel(&self) {
        self.answer(Chosen {
            code: 1,
            paths: Vec::new(),
            filter: None,
        });
    }
}

/// The portal's request object of a file chooser that waits: closed, it is taken back.
struct ChooserRequest {
    events: mpsc::UnboundedSender<Event>,
    handle: String,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl ChooserRequest {
    async fn close(&self) {
        let _ = self
            .events
            .unbounded_send(Event::ChooseClosed(self.handle.clone()));
    }
}

/// An option of a portal request, of the type asked for.
fn option<T>(options: &std::collections::HashMap<String, OwnedValue>, name: &str) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    options
        .get(name)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| T::try_from(value).ok())
}

/// The kinds of file of a portal request: `a(sa(us))`, 0 for a glob and 1 for a MIME type.
fn filters_of(value: Vec<(String, Vec<(u32, String)>)>) -> Vec<crate::chooser::Filter> {
    value
        .into_iter()
        .take(32)
        .map(|(name, patterns)| {
            let mut filter = crate::chooser::Filter {
                name: name.chars().take(80).collect(),
                ..Default::default()
            };
            for (kind, pattern) in patterns.into_iter().take(32) {
                match kind {
                    0 => filter.globs.push(pattern),
                    _ => filter.mimes.push(pattern),
                }
            }
            filter
        })
        .collect()
}

/// The desktop portal's back end for opening and saving files: the shell's dialog.
struct FileChooserService {
    events: mpsc::UnboundedSender<Event>,
}

impl FileChooserService {
    async fn choose(
        &self,
        server: &zbus::ObjectServer,
        handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        title: String,
        options: std::collections::HashMap<String, OwnedValue>,
        mode: crate::chooser::Mode,
    ) -> (u32, std::collections::HashMap<String, OwnedValue>) {
        use crate::chooser::{path_from_bytes, Mode};
        let filters = option::<Vec<(String, Vec<(u32, String)>)>>(&options, "filters")
            .map(filters_of)
            .unwrap_or_default();
        let current = option::<(String, Vec<(u32, String)>)>(&options, "current_filter")
            .and_then(|current| filters_of(vec![current]).pop());
        let mut filters = filters;
        let filter = match current {
            Some(current) => match filters.iter().position(|filter| filter.name == current.name) {
                Some(index) => Some(index),
                None => {
                    filters.insert(0, current);
                    Some(0)
                }
            },
            None => None,
        };
        let file = option::<Vec<u8>>(&options, "current_file").and_then(|bytes| path_from_bytes(&bytes));
        let folder = option::<Vec<u8>>(&options, "current_folder")
            .and_then(|bytes| path_from_bytes(&bytes))
            .or_else(|| {
                file.as_ref()
                    .and_then(|file| file.parent().map(|parent| parent.to_owned()))
            });
        let name = option::<String>(&options, "current_name")
            .or_else(|| {
                file.as_ref()
                    .and_then(|file| file.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        let files: Vec<String> = option::<Vec<Vec<u8>>>(&options, "files")
            .unwrap_or_default()
            .iter()
            .filter_map(|bytes| path_from_bytes(bytes))
            .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .take(1000)
            .collect();
        let mode = match mode {
            Mode::Open { .. } => Mode::Open {
                directory: option::<bool>(&options, "directory").unwrap_or(false),
                multiple: option::<bool>(&options, "multiple").unwrap_or(false),
            },
            other => other,
        };
        let request = crate::chooser::Request {
            mode,
            title: title.chars().take(120).collect(),
            accept: option::<String>(&options, "accept_label").map(|label| label.chars().take(40).collect()),
            name: name.chars().take(255).collect(),
            folder,
            filters,
            filter,
            files,
        };
        let key = handle.as_str().to_owned();
        let _ = server
            .at(
                handle.as_ref(),
                ChooserRequest {
                    events: self.events.clone(),
                    handle: key.clone(),
                },
            )
            .await;
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        let ask = std::sync::Arc::new(ChooseAsk {
            handle: key.clone(),
            app_id: app_id.chars().take(128).collect(),
            request: request.clone(),
            reply: std::sync::Mutex::new(Some(sender)),
        });
        let chosen = if self.events.unbounded_send(Event::Choose(ask)).is_err() {
            Chosen {
                code: 2,
                paths: Vec::new(),
                filter: None,
            }
        } else {
            receiver.await.unwrap_or(Chosen {
                code: 2,
                paths: Vec::new(),
                filter: None,
            })
        };
        let _ = server.remove::<ChooserRequest, _>(key.as_str()).await;
        let mut results = std::collections::HashMap::new();
        if chosen.code == 0 {
            let uris: Vec<String> = chosen
                .paths
                .iter()
                .map(|path| crate::chooser::uri(path))
                .collect();
            if let Ok(value) = OwnedValue::try_from(zbus::zvariant::Value::from(uris)) {
                results.insert("uris".to_owned(), value);
            }
            if let Some(filter) = chosen.filter.and_then(|index| request.filters.get(index)) {
                let mut patterns: Vec<(u32, String)> =
                    filter.globs.iter().map(|glob| (0, glob.clone())).collect();
                patterns.extend(filter.mimes.iter().map(|mime| (1, mime.clone())));
                if let Ok(value) =
                    OwnedValue::try_from(zbus::zvariant::Value::from((filter.name.clone(), patterns)))
                {
                    results.insert("current_filter".to_owned(), value);
                }
            }
        }
        (chosen.code, results)
    }
}

#[interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooserService {
    #[zbus(name = "OpenFile")]
    async fn open_file(
        &self,
        handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: std::collections::HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> (u32, std::collections::HashMap<String, OwnedValue>) {
        let mode = crate::chooser::Mode::Open {
            directory: false,
            multiple: false,
        };
        self.choose(server, handle, app_id, title, options, mode).await
    }

    #[zbus(name = "SaveFile")]
    async fn save_file(
        &self,
        handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: std::collections::HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> (u32, std::collections::HashMap<String, OwnedValue>) {
        self.choose(server, handle, app_id, title, options, crate::chooser::Mode::Save)
            .await
    }

    #[zbus(name = "SaveFiles")]
    async fn save_files(
        &self,
        handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        options: std::collections::HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> (u32, std::collections::HashMap<String, OwnedValue>) {
        self.choose(
            server,
            handle,
            app_id,
            title,
            options,
            crate::chooser::Mode::SaveFiles,
        )
        .await
    }
}

/// An application's unsaved work, as the shell is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaved {
    pub key: String,
    /// The application's id (its desktop entry, or the portal's app id).
    pub app: String,
    /// The document with changes, or the reason the application gave.
    pub what: String,
    /// The bus name to ask to save the document (AmityOS's own applications).
    pub saver: Option<String>,
}

/// The portal's request for a hold on signing out: let go when it is closed.
struct InhibitRequest {
    events: mpsc::UnboundedSender<Event>,
    key: String,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl InhibitRequest {
    async fn close(&self, #[zbus(object_server)] server: &zbus::ObjectServer) {
        let _ = self.events.unbounded_send(Event::Kept(self.key.clone()));
        let _ = server.remove::<InhibitRequest, _>(self.key.as_str()).await;
    }
}

/// The desktop portal's back end for holds on signing out, switching user, sleeping and
/// idling (`org.freedesktop.impl.portal.Inhibit`): the ones on signing out (flag 1) are
/// listed by the power dialog.
struct InhibitService {
    events: mpsc::UnboundedSender<Event>,
}

#[interface(name = "org.freedesktop.impl.portal.Inhibit")]
impl InhibitService {
    #[zbus(name = "Inhibit")]
    async fn inhibit(
        &self,
        handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        _window: String,
        flags: u32,
        options: std::collections::HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) {
        let key = handle.as_str().to_owned();
        let request = InhibitRequest {
            events: self.events.clone(),
            key: key.clone(),
        };
        if server.at(handle.as_ref(), request).await.is_err() {
            return;
        }
        if flags & 1 == 0 {
            return;
        }
        let reason = options
            .get("reason")
            .and_then(|value| value.try_clone().ok())
            .and_then(|value| String::try_from(value).ok())
            .map(|reason| reason.chars().take(80).collect::<String>())
            .unwrap_or_default();
        let _ = self.events.unbounded_send(Event::Unsaved(Unsaved {
            key,
            app: app_id.chars().take(128).collect(),
            what: reason,
            saver: None,
        }));
    }
}

/// What the user answered a permission prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Once,
    Always,
    Deny,
}

/// A permission prompt the desktop portal asks for (`org.freedesktop.impl.portal.Access`).
#[derive(Debug)]
pub struct AccessAsk {
    pub app_id: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub grant_label: Option<String>,
    pub deny_label: Option<String>,
    reply: std::sync::Mutex<Option<iced::futures::channel::oneshot::Sender<Answer>>>,
}

impl AccessAsk {
    /// Gives the answer to the portal (once).
    pub fn answer(&self, answer: Answer) {
        if let Some(reply) = self.reply.lock().ok().and_then(|mut reply| reply.take()) {
            let _ = reply.send(answer);
        }
    }
}

/// The desktop portal's back end for permission prompts.
struct AccessService {
    events: mpsc::UnboundedSender<Event>,
}

#[interface(name = "org.freedesktop.impl.portal.Access")]
impl AccessService {
    /// Asks the user; 0 when they allowed it, 1 when they did not, 2 when it could not be
    /// asked.
    #[zbus(name = "AccessDialog")]
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        _handle: zbus::zvariant::OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: std::collections::HashMap<String, OwnedValue>,
    ) -> (u32, std::collections::HashMap<String, OwnedValue>) {
        let text = |name: &str| {
            options
                .get(name)
                .and_then(|value| value.try_clone().ok())
                .and_then(|value| String::try_from(value).ok())
                .map(|value| value.chars().take(64).collect::<String>())
                .filter(|value| !value.is_empty())
        };
        let clip = |text: String| text.chars().take(200).collect::<String>();
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        let ask = std::sync::Arc::new(AccessAsk {
            app_id: clip(app_id),
            title: clip(title),
            subtitle: clip(subtitle),
            body: clip(body),
            grant_label: text("grant_label"),
            deny_label: text("deny_label"),
            reply: std::sync::Mutex::new(Some(sender)),
        });
        if self.events.unbounded_send(Event::Access(ask)).is_err() {
            return (2, std::collections::HashMap::new());
        }
        let code = match receiver.await {
            Ok(Answer::Once | Answer::Always) => 0,
            Ok(Answer::Deny) => 1,
            Err(_) => 2,
        };
        (code, std::collections::HashMap::new())
    }
}

/// The shell's own interface: what applications' services say when they end.
struct ShellService {
    events: mpsc::UnboundedSender<Event>,
}

#[interface(name = "org.amityos.Shell")]
impl ShellService {
    /// One of AmityOS's own applications (`app`, its desktop entry's id) has `document`
    /// with changes; it saves it when asked (`org.amityos.Document.Save` on the caller's
    /// bus name, at `/org/amityos/Document`) and says `Saved` when it has.
    #[zbus(name = "Unsaved")]
    fn unsaved(&self, app: String, document: String, #[zbus(header)] header: zbus::message::Header<'_>) {
        let Some(sender) = header.sender().map(|sender| sender.to_string()) else {
            return;
        };
        if document.is_empty() || document.len() > 255 || app.len() > 128 {
            return;
        }
        let _ = self.events.unbounded_send(Event::Unsaved(Unsaved {
            key: format!("{sender} {document}"),
            app,
            what: document,
            saver: Some(sender),
        }));
    }

    /// The caller's `document` has no changes any more.
    #[zbus(name = "Saved")]
    fn saved(&self, document: String, #[zbus(header)] header: zbus::message::Header<'_>) {
        if let Some(sender) = header.sender() {
            let _ = self
                .events
                .unbounded_send(Event::Kept(format!("{sender} {document}")));
        }
    }

    /// Opens the install dialog for a `.flatpakref` file, `remote/id` or an application's
    /// id (the handler of `.flatpakref` files calls this).
    #[zbus(name = "Install")]
    fn install(&self, what: String) {
        if !what.is_empty() && what.len() <= 4096 {
            let _ = self.events.unbounded_send(Event::Install(what));
        }
    }

    /// `unit` ended with systemd's `$SERVICE_RESULT`, `$EXIT_CODE` and `$EXIT_STATUS`.
    #[zbus(name = "AppEnded")]
    fn app_ended(&self, unit: String, result: String, code: String, status: String) {
        // Only the shell's own applications' services are taken.
        if !unit.starts_with("app-AmityOS-") || unit.len() > 255 {
            return;
        }
        let clip = |text: String| text.chars().take(64).collect::<String>();
        let _ = self.events.unbounded_send(Event::AppEnded(crate::crash::Ended {
            unit,
            result: clip(result),
            code: clip(code),
            status: clip(status),
        }));
    }
}

/// Why a notification was closed, as the specification numbers it (1, that it expired,
/// does not happen: what is not taken away stays in the notification centre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Dismissed = 2,
    ByCall = 3,
}

/// How many notifications a second are taken: what comes faster is not shown, so that
/// no application can flood the screen and the shell.
const PER_SECOND: u32 = 20;

struct Service {
    next: AtomicU32,
    events: mpsc::UnboundedSender<Event>,
    /// The numbers this service gave out: an application can replace only those.
    given: Mutex<HashSet<u32>>,
    /// The start of the current second and how many came in it.
    rate: Mutex<(Instant, u32)>,
}

impl Service {
    fn new(events: mpsc::UnboundedSender<Event>) -> Service {
        Service {
            next: AtomicU32::new(1),
            events,
            given: Mutex::new(HashSet::new()),
            rate: Mutex::new((Instant::now(), 0)),
        }
    }

    /// Whether one more notification may be taken this second.
    fn take_one(&self) -> bool {
        let Ok(mut rate) = self.rate.lock() else {
            return false;
        };
        if rate.0.elapsed() >= Duration::from_secs(1) {
            *rate = (Instant::now(), 0);
        }
        rate.1 += 1;
        rate.1 <= PER_SECOND
    }

    /// The number of a notification: the one it replaces when this service gave that
    /// out, else a new one.
    fn number(&self, replaces: u32) -> (u32, bool) {
        let mut given = self.given.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if replaces > 0 && given.contains(&replaces) {
            return (replaces, true);
        }
        let id = loop {
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            // 0 is no number in the specification.
            if id != 0 && !given.contains(&id) {
                break id;
            }
        };
        // The oldest numbers are forgotten after very many; they are not replaced then.
        if given.len() >= 100_000 {
            given.clear();
        }
        given.insert(id);
        (id, false)
    }
}

/// Text without markup: a tag (`<b>`, `</a>`, `<img …/>`) is left out, and the five
/// entities the specification names are read. A `<` that begins no tag ("3 < 5") stays.
pub fn plain(text: &str, limit: usize) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < characters.len() {
        let character = characters[at];
        let begins_tag = character == '<'
            && characters
                .get(at + 1)
                .is_some_and(|next| next.is_ascii_alphabetic() || *next == '/' || *next == '!')
            && characters[at..].contains(&'>');
        if begins_tag {
            while at < characters.len() && characters[at] != '>' {
                at += 1;
            }
        } else {
            out.push(character);
        }
        at += 1;
    }
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    out.trim().chars().take(limit).collect()
}

/// The actions of a `Notify` call: keys and labels in turns. A key without a label is
/// left out, and so is "default" (what a press on the notification itself would do:
/// the shell's notifications have no such press).
pub fn actions(list: &[String]) -> Vec<(String, String)> {
    list.chunks(2)
        .filter_map(|pair| match pair {
            [key, label] if !key.is_empty() && key != "default" && !label.trim().is_empty() => {
                Some((key.chars().take(64).collect(), plain(label, 40)))
            }
            _ => None,
        })
        .take(ACTIONS)
        .collect()
}

/// Text on one line: line ends and runs of spaces become one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn byte(hints: &HashMap<String, OwnedValue>, name: &str) -> Option<u8> {
    hints.get(name).and_then(|value| u8::try_from(value).ok())
}

fn text(hints: &HashMap<String, OwnedValue>, name: &str) -> String {
    hints
        .get(name)
        .and_then(|value| <&str>::try_from(&**value).ok().map(str::to_owned))
        .map(|category| category.chars().take(64).collect())
        .unwrap_or_default()
}

fn flag(hints: &HashMap<String, OwnedValue>, name: &str) -> bool {
    hints
        .get(name)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    async fn get_capabilities(&self) -> Vec<String> {
        ["body", "actions", "persistence"].map(str::to_owned).to_vec()
    }

    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let (id, replaces) = self.number(replaces_id);
        if !self.take_one() {
            return id;
        }
        let urgency = byte(&hints, "urgency").unwrap_or(1).min(2);
        let notification = AppNotification {
            id,
            replaces,
            // A name and a title are one line.
            app: one_line(&plain(&app_name, 60)),
            summary: one_line(&plain(&summary, SUMMARY)),
            body: plain(&body, BODY),
            actions: self::actions(&actions),
            urgency,
            shown_for: match (urgency, expire_timeout) {
                (2, _) | (_, 0) => None,
                (_, milliseconds) if milliseconds > 0 => {
                    Some(Duration::from_millis(milliseconds.min(60_000) as u64))
                }
                _ => Some(Duration::from_secs(8)),
            },
            category: text(&hints, "category"),
            resident: flag(&hints, "resident"),
        };
        let _ = self.events.unbounded_send(Event::Notify(notification));
        id
    }

    async fn close_notification(&self, id: u32) {
        let _ = self.events.unbounded_send(Event::Close(id));
    }

    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            "AmityOS".to_owned(),
            "AmityOS".to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
            "1.2".to_owned(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(emitter: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, action_key: &str) -> zbus::Result<()>;
}

/// The service, as a stream of what it tells the shell. It runs as long as the stream
/// is listened to.
pub fn service() -> impl Stream<Item = Event> {
    iced::stream::channel(64, |mut output: mpsc::Sender<Event>| async move {
        // While another program has the name (a shell that is being replaced, another
        // notification service), it is asked for again every ten seconds.
        let mut said = false;
        loop {
            let (sender, mut events) = mpsc::unbounded();
            let built = async {
                zbus::connection::Builder::session()?
                    .name(NAME)?
                    .name(SHELL_NAME)?
                    .serve_at(PATH, Service::new(sender.clone()))?
                    .serve_at(
                        SHELL_PATH,
                        ShellService {
                            events: sender.clone(),
                        },
                    )?
                    .build()
                    .await
            }
            .await;
            match built {
                Ok(connection) => {
                    // The portal's back end on a connection of its own: when its name is
                    // taken, the notifications still work.
                    let portal = async {
                        zbus::connection::Builder::session()?
                            .name(PORTAL_NAME)?
                            .serve_at(
                                PORTAL_PATH,
                                AccessService {
                                    events: sender.clone(),
                                },
                            )?
                            .serve_at(
                                PORTAL_PATH,
                                InhibitService {
                                    events: sender.clone(),
                                },
                            )?
                            .serve_at(
                                PORTAL_PATH,
                                FileChooserService {
                                    events: sender.clone(),
                                },
                            )?
                            .build()
                            .await
                    }
                    .await;
                    if let Err(error) = &portal {
                        eprintln!("amity-shell: the permission prompts cannot be served: {error}");
                    }
                    let _ = output.send(Event::Ready(connection.clone())).await;
                    while let Some(event) = events.next().await {
                        if output.send(event).await.is_err() {
                            break;
                        }
                    }
                    drop(connection);
                    drop(portal);
                    std::future::pending::<()>().await;
                }
                Err(error) => {
                    if !said {
                        let _ = output.send(Event::Unavailable(error.to_string())).await;
                        said = true;
                    }
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
            }
        }
    })
}

/// Tells the application that sent notification `id` that an action of it was pressed.
pub async fn invoked(connection: zbus::Connection, id: u32, key: String) -> Result<(), String> {
    let service = connection
        .object_server()
        .interface::<_, Service>(PATH)
        .await
        .map_err(|error| error.to_string())?;
    service
        .action_invoked(id, &key)
        .await
        .map_err(|error| error.to_string())
}

/// Tells the application that sent notification `id` that it was closed, and why.
pub async fn closed(connection: zbus::Connection, id: u32, why: Closed) -> Result<(), String> {
    let service = connection
        .object_server()
        .interface::<_, Service>(PATH)
        .await
        .map_err(|error| error.to_string())?;
    service
        .notification_closed(id, why as u32)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_given_out_are_replaced_and_floods_are_cut() {
        let (sender, _events) = mpsc::unbounded();
        let service = Service::new(sender);
        let (first, replaces) = service.number(0);
        assert!(!replaces && first > 0);
        assert_eq!(service.number(first), (first, true));
        // A number this service never gave out is not taken: a new one is.
        let (other, replaces) = service.number(4242);
        assert!(!replaces && other != 4242 && other != first);
        assert!((0..PER_SECOND).all(|_| service.take_one()));
        assert!(!service.take_one());
    }

    #[test]
    fn markup_is_left_out_and_actions_come_in_pairs() {
        assert_eq!(plain("<b>Saved</b> &amp; done", 100), "Saved & done");
        // A `<` that begins no tag stays, and so does what follows it.
        assert_eq!(
            plain("Build failed: 3 < 5 files", 100),
            "Build failed: 3 < 5 files"
        );
        assert_eq!(plain("a <img src='x'/> b", 100), "a  b");
        assert_eq!(one_line("two\nlines  and\tmore"), "two lines and more");
        assert_eq!(plain("a &lt;b&gt; c", 100), "a <b> c");
        assert_eq!(plain("  long text  ", 4), "long");
        let list = ["default", "", "open", "Open", "later", "  ", "dismiss"].map(str::to_owned);
        assert_eq!(actions(&list), [("open".to_owned(), "Open".to_owned())]);
        let many: Vec<String> = (0..40).map(|n| format!("k{n}")).collect();
        assert_eq!(actions(&many).len(), ACTIONS);
    }
}

/// Asks one of AmityOS's own applications to save a document: `Save(document)` on
/// `org.amityos.Document` at `/org/amityos/Document` of its bus name; true when it saved.
pub async fn ask_to_save(
    connection: zbus::Connection,
    saver: String,
    document: String,
) -> Result<(), String> {
    let reply = connection
        .call_method(
            Some(saver.as_str()),
            "/org/amityos/Document",
            Some("org.amityos.Document"),
            "Save",
            &(document.as_str(),),
        )
        .await
        .map_err(|error| error.to_string())?;
    match reply.body().deserialize::<bool>() {
        Ok(true) => Ok(()),
        Ok(false) => Err("it did not save".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// Whether a bus name still has an owner (an application that quit has none).
pub async fn has_owner(connection: zbus::Connection, name: String) -> bool {
    let Ok(proxy) = zbus::fdo::DBusProxy::new(&connection).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(name.as_str()) else {
        return false;
    };
    proxy.name_has_owner(name).await.unwrap_or(false)
}
