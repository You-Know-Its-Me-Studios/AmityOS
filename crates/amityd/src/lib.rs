//! Amity's link to Amity Cloud (decision 0006).
//!
//! Amity runs in the cloud, and Amity Cloud does not exist yet. Until it does, a
//! stand-in answers in its place (owner ruling of 2026-11-21): [`StandIn`]. It lets the
//! parts of AmityOS that talk to Amity work from end to end, and it says what it is: it
//! names itself in everything it returns, understands nothing, and claims none of
//! Amity's abilities.
//!
//! [`Provider`] is what AmityOS asks of Amity Cloud. It is AmityOS's own interface, not
//! the service's protocol: the address, the protocol and the sign-in of Amity Cloud are
//! not defined, and nothing here invents them. When the service exists, a second
//! provider speaks to it behind the same questions.
//!
//! Not built yet: the daemon itself, its D-Bus and socket APIs and the permission model
//! of decision 0006. Until then callers use the provider directly, through
//! [`provider`].

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

/// Who answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Amity Cloud itself. Nothing returns this yet.
    Cloud,
    /// The stand-in of this crate.
    StandIn,
}

/// Whether Amity can be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Connected,
    /// The computer has no way to the service (design screenshot 15).
    Offline,
    /// Nobody is signed in.
    SignedOut,
}

/// The account that is signed in to Amity Cloud.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub user: String,
    pub plan: String,
}

/// What the interface shows about the link: Settings > Amity, Settings > About, the
/// taskbar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub source: Source,
    pub link: Link,
    /// `None` when nobody is signed in. The stand-in has no accounts.
    pub account: Option<Account>,
    /// The name of the model that answers; `None` when there is none.
    pub model: Option<String>,
    /// How long the last answer took.
    pub response_time: Option<Duration>,
    /// The use of the service in this month, in the service's own words.
    pub usage: Option<String>,
}

/// A request to Amity: the user's words, and what they are about.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub text: String,
    /// The kind of workspace the user chose for it, if any ("Web app").
    pub workspace: Option<String>,
    /// The folder it is about.
    pub folder: Option<PathBuf>,
    /// A file it is about: a screenshot the user asked about.
    pub attachment: Option<PathBuf>,
    /// The tools the user lets Amity use for it ("Files", "Terminal", "Browser").
    pub tools: Vec<String>,
}

impl Request {
    pub fn new(text: impl Into<String>) -> Request {
        Request {
            text: text.into(),
            ..Request::default()
        }
    }
}

/// An answer to a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub source: Source,
    pub text: String,
    /// What Amity proposes to do in the request's folder, in order. AmityOS does each
    /// only as the user's permissions say (Settings > Amity), and the user can take it
    /// back. The stand-in proposes nothing.
    #[serde(default)]
    pub proposals: Vec<Proposal>,
}

/// Something Amity proposes to do in a workspace (design screenshot 03).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Proposal {
    /// Amity read these files of the folder (they went with the request).
    Read { paths: Vec<PathBuf> },
    /// Make the file at `path` (in the folder) hold `text`: a new file or a changed one.
    Edit { path: PathBuf, text: String },
    /// Run `command` in the workspace's terminal.
    Command { command: String },
}

/// Why a request was not answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    /// There is nothing in the request.
    EmptyRequest,
    Offline,
    SignedOut,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Error::EmptyRequest => "There is nothing to send.",
            Error::Offline => "Amity Cloud cannot be reached.",
            Error::SignedOut => "Nobody is signed in to Amity Cloud.",
        })
    }
}

impl std::error::Error for Error {}

/// What AmityOS asks of Amity Cloud.
pub trait Provider: Send + Sync {
    fn status(&self) -> Status;

    /// Sends a request and returns the answer.
    fn ask(&self, request: &Request) -> Result<Reply, Error>;
}

/// The stand-in for Amity Cloud.
///
/// It is connected unless it is told to act otherwise, has no accounts and no model,
/// and answers every request with one sentence that says what it is and repeats the
/// request. Acting offline or signed out is for building and checking the screens
/// that show those states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandIn {
    link: Link,
}

impl StandIn {
    /// The environment variable that makes the stand-in act offline (`offline`) or
    /// signed out (`signed-out`). `file:/an/absolute/path` names a file that holds one
    /// of those words instead, and is read at every question: a check can then take
    /// the stand-in offline and bring it back while a session runs.
    pub const ENV: &'static str = "AMITY_CLOUD_STAND_IN";

    /// How much of a request an answer repeats, in characters.
    const ECHO: usize = 200;

