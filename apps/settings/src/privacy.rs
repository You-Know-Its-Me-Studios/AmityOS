//! The system code behind Settings > Privacy & permissions (design screenshot 34): which
//! sandboxed applications (Flatpak) may reach the user's files, the camera, the
//! microphone, the screen and the location, read with the `flatpak` command, and taking
//! that back.
//!
//! Files, the microphone (its sound socket) are an application's sandbox permissions,
//! with what the user overrode (`flatpak override --user`); the camera, the location
//! and screen recording are answers the user gave the desktop portals, kept in the
//! portals' permission store (`flatpak permissions`). Applications that are not
//! sandboxed are not limited by any of this.

use std::process::{Command, Stdio};

/// What a permission is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Files,
    Camera,
    Microphone,
    Screen,
    Location,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Files,
        Kind::Camera,
        Kind::Microphone,
        Kind::Screen,
        Kind::Location,
    ];
}

/// An application that holds a permission, and what it may reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub app: String,
    pub name: String,
    /// "~/projects", "your home folder (read only)"; empty when there is nothing more to say.
    pub scope: String,
    /// What taking it back changes: a filesystem or socket entry, or a store entry.
    pub entry: Entry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A sandbox permission: `--nofilesystem=…` / `--nosocket=…`.
    Filesystem(String),
    Socket(String),
    /// An answer in the permission store: table, object.
    Store(String, String),
}

/// A sandboxed application's permissions, as its metadata has them with the user's and
/// the system's overrides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sandbox {
    pub filesystems: Vec<String>,
    pub sockets: Vec<String>,
}

/// The `key=` list of a `[Context]` group.
fn context_list(text: &str, key: &str) -> Vec<String> {
    let mut in_context = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_context = line == "[Context]";
            continue;
        }
        if !in_context {
            continue;
        }
        if let Some(value) = line.strip_prefix(&format!("{key}=")) {
            return value
                .split(';')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
    Vec::new()
}

/// A filesystem entry without its access mode: `~/projects:ro` is `~/projects`.
fn bare(entry: &str) -> &str {
    entry
        .strip_suffix(":ro")
        .or_else(|| entry.strip_suffix(":rw"))
        .or_else(|| entry.strip_suffix(":create"))
        .unwrap_or(entry)
}

/// Applies an override's list to a metadata's: `!x` takes `x` away, others are added.
fn apply(base: &mut Vec<String>, overrides: &[String]) {
    for item in overrides {
        if let Some(removed) = item.strip_prefix('!') {
            base.retain(|entry| bare(entry) != bare(removed));
        } else if !base.iter().any(|entry| bare(entry) == bare(item)) {
            base.push(item.clone());
        }
    }
}

/// The sandbox from `flatpak info --show-permissions` and the overrides' texts.
pub fn sandbox(permissions: &str, overrides: &[&str]) -> Sandbox {
    let mut filesystems = context_list(permissions, "filesystems");
    let mut sockets = context_list(permissions, "sockets");
    for text in overrides {
        apply(&mut filesystems, &context_list(text, "filesystems"));
        apply(&mut sockets, &context_list(text, "sockets"));
    }
    Sandbox { filesystems, sockets }
}

/// What a filesystem entry reaches, in words: "your home folder", "~/Downloads".
pub fn scope_words(entry: &str) -> String {
    let read_only = entry.ends_with(":ro");
    let place = match bare(entry) {
        "host" => "all files".to_owned(),
        "host-os" | "host-etc" => "the system's files".to_owned(),
        "home" => "your home folder".to_owned(),
        "xdg-download" => "~/Downloads".to_owned(),
        "xdg-documents" => "~/Documents".to_owned(),
        "xdg-pictures" => "~/Pictures".to_owned(),
        "xdg-music" => "~/Music".to_owned(),
        "xdg-videos" => "~/Videos".to_owned(),
        "xdg-desktop" => "~/Desktop".to_owned(),
        other => other.trim_end_matches('/').to_owned(),
    };
    if read_only {
        format!("{place} (read only)")
    } else {
        place
    }
}

