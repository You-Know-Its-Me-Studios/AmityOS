//! What stands on the desktop (design screenshot 01): the user's home folder, and what is
//! in their Desktop folder.
//!
//! All of it is read from the file system, on a thread of its own: a folder on a disk or
//! a network place that does not answer must not stop the shell. The thread looks at the
//! folder once a second and reads it again when it has changed.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use iced::futures::{channel::mpsc, SinkExt, Stream, StreamExt};

/// How many entries of the Desktop folder are shown at most.
pub const ITEMS: usize = 200;
/// How many entries of the folder are looked at to find them: a folder with more is
/// not read to its end.
const LOOKED_AT: usize = 5000;
/// A change within this time of a reading can share its time with a later one (the
/// kernel's clock for files is coarse): the folder is read once more after it.
const SETTLE: Duration = Duration::from_secs(2);

/// Where the desktop is read from: the user's home directory and the directory of their
/// settings, as the session names them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Places {
    pub home: Option<PathBuf>,
    pub config: Option<PathBuf>,
}

impl Places {
    /// The places of this session: `HOME`, and `XDG_CONFIG_HOME` or `.config` in it.
    pub fn of_session() -> Places {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        // The root of the file system is nobody's home directory.
        let home = absolute("HOME").filter(|home| home.parent().is_some());
        let config = absolute("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|home| home.join(".config")));
        Places { home, config }
    }
}

/// An entry of the Desktop folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
}

/// The desktop as it was read: the home folder, when there is one, and the entries of
/// the Desktop folder in the order of their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub home: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

/// The user's Desktop folder: the one their `user-dirs.dirs` names (`XDG_DESKTOP_DIR`),
/// or `Desktop` in the home directory. `None` when the file names the home directory
/// itself, which is how it says that there is no Desktop folder.
pub fn folder(home: &Path, user_dirs: &str) -> Option<PathBuf> {
    let named = user_dirs.lines().find_map(|line| {
        let value = line
            .trim()
            .strip_prefix("XDG_DESKTOP_DIR=")?
            .trim()
            .trim_matches('"');
        match value.strip_prefix("$HOME") {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                Some(home.join(rest.trim_start_matches('/')))
            }
            _ if Path::new(value).is_absolute() => Some(PathBuf::from(value)),
            _ => None,
        }
    });
    let folder = named.unwrap_or_else(|| home.join("Desktop"));
    (folder.components().ne(home.components())).then_some(folder)
}

/// What is in a folder, as the desktop shows it: the first `limit` entries in the order
/// of their names, capitals and small letters together. Hidden entries are left out.
pub fn entries(folder: &Path, limit: usize) -> Vec<Entry> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .take(LOOKED_AT)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
    names.truncate(limit);
    names
        .into_iter()
        .map(|name| {
            let path = folder.join(&name);
            // A link is what it leads to; one that leads nowhere is shown as a file.
            let is_folder = fs::metadata(&path).is_ok_and(|details| details.is_dir());
            Entry {
                name,
                path,
                folder: is_folder,
            }
        })
        .collect()
}

/// The Desktop folder of these places as their settings name it now.
pub fn folder_of(places: &Places) -> Option<PathBuf> {
    let home = places.home.as_deref()?;
    let named = places
        .config
        .as_deref()
        .and_then(|config| fs::read_to_string(config.join("user-dirs.dirs")).ok())
        .unwrap_or_default();
    folder(home, &named)
}

/// When a folder was last changed: an entry added, removed or renamed.
fn changed_at(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder).ok()?.modified().ok()
}

/// Reads the desktop, and says which folder was read and when that folder had last
/// changed before the reading began: a change after that is seen at the next look.
pub fn read(places: &Places) -> (Read, Option<PathBuf>, Option<SystemTime>) {
    let folder = folder_of(places);
    let stamp = folder.as_deref().and_then(changed_at);
    let entries = folder
        .as_deref()
        .map(|folder| entries(folder, ITEMS))
        .unwrap_or_default();
    let read = Read {
        home: places.home.clone(),
        entries,
    };
    (read, folder, stamp)
}