    /// For checks only: an absolute path to a JSON list of [`Proposal`]s that the
    /// stand-in attaches to its answers, so that what AmityOS does with proposals can be
    /// checked before Amity Cloud exists. The answer's words stay the stand-in's.
    pub const PROPOSALS_ENV: &'static str = "AMITY_CLOUD_STAND_IN_PROPOSALS";

    pub fn new(link: Link) -> StandIn {
        StandIn { link }
    }

    /// The stand-in as [`StandIn::ENV`] asks for it.
    pub fn from_environment() -> StandIn {
        StandIn::new(link_asked_for(std::env::var(Self::ENV).ok().as_deref()))
    }
}

/// The proposals a check gave the stand-in ([`StandIn::PROPOSALS_ENV`]); none otherwise.
fn checks_proposals() -> Vec<Proposal> {
    std::env::var_os(StandIn::PROPOSALS_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// The state a value of [`StandIn::ENV`] asks for: named in it, or in the file it names.
fn link_asked_for(value: Option<&str>) -> Link {
    match value.and_then(|value| value.trim().strip_prefix("file:")) {
        Some(path) if Path::new(path).is_absolute() => {
            link_named(std::fs::read_to_string(path).ok().as_deref())
        }
        Some(_) => Link::Connected,
        None => link_named(value),
    }
}

/// The state a word names. Anything else is the usual state.
fn link_named(value: Option<&str>) -> Link {
    match value.map(str::trim) {
        Some("offline") => Link::Offline,
        Some("signed-out") => Link::SignedOut,
        _ => Link::Connected,
    }
}

impl Provider for StandIn {
    fn status(&self) -> Status {
        Status {
            source: Source::StandIn,
            link: self.link,
            account: None,
            model: None,
            response_time: None,
            usage: None,
        }
    }

    fn ask(&self, request: &Request) -> Result<Reply, Error> {
        // The stand-in does nothing with what a request is about.
        let request = request.text.trim();
        if request.is_empty() {
            return Err(Error::EmptyRequest);
        }
        match self.link {
            Link::Offline => return Err(Error::Offline),
            Link::SignedOut => return Err(Error::SignedOut),
            Link::Connected => {}
        }
        let mut repeated: String = request.chars().take(Self::ECHO).collect();
        if request.chars().count() > Self::ECHO {
            repeated.push('…');
        }
        Ok(Reply {
            source: Source::StandIn,
            text: format!(
                "Amity Cloud is not available yet. This is its stand-in: it does not understand requests and \
                 does nothing with them. You asked: “{repeated}”"
            ),
            proposals: checks_proposals(),
        })
    }
}

/// The provider this build of AmityOS has: the stand-in, as there is no Amity Cloud.
/// Requests go through the daemon (`amityd`, [`wire`]) when it runs, so that one process
/// talks to Amity Cloud for the whole session; without it, straight to the provider.
/// What is sent is written to the activity log either way.
pub fn provider() -> Box<dyn Provider> {
    match wire::socket_path().filter(|path| path.exists()) {
        Some(path) if std::env::var_os(wire::DIRECT_ENV).is_none() => Box::new(wire::ThroughDaemon { path }),
        _ => direct_provider(),
    }
}

/// The provider itself, without the daemon: what the daemon uses.
pub fn direct_provider() -> Box<dyn Provider> {
    Box::new(Logged(StandIn::from_environment()))
}

pub mod explain;
pub mod wire;

/// A provider whose requests are written to the activity log ([`ActivityLog`]).
pub struct Logged<P: Provider>(pub P);

impl<P: Provider> Provider for Logged<P> {
    fn status(&self) -> Status {
        self.0.status()
    }

    fn ask(&self, request: &Request) -> Result<Reply, Error> {
        let result = self.0.ask(request);
        if !matches!(result, Err(Error::EmptyRequest)) {
            let source = match self.0.status().source {
                Source::StandIn => "the stand-in for Amity Cloud",
                Source::Cloud => "Amity Cloud",
            };
            let outcome = match &result {
                Ok(_) => "answered".to_owned(),
                Err(error) => format!("not sent: {error}"),
            };
            if let Err(error) = ActivityLog::record(request, source, &outcome, now_seconds()) {
                eprintln!("amityd: the activity log was not written: {error}");
            }
        }
        result
    }
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs() as i64)
        .unwrap_or(0)
}

/// "2026-11-22 06:40 UTC" for seconds since 1970.
fn utc_words(seconds: i64) -> String {
    let days = seconds.div_euclid(86400);
    let in_day = seconds.rem_euclid(86400);
    // Days since 1970 as a civil date (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        in_day / 3600,
        in_day / 60 % 60
    )
}