/// Whether a filesystem entry reaches the user's files (not only the application's own
/// or the system's configuration).
fn reaches_user_files(entry: &str) -> bool {
    let entry = bare(entry);
    !(entry.starts_with("xdg-run/")
        || entry.starts_with("xdg-config/")
        || entry.starts_with("xdg-cache/")
        || entry.starts_with("xdg-data/")
        || entry.starts_with("/run/")
        || entry == "host-etc")
}

/// One answer in the permission store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub table: String,
    pub object: String,
    pub app: String,
    pub permissions: String,
}

impl Answer {
    /// Whether the answer lets the application.
    fn grants(&self) -> bool {
        let words = self.permissions.to_lowercase();
        !(words.is_empty() || words == "no" || words.starts_with("none") || words == "ask")
    }
}

/// The answers of `flatpak permissions`: its table, object, app and permissions columns.
pub fn answers(text: &str) -> Vec<Answer> {
    text.lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let (table, object, app, permissions) =
                (columns.next()?, columns.next()?, columns.next()?, columns.next()?);
            (table != "Table").then(|| Answer {
                table: table.to_owned(),
                object: object.to_owned(),
                app: app.to_owned(),
                permissions: permissions
                    .trim_matches(|c| c == '[' || c == ']' || c == '\'')
                    .to_owned(),
            })
        })
        .collect()
}

/// An installed sandboxed application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub sandbox: Sandbox,
}

/// Who holds `kind`, among `apps` and the store's `answers`.
pub fn holders(kind: Kind, apps: &[App], answers: &[Answer]) -> Vec<Holder> {
    let name_of = |id: &str| {
        apps.iter()
            .find(|app| app.id == id)
            .map(|app| app.name.clone())
            .unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_owned())
    };
    let stored = |table: &str, object: &str| -> Vec<Holder> {
        answers
            .iter()
            .filter(|answer| {
                answer.table == table && (object.is_empty() || answer.object == object) && answer.grants()
            })
            .map(|answer| Holder {
                app: answer.app.clone(),
                name: name_of(&answer.app),
                scope: String::new(),
                entry: Entry::Store(answer.table.clone(), answer.object.clone()),
            })
            .collect()
    };
    match kind {
        Kind::Files => apps
            .iter()
            .flat_map(|app| {
                app.sandbox
                    .filesystems
                    .iter()
                    .filter(|entry| reaches_user_files(entry))
                    .map(move |entry| Holder {
                        app: app.id.clone(),
                        name: app.name.clone(),
                        scope: scope_words(entry),
                        entry: Entry::Filesystem(bare(entry).to_owned()),
                    })
            })
            .collect(),
        Kind::Microphone => {
            apps.iter()
                .filter_map(|app| {
                    let socket =
                        app.sandbox.sockets.iter().find(|socket| {
                            socket.as_str() == "pulseaudio" || socket.as_str() == "pipewire"
                        })?;
                    Some(Holder {
                        app: app.id.clone(),
                        name: app.name.clone(),
                        scope: String::new(),
                        entry: Entry::Socket(socket.clone()),
                    })
                })
                .collect()
        }
        Kind::Camera => stored("devices", "camera"),
        Kind::Location => stored("location", "location"),
        Kind::Screen => {
            let mut holders = stored("screencast", "");
            holders.extend(stored("screenshot", "screenshot"));
            holders.dedup_by(|a, b| a.app == b.app && a.entry == b.entry);
            holders
        }
    }
}

/// Runs `flatpak` with a time limit: what it printed, or why not.
fn flatpak(arguments: &[&str]) -> Result<String, String> {
    let mut child = Command::new("flatpak")
        .args(arguments)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "Flatpak is not installed".to_owned(),
            _ => format!("flatpak could not be started: {error}"),
        })?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("flatpak did not answer".to_owned());
            }
        }
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(said.lines().next().unwrap_or("flatpak failed").trim().to_owned())
    }
}

/// What Flatpak has: the applications with their sandboxes, and the store's answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub apps: Vec<App>,
    pub answers: Vec<Answer>,
}

