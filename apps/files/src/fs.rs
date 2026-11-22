//! What Files reads and does on disk (design screenshot 08): a folder's items, what kind
//! each is, the Git state of a folder inside a repository, the search of a folder, the
//! trash (the freedesktop.org trash specification), copying and moving, the disk's space.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// An item of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Item {
    /// The ending of its name, in small letters ("gd").
    pub fn ending(&self) -> String {
        if self.folder {
            return String::new();
        }
        match self.name.rsplit_once('.') {
            Some((stem, ending)) if !stem.is_empty() => ending.to_lowercase(),
            _ => String::new(),
        }
    }
}

/// The items of a folder: folders first, then by name; hidden ones only when asked.
pub fn list(folder: &Path, hidden: bool) -> Result<Vec<Item>, String> {
    let read = std::fs::read_dir(folder)
        .map_err(|error| format!("{} could not be read: {}", shown(folder), reason(&error)))?;
    let mut items: Vec<Item> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !hidden && name.starts_with('.') {
                return None;
            }
            let path = entry.path();
            let metadata = std::fs::metadata(&path)
                .or_else(|_| std::fs::symlink_metadata(&path))
                .ok()?;
            Some(Item {
                folder: metadata.is_dir(),
                size: metadata.len(),
                modified: metadata.modified().ok(),
                name,
                path,
            })
        })
        .take(10_000)
        .collect();
    items.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| natural(&a.name).cmp(&natural(&b.name)))
    });
    Ok(items)
}

/// A name for sorting: small letters, numbers by their value ("file 2" before "file 10").
fn natural(name: &str) -> Vec<(u8, String)> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut digits = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_digit() != digits && !current.is_empty() {
            parts.push((
                u8::from(digits),
                if digits {
                    format!("{current:0>20}")
                } else {
                    current.clone()
                },
            ));
            current.clear();
        }
        digits = c.is_ascii_digit();
        current.push(c);
    }
    if !current.is_empty() {
        parts.push((
            u8::from(digits),
            if digits {
                format!("{current:0>20}")
            } else {
                current
            },
        ));
    }
    parts
}

fn reason(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => "it is not yours".to_owned(),
        std::io::ErrorKind::NotFound => "it is not there".to_owned(),
        std::io::ErrorKind::AlreadyExists => "something of that name is there already".to_owned(),
        std::io::ErrorKind::StorageFull => "the disk is full".to_owned(),
        _ => {
            let text = error.to_string();
            text.split(" (os error").next().unwrap_or(&text).to_lowercase()
        }
    }
}

fn shown(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// What kind of file an item is, in words.
pub fn kind(item: &Item) -> String {
    if item.folder {
        return "Folder".to_owned();
    }
    match item.ending().as_str() {
        "md" | "markdown" => "Markdown",
        "txt" => "Text",
        "gd" => "GDScript",
        "godot" | "tscn" | "tres" => "Godot resource",
        "rs" => "Rust",
        "js" | "mjs" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "py" => "Python",
        "json" => "JSON",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "sh" => "Shell script",
        "png" => "PNG image",
        "jpg" | "jpeg" => "JPEG image",
        "svg" => "SVG image",
        "gif" | "webp" => "Image",
        "pdf" => "PDF",
        "zip" | "tar" | "gz" | "xz" | "zst" => "Archive",
        "mp3" | "ogg" | "flac" | "wav" => "Audio",
        "mp4" | "webm" | "mkv" => "Video",
        "" => "File",
        other => return format!("{} file", other.to_uppercase()),
    }
    .to_owned()
}

/// Whether an item's start can be shown as text.
pub fn is_text(item: &Item) -> bool {
    matches!(
        item.ending().as_str(),
        "md" | "markdown"
            | "txt"
            | "gd"
            | "godot"
            | "tscn"
            | "tres"
            | "rs"
            | "js"
            | "mjs"
            | "ts"
            | "tsx"
            | "py"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "html"
            | "htm"
            | "css"
            | "sh"
            | "cfg"
            | "ini"
            | "conf"
            | "log"
            | "csv"
            | "xml"
            | "c"
            | "h"
            | "cpp"
            | "go"
            | "java"
            | "kt"
            | "swift"
            | "lua"
            | "rb"
    ) || item.name == "Makefile"
        || item.name == "Dockerfile"
}

pub fn is_image(item: &Item) -> bool {
    matches!(item.ending().as_str(), "png" | "jpg" | "jpeg")
}

/// The first lines of a text file (at most 64 KB read; nothing for a file that is not
/// text).
pub fn head(path: &Path, lines: usize) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(65536)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8(bytes).ok().or_else(|| None)?;
    Some(text.lines().take(lines).collect::<Vec<_>>().join("\n"))
}