/// What AmityOS sent to Amity, one line per request, newest last, in the user's state
/// folder (`amity-activity.log`, beside the queue): when, to whom, how much and about
/// which folder, and whether it was answered. The words of a request are not written:
/// the log says what left the computer, not what was in it.
pub struct ActivityLog;

impl ActivityLog {
    /// The log keeps at most this many lines: older ones are dropped.
    pub const LIMIT: usize = 1000;

    pub fn path() -> Option<PathBuf> {
        Queue::default_path().map(|queue| queue.with_file_name("amity-activity.log"))
    }

    /// Adds a line for `request`.
    pub fn record(request: &Request, source: &str, outcome: &str, time: i64) -> io::Result<()> {
        let Some(path) = Self::path() else {
            return Ok(());
        };
        let mut line = format!(
            "{}  to {source}: a request of {} characters",
            utc_words(time),
            request.text.trim().chars().count()
        );
        if let Some(folder) = &request.folder {
            line.push_str(&format!(", about {}", folder.display()));
        }
        if let Some(file) = &request.attachment {
            line.push_str(&format!(", with {}", file.display()));
        }
        if !request.tools.is_empty() {
            line.push_str(&format!(", may use {}", request.tools.join(", ")));
        }
        line.push_str(&format!("; {outcome}"));
        let mut lines: Vec<String> = fs::read_to_string(&path)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        lines.push(line);
        let start = lines.len().saturating_sub(Self::LIMIT);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("log.tmp");
        fs::write(
            &temporary,
            lines[start..].join(
                "
",
            ) + "
",
        )?;
        fs::rename(&temporary, &path)
    }

    /// Empties the log.
    pub fn clear() -> io::Result<()> {
        match Self::path() {
            Some(path) => match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
            None => Ok(()),
        }
    }
}

/// Requests made while Amity could not be reached, kept until it can be ("2 requests
/// will send when you're back online", design screenshot 15).
///
/// They are kept in a file of the user's state directory, so that what was promised
/// holds when the session ends before Amity is back. The daemon will own this once it
/// exists; until then the shell does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    path: Option<PathBuf>,
    requests: Vec<Request>,
}

impl Queue {
    /// The environment variable that names the directory of the file, for checks.
    pub const DIR_ENV: &'static str = "AMITY_STATE_DIR";
    /// How many requests wait at most: more are refused, not dropped silently.
    pub const LIMIT: usize = 50;

    /// The file of the queue: `$XDG_STATE_HOME/amityos/amity-queue.json`, normally
    /// `~/.local/state/amityos/amity-queue.json`. `None` without a home directory.
    pub fn default_path() -> Option<PathBuf> {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let directory = absolute(Self::DIR_ENV)
            .or_else(|| absolute("XDG_STATE_HOME").map(|state| state.join("amityos")))
            .or_else(|| absolute("HOME").map(|home| home.join(".local/state/amityos")))?;
        Some(directory.join("amity-queue.json"))
    }

    /// The largest file that is read as a queue: far more than [`Queue::LIMIT`]
    /// requests take.
    const FILE_LIMIT: u64 = 4 << 20;

    /// The queue as it was left. Without a file the queue is empty; without a place for
    /// the file it lasts as long as the program.
    pub fn load() -> Queue {
        Queue::load_from(Self::default_path())
    }

    /// A file that is there and is not a queue (too large, or not what a queue is
    /// written as) is set aside as `amity-queue.json.bad` and not written over: it may
    /// hold what the user asked.
    pub fn load_from(path: Option<PathBuf>) -> Queue {
        let requests = path.as_deref().and_then(|path| {
            let read = Self::read(path);
            let is_there = !matches!(&read, Err(error) if error.kind() == io::ErrorKind::NotFound);
            if read.is_err() && is_there && path.is_file() {
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
            }
            read.ok()
        });
        Queue {
            path,
            requests: requests.unwrap_or_default(),
        }
    }