/// Reads the sandboxed applications and the store's answers.
pub fn read() -> Result<Reading, String> {
    let list = flatpak(&["list", "--app", "--columns=application,name"])?;
    let mut apps = Vec::new();
    for line in list.lines().take(500) {
        let mut columns = line.split('\t');
        let Some(id) = columns.next().map(str::trim).filter(|id| !id.is_empty()) else {
            continue;
        };
        let name = columns
            .next()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned();
        let permissions = flatpak(&["info", "--show-permissions", id]).unwrap_or_default();
        let user = flatpak(&["override", "--user", "--show", id]).unwrap_or_default();
        let system = flatpak(&["override", "--system", "--show", id]).unwrap_or_default();
        apps.push(App {
            id: id.to_owned(),
            name,
            sandbox: sandbox(&permissions, &[&system, &user]),
        });
    }
    let answers = answers(&flatpak(&["permissions"]).unwrap_or_default());
    Ok(Reading { apps, answers })
}

/// Takes a permission back from an application.
pub fn revoke(app: &str, entry: &Entry) -> Result<(), String> {
    match entry {
        Entry::Filesystem(place) => flatpak(&["override", "--user", &format!("--nofilesystem={place}"), app]),
        Entry::Socket(socket) => flatpak(&["override", "--user", &format!("--nosocket={socket}"), app]),
        Entry::Store(table, object) => flatpak(&["permission-remove", table, object, app]),
    }
    .map(|_| ())
}

/// "3 apps", "No apps", "Text Editor", "Amity"
pub fn value_words(names: &[String]) -> String {
    let mut distinct: Vec<&String> = Vec::new();
    for name in names {
        if !distinct.contains(&name) {
            distinct.push(name);
        }
    }
    match distinct.len() {
        0 => "No apps".to_owned(),
        1 => distinct[0].clone(),
        count => format!("{count} apps"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\nfilesystems=xdg-download;~/projects;xdg-config/gtk-3.0:ro;home:ro;\n\n[Session Bus Policy]\norg.freedesktop.Notifications=talk\n";

    #[test]
    fn a_sandbox_is_its_metadata_with_the_overrides() {
        let user = "[Context]\nfilesystems=!home;/media;\nsockets=!pulseaudio;\n";
        let sandbox = sandbox(INFO, &["", user]);
        assert_eq!(
            sandbox.filesystems,
            ["xdg-download", "~/projects", "xdg-config/gtk-3.0:ro", "/media"]
        );
        assert_eq!(sandbox.sockets, ["x11", "wayland"]);
        assert_eq!(scope_words("home:ro"), "your home folder (read only)");
        assert_eq!(scope_words("xdg-download"), "~/Downloads");
    }

    #[test]
    fn holders_are_who_may_reach_what() {
        let apps = vec![App {
            id: "org.test.Paint".into(),
            name: "Paint".into(),
            sandbox: sandbox(INFO, &[]),
        }];
        let answers = answers(
            "Table\tObject\tApp\tPermissions\tData\ndevices\tcamera\torg.test.Paint\tyes\t0x00\ndevices\tcamera\torg.test.Call\tno\t0x00\nlocation\tlocation\torg.test.Maps\tEXACT,1700000000\t\n",
        );
        let files = holders(Kind::Files, &apps, &answers);
        let scopes: Vec<&str> = files.iter().map(|holder| holder.scope.as_str()).collect();
        assert_eq!(
            scopes,
            ["~/Downloads", "~/projects", "your home folder (read only)"]
        );
        assert_eq!(
            holders(Kind::Microphone, &apps, &answers)[0].entry,
            Entry::Socket("pulseaudio".into())
        );
        let camera = holders(Kind::Camera, &apps, &answers);
        assert_eq!(camera.len(), 1);
        assert_eq!(camera[0].name, "Paint");
        assert_eq!(holders(Kind::Location, &apps, &answers)[0].name, "Maps");
        assert_eq!(value_words(&[]), "No apps");
        assert_eq!(value_words(&["Paint".into(), "Paint".into()]), "Paint");
        assert_eq!(value_words(&["A".into(), "B".into(), "C".into()]), "3 apps");
    }
}
