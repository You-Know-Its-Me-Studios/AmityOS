//! The trash of the home directory, as the freedesktop.org Trash specification 1.0
//! defines it: `$XDG_DATA_HOME/Trash/files` holds what was thrown away and
//! `Trash/info/NAME.trashinfo` says where each item was and when it was deleted.
//!
//! Only the home trash is handled; a file on another file system is refused instead of
//! copied (the specification's per-volume trash directories are not implemented).

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use chrono::{Local, NaiveDateTime};

const DATE_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

/// The home trash directory of a home directory.
pub fn home_trash(home: &Path) -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("Trash")
}

/// One item in the trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Its name in `files/`.
    pub name: String,
    /// Where it was before it was thrown away.
    pub original: PathBuf,
    /// When it was deleted, in local time; `None` when its info file does not say.
    pub deleted: Option<NaiveDateTime>,
}

/// Escapes a path for a trashinfo file: everything but unreserved characters and `/`.
fn encode(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn decode(text: &str) -> PathBuf {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        // "%XX" with two hexadecimal digits is one byte; anything else stands for itself.
        let escaped = (bytes[index] == b'%' && index + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[index + 1..index + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                index += 3;
            }
            None => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

/// Reads a trashinfo file's `Path` and `DeletionDate`.
fn parse_info(text: &str) -> (Option<PathBuf>, Option<NaiveDateTime>) {
    let (mut path, mut deleted) = (None, None);
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("Path=") {
            path = Some(decode(value.trim()));
        } else if let Some(value) = line.strip_prefix("DeletionDate=") {
            deleted = NaiveDateTime::parse_from_str(value.trim(), DATE_FORMAT).ok();
        }
    }
    (path, deleted)
}

/// The items in a trash directory, in no particular order.
pub fn items(trash: &Path) -> Vec<Item> {
    let Ok(entries) = fs::read_dir(trash.join("files")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let info =
                fs::read_to_string(trash.join("info").join(format!("{name}.trashinfo"))).unwrap_or_default();
            let (original, deleted) = parse_info(&info);
            Some(Item {
                original: original.unwrap_or_else(|| PathBuf::from(&name)),
                name,
                deleted,
            })
        })
        .collect()
}

fn remove(trash: &Path, name: &str) -> io::Result<()> {
    let file = trash.join("files").join(name);
    if file.is_dir() && !file.is_symlink() {
        fs::remove_dir_all(&file)?;
    } else {
        fs::remove_file(&file)?;
    }
    let _ = fs::remove_file(trash.join("info").join(format!("{name}.trashinfo")));
    Ok(())
}

/// Deletes for good every item that has been in the trash for `days` days or more.
/// Items without a deletion date are kept. Returns how many were deleted.
pub fn purge_older_than(trash: &Path, days: i64, now: NaiveDateTime) -> usize {
    items(trash)
        .into_iter()
        .filter(|item| {
            item.deleted
                .is_some_and(|deleted| (now - deleted).num_days() >= days)
        })
        .filter(|item| remove(trash, &item.name).is_ok())
        .count()
}

/// Deletes everything in the trash for good. Returns how many items were deleted.
pub fn empty(trash: &Path) -> usize {
    let deleted = items(trash)
        .into_iter()
        .filter(|item| remove(trash, &item.name).is_ok())
        .count();
    // Info files whose item is gone are of no use.
    if let Ok(entries) = fs::read_dir(trash.join("info")) {
        for entry in entries.flatten() {
            let _ = fs::remove_file(entry.path());
        }
    }
    deleted
}

/// Moves a file or directory to the trash and returns its name there.
pub fn move_to_trash(path: &Path, trash: &Path) -> io::Result<String> {
    let path = fs::canonicalize(path.parent().unwrap_or(Path::new("/")))?.join(
        path.file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?,
    );
    if path.starts_with(trash) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "already in the trash",
        ));
    }
    fs::symlink_metadata(&path)?;
    let (files, info) = (trash.join("files"), trash.join("info"));
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;
    let original = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("item")
        .to_owned();
    let record = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(&path),
        Local::now().naive_local().format(DATE_FORMAT)
    );
    // The info file is created first and exclusively: its name reserves the item's name.
    for attempt in 0..10_000 {
        let name = if attempt == 0 {
            original.clone()
        } else {
            format!("{original}.{attempt}")
        };
        let info_path = info.join(format!("{name}.trashinfo"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path)
        {
            Ok(mut file) => {
                let moved = file
                    .write_all(record.as_bytes())
                    .and_then(|()| fs::rename(&path, files.join(&name)));
                if let Err(error) = moved {
                    let _ = fs::remove_file(&info_path);
                    return Err(error);
                }
                return Ok(name);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name in the trash",
    ))
}

/// Puts an item back where it was. Fails when something is there now.
pub fn restore(trash: &Path, name: &str) -> io::Result<PathBuf> {
    let item = items(trash)
        .into_iter()
        .find(|item| item.name == name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not in the trash"))?;
    if !item.original.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the original place is not recorded",
        ));
    }
    if fs::symlink_metadata(&item.original).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "something is at the original place",
        ));
    }
    if let Some(parent) = item.original.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(trash.join("files").join(name), &item.original)?;
    let _ = fs::remove_file(trash.join("info").join(format!("{name}.trashinfo")));
    Ok(item.original)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{file, scratch};

    #[test]
    fn paths_survive_the_info_file() {
        let path = Path::new("/home/u/My Files/100% done & more/ünïcode.txt");
        let encoded = encode(path);
        assert!(encoded.is_ascii() && !encoded.contains(' '));
        assert_eq!(decode(&encoded), path);
        assert_eq!(decode("/plain/path"), Path::new("/plain/path"));
        // A stray percent sign is kept as it is.
        assert_eq!(decode("/odd%/name%4"), Path::new("/odd%/name%4"));
    }

    #[test]
    fn items_go_to_the_trash_and_come_back() {
        let root = scratch("trash");
        let trash = root.join("Trash");
        file(root.join("docs/note.txt"), 10);
        file(root.join("other/note.txt"), 20);

        let first = move_to_trash(&root.join("docs/note.txt"), &trash).unwrap();
        let second = move_to_trash(&root.join("other/note.txt"), &trash).unwrap();
        assert_eq!(first, "note.txt");
        assert_eq!(second, "note.txt.1");
        assert!(!root.join("docs/note.txt").exists());

        let mut listed = items(&trash);
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(listed.len(), 2);
        assert!(listed[0].original.ends_with("docs/note.txt"));
        assert!(listed[0].deleted.is_some());

        assert!(restore(&trash, "note.txt").unwrap().ends_with("docs/note.txt"));
        assert_eq!(fs::read(root.join("docs/note.txt")).unwrap().len(), 10);
        // Something is at the original place now: the second restore of that name fails.
        assert!(restore(&trash, "note.txt").is_err());
        assert!(move_to_trash(&root.join("missing"), &trash).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_old_items_are_purged() {
        let root = scratch("purge");
        let trash = root.join("Trash");
        for (name, date) in [
            ("old", "2026-10-01T10:00:00"),
            ("new", "2026-11-15T10:00:00"),
            ("undated", "nonsense"),
        ] {
            file(trash.join("files").join(name), 5);
            file(trash.join("info").join(format!("{name}.trashinfo")), 0);
            fs::write(
                trash.join("info").join(format!("{name}.trashinfo")),
                format!("[Trash Info]\nPath=/home/u/{name}\nDeletionDate={date}\n"),
            )
            .unwrap();
        }
        let now = NaiveDateTime::parse_from_str("2026-11-21T12:00:00", DATE_FORMAT).unwrap();
        assert_eq!(purge_older_than(&trash, 30, now), 1);
        let mut left: Vec<String> = items(&trash).into_iter().map(|item| item.name).collect();
        left.sort();
        assert_eq!(left, ["new", "undated"]);
        assert_eq!(empty(&trash), 2);
        assert!(items(&trash).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