    fn read(path: &Path) -> io::Result<Vec<Request>> {
        use std::io::Read;

        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("not a file"));
        }
        let mut bytes = Vec::new();
        file.take(Self::FILE_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > Self::FILE_LIMIT {
            return Err(io::Error::other("too large to be a queue"));
        }
        serde_json::from_slice(&bytes).map_err(io::Error::other)
    }

    pub fn requests(&self) -> &[Request] {
        &self.requests
    }

    pub fn len(&self) -> usize {
        self.requests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// Adds a request and stores the queue. An error says why it will not be sent
    /// later: the queue is full, or the file could not be written. Nothing is added
    /// then, so that what the queue shows is what is kept.
    pub fn push(&mut self, request: Request) -> io::Result<()> {
        if self.requests.len() >= Self::LIMIT {
            return Err(io::Error::other(format!(
                "{} requests are waiting already",
                Self::LIMIT
            )));
        }
        self.requests.push(request);
        self.store().inspect_err(|_| {
            self.requests.pop();
        })
    }

    /// Takes the request that waited longest out of the queue and stores the queue.
    /// Requests are sent at least once: if the file cannot be written now, or the
    /// program ends between the answer and this, the request is sent again next time.
    pub fn take_first(&mut self) -> Option<Request> {
        if self.requests.is_empty() {
            return None;
        }
        let request = self.requests.remove(0);
        let _ = self.store();
        Some(request)
    }

    /// Forgets all waiting requests.
    pub fn clear(&mut self) -> io::Result<()> {
        self.requests.clear();
        self.store()
    }

    /// Writes the queue: to a new file of its own that then takes the place of the old
    /// one. Only the user can read either (requests are the user's words), and a write
    /// that fails leaves nothing behind.
    fn store(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if self.requests.is_empty() {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        // A name no other writer has: another shell may be storing its queue too.
        static WRITES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary = path.with_extension(format!("json.{}-{number}.new", std::process::id()));
        let written = self
            .write_new(&temporary)
            .and_then(|()| std::fs::rename(&temporary, path));
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }

    fn write_new(&self, temporary: &Path) -> io::Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};

        // Made here and now, with the mode it is to have: never a file that was there.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(temporary)?;
        file.write_all(&serde_json::to_vec_pretty(&self.requests).map_err(io::Error::other)?)?;
        file.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_dates() {
        assert_eq!(utc_words(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_words(1_782_043_200), "2026-06-21 12:00 UTC");
        assert_eq!(utc_words(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn the_stand_in_says_what_it_is() {
        let status = StandIn::new(Link::Connected).status();
        assert_eq!(status.source, Source::StandIn);
        assert_eq!(status.link, Link::Connected);
        // Nothing of the real service is made up: no account, model, timing or usage.
        assert_eq!(
            (status.account, status.model, status.response_time, status.usage),
            (None, None, None, None)
        );

        let reply = StandIn::new(Link::Connected)
            .ask(&Request::new("  Scaffold a Godot 2D platformer  "))
            .unwrap();
        assert_eq!(reply.source, Source::StandIn);
        assert!(reply.text.contains("stand-in") && reply.text.contains("not available yet"));
        assert!(reply.text.ends_with("“Scaffold a Godot 2D platformer”"));
    }

    #[test]
    fn a_long_request_is_repeated_in_part() {
        let long = "word ".repeat(100);
        let reply = StandIn::new(Link::Connected).ask(&Request::new(long)).unwrap();
        let repeated = reply.text.split('“').nth(1).unwrap();
        assert_eq!(
            repeated.chars().count(),
            StandIn::ECHO + 2,
            "200 characters, an ellipsis and the quote"
        );
        assert!(repeated.ends_with("…”"));
    }

    #[test]
    fn requests_fail_as_they_would_without_the_service() {
        let ask = |link, text: &str| StandIn::new(link).ask(&Request::new(text));
        assert_eq!(ask(Link::Connected, "   "), Err(Error::EmptyRequest));
        assert_eq!(ask(Link::Offline, "hello"), Err(Error::Offline));
        assert_eq!(ask(Link::SignedOut, "hello"), Err(Error::SignedOut));
        assert_eq!(StandIn::new(Link::Offline).status().link, Link::Offline);
        assert_eq!(Error::Offline.to_string(), "Amity Cloud cannot be reached.");
    }

    #[test]
    fn the_environment_names_the_state_to_act() {
        assert_eq!(link_named(None), Link::Connected);
        assert_eq!(link_named(Some("offline")), Link::Offline);
        assert_eq!(link_named(Some(" signed-out ")), Link::SignedOut);
        assert_eq!(link_named(Some("anything else")), Link::Connected);
        assert_eq!(provider().status().source, Source::StandIn);
    }

    /// A fresh directory for one test.
    fn scratch(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("amityd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn a_file_can_take_the_stand_in_offline_and_bring_it_back() {
        let directory = scratch("state");
        let file = directory.join("link");
        let asked = format!("file:{}", file.display());
        // No file yet: the usual state.
        assert_eq!(link_asked_for(Some(&asked)), Link::Connected);
        std::fs::write(&file, "offline\n").unwrap();
        assert_eq!(link_asked_for(Some(&asked)), Link::Offline);
        std::fs::write(&file, "connected").unwrap();
        assert_eq!(link_asked_for(Some(&asked)), Link::Connected);
        // Only an absolute path names a file; the plain words still work.
        assert_eq!(link_asked_for(Some("file:link")), Link::Connected);
        assert_eq!(link_asked_for(Some("offline")), Link::Offline);
        assert_eq!(link_asked_for(None), Link::Connected);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn waiting_requests_are_kept_in_order_and_survive_the_program() {
        use std::os::unix::fs::PermissionsExt;

        let directory = scratch("queue");
        let path = directory.join("state/amity-queue.json");
        let mut queue = Queue::load_from(Some(path.clone()));
        assert!(queue.is_empty());
        queue.push(Request::new("first")).unwrap();
        queue
            .push(Request {
                text: "second".into(),
                workspace: Some("Web app".into()),
                folder: Some(PathBuf::from("/home/amity/projects")),
                attachment: None,
                tools: Vec::new(),
            })
            .unwrap();
        // Only the user can read what they asked.
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // As after the session ended: read again from the file.
        let mut again = Queue::load_from(Some(path.clone()));
        assert_eq!(again, queue);
        assert_eq!(again.len(), 2);
        assert_eq!(again.take_first().unwrap().text, "first");
        let second = again.take_first().unwrap();
        assert_eq!(second.workspace.as_deref(), Some("Web app"));
        assert!(again.take_first().is_none());
        // An empty queue leaves no file behind.
        assert!(!path.exists());

        // Forgetting them all leaves no file either.
        again.push(Request::new("third")).unwrap();
        again.push(second).unwrap();
        again.clear().unwrap();
        assert!(again.is_empty() && !path.exists());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_file_is_the_users_alone_and_writing_leaves_nothing_else() {
        use std::os::unix::fs::PermissionsExt;

        let directory = scratch("mode");
        let path = directory.join("amity-queue.json");
        // A file that was there, readable by everybody, with an older queue in it.
        std::fs::write(&path, r#"[{ "text": "older" }]"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let mut queue = Queue::load_from(Some(path.clone()));
        assert_eq!(queue.len(), 1);
        queue.push(Request::new("newer")).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let files: Vec<String> = std::fs::read_dir(&directory)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["amity-queue.json"], "no temporary file stays behind");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_full_or_unwritable_queue_takes_nothing() {
        let directory = scratch("full");
        let mut queue = Queue::load_from(Some(directory.join("amity-queue.json")));
        for number in 0..Queue::LIMIT {
            queue.push(Request::new(format!("request {number}"))).unwrap();
        }
        assert!(queue.push(Request::new("one too many")).is_err());
        assert_eq!(queue.len(), Queue::LIMIT);

        // A place that cannot be written: a file where the directory should be.
        std::fs::write(directory.join("blocked"), "x").unwrap();
        let mut unwritable = Queue::load_from(Some(directory.join("blocked/amity-queue.json")));
        assert!(unwritable.push(Request::new("lost?")).is_err());
        assert!(unwritable.is_empty(), "what is shown as waiting is what is kept");

        // Without a place for the file the queue still works, for as long as it lives.
        let mut unkept = Queue::load_from(None);
        unkept.push(Request::new("kept in memory")).unwrap();
        assert_eq!(unkept.len(), 1);
        // A file that is not a queue is an empty queue, and is set aside, not written
        // over: it may hold what the user asked.
        let broken = directory.join("broken.json");
        std::fs::write(&broken, "not json").unwrap();
        let mut fresh = Queue::load_from(Some(broken.clone()));
        assert!(fresh.is_empty());
        fresh.push(Request::new("after")).unwrap();
        assert_eq!(
            std::fs::read_to_string(directory.join("broken.json.bad")).unwrap(),
            "not json"
        );
        assert_eq!(Queue::load_from(Some(broken)).len(), 1);
        // More in the file than may wait: nothing of it is dropped, and nothing is added.
        let many: Vec<Request> = (0..Queue::LIMIT + 5)
            .map(|number| Request::new(format!("r{number}")))
            .collect();
        let crowded = directory.join("crowded.json");
        std::fs::write(&crowded, serde_json::to_vec(&many).unwrap()).unwrap();
        let mut crowded = Queue::load_from(Some(crowded));
        assert_eq!(crowded.len(), Queue::LIMIT + 5);
        assert!(crowded.push(Request::new("more")).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