/// The desktop of these places: read at once, and again whenever its folder changes
/// (looked at once a second). Everything happens on a thread of its own.
pub fn watch(places: &Places) -> impl Stream<Item = Read> {
    let places = places.clone();
    iced::stream::channel(1, |mut output: mpsc::Sender<Read>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        let spawned = std::thread::Builder::new().name("desktop".into()).spawn(move || {
            let mut seen: Option<(Option<PathBuf>, Option<SystemTime>)> = None;
            let mut sent: Option<Read> = None;
            let mut settling = false;
            loop {
                let folder = folder_of(&places);
                let now = (folder.clone(), folder.as_deref().and_then(changed_at));
                if settling || seen.as_ref() != Some(&now) {
                    let (read, folder, stamp) = read(&places);
                    // A folder that changed a moment ago is read once more: a
                    // change in the same tick of the clock has the same time.
                    settling = stamp
                        .and_then(|stamp| stamp.elapsed().ok())
                        .is_some_and(|age| age < SETTLE);
                    seen = Some((folder, stamp));
                    if sent.as_ref() != Some(&read) {
                        sent = Some(read.clone());
                        if sender.unbounded_send(read).is_err() {
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
                if sender.is_closed() {
                    break;
                }
            }
        });
        if spawned.is_ok() {
            while let Some(read) = receiver.next().await {
                if output.send(read).await.is_err() {
                    break;
                }
            }
        }
        std::future::pending::<()>().await;
    })
}

/// Why an entry was not opened: `xdg-open` ended with this code.
fn problem_of(code: Option<i32>) -> String {
    match code {
        Some(2) => "it is no longer there".to_owned(),
        Some(3 | 4) => "nothing here opens it".to_owned(),
        Some(code) => format!("the opener ended with {code}"),
        None => "the opener was stopped".to_owned(),
    }
}

/// Opens a file or folder with the application the system has for its kind
/// (`xdg-open`). Returns what went wrong, if it did within a few seconds: that nothing
/// opens the kind is known at once, and an application that is still there after that
/// has opened it.
///
/// A launcher (a `.desktop` file) is not started from the desktop: it says itself what
/// to run, and a file that got there from anywhere would be run by a press.
pub fn open(path: &Path) -> Option<String> {
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("desktop"))
    {
        return Some("launchers do not start from here".to_owned());
    }
    if fs::symlink_metadata(path).is_err() {
        return Some(problem_of(Some(2)));
    }
    let mut opener = match std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .spawn()
    {
        Ok(opener) => opener,
        Err(error) => return Some(format!("xdg-open: {error}")),
    };
    for _ in 0..50 {
        match opener.try_wait() {
            Ok(Some(status)) if status.success() => return None,
            Ok(Some(status)) => return Some(problem_of(status.code())),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    // Still running: it is the application itself. It is waited for, so that it does
    // not stay behind when it ends.
    std::thread::spawn(move || {
        let _ = opener.wait();
    });
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("amity-desktop-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_desktop_is_the_users_desktop_folder() {
        let home = PathBuf::from("/home/ada");
        // Without the file, and with one that says nothing of it: `Desktop`.
        assert_eq!(folder(&home, ""), Some(home.join("Desktop")));
        assert_eq!(
            folder(&home, "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n"),
            Some(home.join("Desktop"))
        );
        // As the file names it: under the home directory, or anywhere.
        let named = "# written by xdg-user-dirs\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\n";
        assert_eq!(folder(&home, named), Some(home.join("Schreibtisch")));
        assert_eq!(
            folder(&home, "XDG_DESKTOP_DIR=\"/mnt/desk\"\n"),
            Some(PathBuf::from("/mnt/desk"))
        );
        // The home directory itself means that there is no Desktop folder.
        assert_eq!(folder(&home, "XDG_DESKTOP_DIR=\"$HOME/\"\n"), None);
        assert_eq!(folder(&home, "XDG_DESKTOP_DIR=\"$HOME\"\n"), None);
        // What is not a place is not taken for one.
        assert_eq!(
            folder(&home, "XDG_DESKTOP_DIR=\"$HOMEWORK/x\"\n"),
            Some(home.join("Desktop"))
        );
        assert_eq!(
            folder(&home, "XDG_DESKTOP_DIR=\"relative\"\n"),
            Some(home.join("Desktop"))
        );
    }

    #[test]
    fn what_is_in_the_desktop_folder_is_listed_by_name() {
        let folder = scratch("listed");
        fs::create_dir_all(folder.join("notes")).unwrap();
        fs::create_dir_all(folder.join("Archive")).unwrap();
        fs::write(folder.join("README.txt"), "read me").unwrap();
        fs::write(folder.join("budget.ods"), "").unwrap();
        fs::write(folder.join(".hidden"), "").unwrap();

        let listed: Vec<(String, bool)> = entries(&folder, 100)
            .into_iter()
            .map(|entry| (entry.name, entry.folder))
            .collect();
        assert_eq!(
            listed,
            [
                ("Archive".to_owned(), true),
                ("budget.ods".to_owned(), false),
                ("notes".to_owned(), true),
                ("README.txt".to_owned(), false),
            ]
        );
        // Of more entries than are shown, the first by name are: whatever order the
        // folder gives them in, and however many hidden ones there are.
        for number in 0..40 {
            fs::write(folder.join(format!(".hidden-{number}")), "").unwrap();
            fs::write(folder.join(format!("zz-{number:02}")), "").unwrap();
        }
        let first: Vec<String> = entries(&folder, 3).into_iter().map(|entry| entry.name).collect();
        assert_eq!(first, ["Archive", "budget.ods", "notes"]);
        // A folder that is not there has nothing.
        assert!(entries(&folder.join("nothing"), 100).is_empty());
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_desktop_is_read_from_the_places_it_is_given() {
        let home = scratch("places");
        let config = home.join("settings");
        fs::create_dir_all(home.join("Desk/photos")).unwrap();
        fs::create_dir_all(&config).unwrap();
        fs::write(home.join("Desk/notes.txt"), "x").unwrap();
        fs::write(config.join("user-dirs.dirs"), "XDG_DESKTOP_DIR=\"$HOME/Desk\"\n").unwrap();
        let places = Places {
            home: Some(home.clone()),
            config: Some(config),
        };
        let (found, folder, stamp) = read(&places);
        assert_eq!(folder, Some(home.join("Desk")));
        assert!(stamp.is_some());
        assert_eq!(found.home, Some(home.clone()));
        let names: Vec<&str> = found.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["notes.txt", "photos"]);

        // Without a home directory there is nothing, and nothing is read.
        let (nothing, folder, stamp) = read(&Places::default());
        assert_eq!((nothing, folder, stamp), (Read::default(), None, None));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn what_is_not_opened_says_why() {
        assert_eq!(problem_of(Some(2)), "it is no longer there");
        assert_eq!(problem_of(Some(3)), "nothing here opens it");
        assert_eq!(problem_of(Some(4)), "nothing here opens it");
        assert_eq!(problem_of(Some(1)), "the opener ended with 1");
        // Nothing is started for what is gone, or for a launcher.
        let folder = scratch("open");
        assert_eq!(
            open(&folder.join("gone.txt")).as_deref(),
            Some("it is no longer there")
        );
        fs::write(folder.join("Tool.desktop"), "[Desktop Entry]\nExec=true\n").unwrap();
        assert_eq!(
            open(&folder.join("Tool.desktop")).as_deref(),
            Some("launchers do not start from here")
        );
        let _ = fs::remove_dir_all(&folder);
    }
}