/// A size in words: "4.2 KB", "1.9 GB".
pub fn size_words(bytes: u64) -> String {
    let value = bytes as f64;
    if value >= 1e9 {
        format!("{:.1} GB", value / 1e9)
    } else if value >= 1e6 {
        format!("{:.1} MB", value / 1e6)
    } else if value >= 1e3 {
        format!("{:.1} KB", value / 1e3)
    } else {
        format!("{bytes} bytes")
    }
}

/// When something was changed, as people say it: "12 min ago", "3 h ago", "yesterday".
pub fn ago(modified: Option<SystemTime>, now: SystemTime) -> String {
    let Some(modified) = modified else {
        return String::new();
    };
    let seconds = now.duration_since(modified).map_or(0, |ago| ago.as_secs());
    match seconds {
        0..=59 => "just now".to_owned(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86_399 => format!("{} h ago", seconds / 3600),
        86_400..=172_799 => "yesterday".to_owned(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

/// The Git state of a folder inside a repository: its branch, how many paths changed, and
/// a letter for each item of the folder that changed (M, A, D, R, ?).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Git {
    pub branch: String,
    pub changed: usize,
    pub marks: HashMap<String, char>,
}

/// Reads Git's state of `folder`, or none outside a repository.
pub fn git(folder: &Path) -> Option<Git> {
    let run = |arguments: &[&str]| -> Option<Vec<u8>> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        output.status.success().then_some(output.stdout)
    };
    let top = String::from_utf8(run(&["rev-parse", "--show-toplevel"])?)
        .ok()?
        .trim()
        .to_owned();
    let branch = String::from_utf8(run(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default())
        .ok()?
        .trim()
        .to_owned();
    let status = run(&["status", "--porcelain=v1", "-z", "--untracked-files=normal"])?;
    let folder = std::fs::canonicalize(folder).ok()?;
    let top = std::fs::canonicalize(top).ok()?;
    Some(parse_status(&status, &top, &folder, branch))
}

/// Git's porcelain status (v1, NUL-separated) as the marks of a folder's items.
pub fn parse_status(status: &[u8], top: &Path, folder: &Path, branch: String) -> Git {
    let mut git = Git {
        branch,
        ..Git::default()
    };
    let mut entries = status.split(|byte| *byte == 0).filter(|entry| entry.len() > 3);
    let relative = folder.strip_prefix(top).unwrap_or(Path::new("")).to_owned();
    while let Some(entry) = entries.next() {
        let (x, y) = (entry[0] as char, entry[1] as char);
        let path = String::from_utf8_lossy(&entry[3..]).into_owned();
        if x == 'R' || x == 'C' {
            // A rename names where it came from next.
            entries.next();
        }
        git.changed += 1;
        let mark = match (x, y) {
            ('?', _) => '?',
            ('A', _) => 'A',
            ('D', _) | (_, 'D') => 'D',
            ('R', _) => 'R',
            _ => 'M',
        };
        let path = Path::new(&path);
        if let Ok(inside) = path.strip_prefix(&relative) {
            let mut parts = inside.components();
            if let Some(first) = parts.next() {
                let name = first.as_os_str().to_string_lossy().into_owned();
                // A file of the folder itself, or a folder in which something changed.
                let marked = if parts.next().is_some() { 'M' } else { mark };
                git.marks.entry(name).or_insert(marked);
            }
        }
    }
    git
}

/// The changes Git sees in a file: its diff against the last commit (a new file whole).
pub fn changes(path: &Path) -> Result<String, String> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["diff", "--no-color", "HEAD", "--"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Git could not be run: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !text.trim().is_empty() {
        return Ok(text);
    }
    match head(path, 200) {
        Some(text) => Ok(text
            .lines()
            .map(|line| format!("+{line}"))
            .collect::<Vec<_>>()
            .join("\n")),
        None => Err("Git shows no change in it.".to_owned()),
    }
}

/// The items under a folder whose name has the words searched for (at most 200, looking
/// at most 20 000 folders deep and wide; hidden folders and build output are skipped).
pub fn search(folder: &Path, words: &str) -> Vec<Item> {
    let words = words.to_lowercase();
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    let mut looked = 0;
    while let Some(next) = waiting.pop() {
        looked += 1;
        if looked > 20_000 || found.len() >= 200 {
            break;
        }
        let Ok(items) = list(&next, false) else {
            continue;
        };
        for item in items {
            if item.name.to_lowercase().contains(&words) {
                found.push(item.clone());
            }
            if item.folder
                && !["node_modules", "target", ".git", "build", "dist"].contains(&item.name.as_str())
            {
                waiting.push(item.path.clone());
            }
        }
    }
    found.truncate(200);
    found
}

/// The trash of the home folder (`$XDG_DATA_HOME/Trash`).
pub fn trash_folder() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".local/share")
        });
    data.join("Trash")
}

/// Moves an item to the trash, with the note of where it was (to put it back).
pub fn trash(path: &Path) -> Result<PathBuf, String> {
    let trash = trash_folder();
    let files = trash.join("files");
    let info = trash.join("info");
    std::fs::create_dir_all(&files)
        .and_then(|_| std::fs::create_dir_all(&info))
        .map_err(|error| format!("The trash could not be made: {}", reason(&error)))?;
    let name = shown(path);
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem.to_owned(), format!(".{ending}")),
        _ => (name.clone(), String::new()),
    };
    let mut kept = name.clone();
    let mut number = 1;
    while files.join(&kept).symlink_metadata().is_ok() || info.join(format!("{kept}.trashinfo")).exists() {
        number += 1;
        kept = format!("{stem} {number}{ending}");
    }
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let note = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(&absolute),
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
    );
    std::fs::write(info.join(format!("{kept}.trashinfo")), note)
        .map_err(|error| format!("{name} could not be put in the trash: {}", reason(&error)))?;
    let target = files.join(&kept);
    if let Err(error) = std::fs::rename(path, &target) {
        // Another file system: copied, then removed.
        if error.raw_os_error() == Some(libc::EXDEV) {
            copy_all(path, &target)
                .and_then(|_| remove_all(path))
                .map_err(|error| format!("{name} could not be put in the trash: {error}"))?;
        } else {
            let _ = std::fs::remove_file(info.join(format!("{kept}.trashinfo")));
            return Err(format!(
                "{name} could not be put in the trash: {}",
                reason(&error)
            ));
        }
    }
    Ok(target)
}

/// Where a trashed item was, from its note.
pub fn trashed_from(item: &Path) -> Option<PathBuf> {
    let note = trash_folder()
        .join("info")
        .join(format!("{}.trashinfo", shown(item)));
    let text = std::fs::read_to_string(note).ok()?;
    let path = text.lines().find_map(|line| line.strip_prefix("Path="))?;
    Some(PathBuf::from(decode(path)))
}

/// Puts a trashed item back where it was.
pub fn restore(item: &Path) -> Result<PathBuf, String> {
    let to = trashed_from(item).ok_or("Where it was is not known.")?;
    if to.symlink_metadata().is_ok() {
        return Err(format!("{} is there again: nothing was moved.", shown(&to)));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|error| reason(&error))?;
    }
    std::fs::rename(item, &to).map_err(|error| format!("It could not be put back: {}", reason(&error)))?;
    let _ = std::fs::remove_file(
        trash_folder()
            .join("info")
            .join(format!("{}.trashinfo", shown(item))),
    );
    Ok(to)
}

/// Empties the trash.
pub fn empty_trash() -> Result<(), String> {
    let trash = trash_folder();
    for part in ["files", "info"] {
        if let Ok(entries) = std::fs::read_dir(trash.join(part)) {
            for entry in entries.flatten() {
                remove_all(&entry.path()).map_err(|error| error.to_string())?;
            }
        }
    }
    Ok(())
}

fn encode(path: &Path) -> String {
    let mut text = String::new();
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            text.push(char::from(*byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[index + 1..index + 3], 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Copies a file or a folder with everything in it.
pub fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(from)?;
    if metadata.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else if metadata.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

fn remove_all(path: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// A name for something new in a folder: `name`, else "name 2" and on.
pub fn free_name(folder: &Path, name: &str) -> String {
    if folder.join(name).symlink_metadata().is_err() {
        return name.to_owned();
    }
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem.to_owned(), format!(".{ending}")),
        _ => (name.to_owned(), String::new()),
    };
    (2..10_000)
        .map(|number| format!("{stem} {number}{ending}"))
        .find(|candidate| folder.join(candidate).symlink_metadata().is_err())
        .unwrap_or_else(|| name.to_owned())
}

/// Copies or moves items into a folder; a name that is there already gets a number.
pub fn paste(items: &[PathBuf], into: &Path, moving: bool) -> Result<usize, String> {
    let mut done = 0;
    for item in items {
        let name = shown(item);
        if into.starts_with(item) {
            return Err(format!("{name} cannot go into itself."));
        }
        let target = into.join(free_name(into, &name));
        let result = if moving {
            std::fs::rename(item, &target).or_else(|error| {
                if error.raw_os_error() == Some(libc::EXDEV) {
                    copy_all(item, &target).and_then(|_| remove_all(item))
                } else {
                    Err(error)
                }
            })
        } else {
            copy_all(item, &target)
        };
        result.map_err(|error| {
            format!(
                "{name} could not be {}: {}",
                if moving { "moved" } else { "copied" },
                reason(&error)
            )
        })?;
        done += 1;
    }
    Ok(done)
}

/// A name that can be given to a file or folder.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A name cannot be empty.".to_owned());
    }
    if name.contains('/') || name == "." || name == ".." {
        return Err("A name cannot have \"/\" in it.".to_owned());
    }
    Ok(())
}

/// The free and whole space of the disk a folder is on.
pub fn disk(folder: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a valid path and a statvfs this function owns.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stats) } != 0 {
        return None;
    }
    let block = stats.f_frsize as u64;
    Some((stats.f_bavail as u64 * block, stats.f_blocks as u64 * block))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("amity-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn items_are_listed_folders_first_numbers_by_value() {
        let here = folder("list");
        for name in ["file 10.txt", "file 2.txt", ".hidden", "Notes.md"] {
            std::fs::write(here.join(name), "x").unwrap();
        }
        std::fs::create_dir(here.join("zeta")).unwrap();
        let names: Vec<String> = list(&here, false)
            .unwrap()
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(names, ["zeta", "file 2.txt", "file 10.txt", "Notes.md"]);
        assert_eq!(list(&here, true).unwrap().len(), 5);
        let _ = std::fs::remove_dir_all(&here);
    }

    #[test]
    fn gits_status_marks_the_folders_items() {
        let status = b" M scripts/player.gd\0A  scripts/save_system.gd\0?? scripts/notes/todo.txt\0R  scripts/new.gd\0scripts/old.gd\0 M README.md\0";
        let git = parse_status(status, Path::new("/r"), Path::new("/r/scripts"), "main".into());
        assert_eq!(git.changed, 5);
        assert_eq!(git.marks.get("player.gd"), Some(&'M'));
        assert_eq!(git.marks.get("save_system.gd"), Some(&'A'));
        assert_eq!(git.marks.get("notes"), Some(&'M'));
        assert_eq!(git.marks.get("new.gd"), Some(&'R'));
        assert_eq!(git.marks.get("README.md"), None);
    }

    #[test]
    fn the_trash_keeps_where_things_were_and_puts_them_back() {
        let home = folder("trash");
        // SAFETY: this test is the only one of this module that reads the variable.
        unsafe { std::env::set_var("XDG_DATA_HOME", home.join("data")) };
        let file = home.join("plan.md");
        std::fs::write(&file, "x").unwrap();
        let first = trash(&file).unwrap();
        std::fs::write(&file, "y").unwrap();
        let second = trash(&file).unwrap();
        assert_eq!(first.file_name().unwrap(), "plan.md");
        assert_eq!(second.file_name().unwrap(), "plan 2.md");
        assert_eq!(trashed_from(&second), Some(file.clone()));
        assert_eq!(restore(&second).unwrap(), file);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "y");
        assert!(restore(&first).is_err());
        empty_trash().unwrap();
        assert!(list(&trash_folder().join("files"), true).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn copying_moving_and_names() {
        let here = folder("copy");
        std::fs::create_dir_all(here.join("a/inner")).unwrap();
        std::fs::write(here.join("a/inner/x.txt"), "x").unwrap();
        std::fs::create_dir(here.join("b")).unwrap();
        assert_eq!(paste(&[here.join("a")], &here.join("b"), false).unwrap(), 1);
        assert_eq!(paste(&[here.join("a")], &here.join("b"), false).unwrap(), 1);
        assert!(here.join("b/a/inner/x.txt").is_file() && here.join("b/a 2/inner/x.txt").is_file());
        assert!(paste(&[here.join("b")], &here.join("b/a"), true).is_err());
        assert_eq!(free_name(&here, "a"), "a 2");
        assert!(check_name("x/y").is_err() && check_name("ok").is_ok());
        assert_eq!(search(&here, "x.t").len(), 3);
        let _ = std::fs::remove_dir_all(&here);
    }

    #[test]
    fn words_for_sizes_kinds_and_times() {
        assert_eq!(size_words(4200), "4.2 KB");
        assert_eq!(size_words(512), "512 bytes");
        let item = |name: &str| Item {
            name: name.into(),
            path: PathBuf::from(name),
            folder: false,
            size: 0,
            modified: None,
        };
        assert_eq!(kind(&item("player.gd")), "GDScript");
        assert_eq!(kind(&item("data.xyz")), "XYZ file");
        assert!(is_text(&item("player.gd")) && is_image(&item("sky.PNG")));
        let now = SystemTime::now();
        assert_eq!(
            ago(Some(now - std::time::Duration::from_secs(720)), now),
            "12 min ago"
        );
    }
}
