//! The trash of the home directory, as the freedesktop.org Trash specification 1.0
//! defines it: `$XDG_DATA_HOME/Trash/files` holds what was thrown away and
//! `Trash/info/NAME.trashinfo` says where each item was and when it was deleted.
//!
//! Only the home trash is handled; a file on another file system is refused instead of
//! copied (the specification's per-volume trash directories are not implemented).

use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use chrono::{Local, NaiveDateTime};

const DATE_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

/// The data directory of a session: `$XDG_DATA_HOME` when it is an absolute path (the
/// specification has anything else ignored), `~/.local/share` otherwise.
fn data_home(configured: Option<OsString>, home: &Path) -> PathBuf {
    configured
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"))
}

/// The home trash directory of a home directory.
pub fn home_trash(home: &Path) -> PathBuf {
    data_home(std::env::var_os("XDG_DATA_HOME"), home).join("Trash")
}

/// One item in the trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Its name in `files/`.
    pub name: String,
    /// Where it was before it was thrown away.
    pub original: PathBuf,
    /// When it was deleted, in local time; `None` when its record does not say.
    pub deleted: Option<NaiveDateTime>,
}

/// Escapes a path for a trashinfo file: everything but unreserved characters and `/`.
fn encode(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.as_os_str().as_bytes() {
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
    let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        // "%XX" with two hexadecimal digits is one byte; anything else stands for itself.
        let escaped = match &bytes[index..] {
            [b'%', high, low, ..] => hex(*high).zip(hex(*low)).map(|(high, low)| high * 16 + low),
            _ => None,
        };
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
    // File names are bytes, not necessarily text.
    PathBuf::from(OsString::from_vec(out))
}

/// Reads a record's `Path` and `DeletionDate`.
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

/// Where the record of the item called `name` is.
fn record_of(trash: &Path, name: &OsStr) -> PathBuf {
    let mut file = name.to_os_string();
    file.push(".trashinfo");
    trash.join("info").join(file)
}

/// The items in a trash directory, in no particular order. Items whose names are not
/// text are left out (they stay in the trash until it is emptied).
pub fn items(trash: &Path) -> Vec<Item> {
    let Ok(entries) = fs::read_dir(trash.join("files")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let info = fs::read_to_string(record_of(trash, OsStr::new(&name))).unwrap_or_default();
            let (original, deleted) = parse_info(&info);
            Some(Item {
                original: original.unwrap_or_else(|| PathBuf::from(&name)),
                name,
                deleted,
            })
        })
        .collect()
}

/// Deletes one item and, once it is gone, its record.
fn remove(trash: &Path, name: &OsStr) -> io::Result<()> {
    let file = trash.join("files").join(name);
    // A link is deleted as a link, whatever it points to.
    if fs::symlink_metadata(&file)?.is_dir() {
        fs::remove_dir_all(&file)?;
    } else {
        fs::remove_file(&file)?;
    }
    let _ = fs::remove_file(record_of(trash, name));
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
        .filter(|item| remove(trash, OsStr::new(&item.name)).is_ok())
        .count()
}

/// Deletes the records whose item is gone. The record of an item that is still there is
/// what lets it be restored, and is kept.
fn remove_orphan_records(trash: &Path) {
    let Ok(entries) = fs::read_dir(trash.join("info")) else {
        return;
    };
    for entry in entries.flatten() {
        let record = entry.file_name();
        let Some(name) = record.as_bytes().strip_suffix(b".trashinfo") else {
            continue;
        };
        let item = trash.join("files").join(OsStr::from_bytes(name));
        if matches!(fs::symlink_metadata(&item), Err(error) if error.kind() == io::ErrorKind::NotFound) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Deletes everything in the trash for good. Returns how many items were deleted and
/// how many could not be.
pub fn empty(trash: &Path) -> (usize, usize) {
    let (mut deleted, mut failed) = (0, 0);
    if let Ok(entries) = fs::read_dir(trash.join("files")) {
        for entry in entries.flatten() {
            match remove(trash, &entry.file_name()) {
                Ok(()) => deleted += 1,
                Err(_) => failed += 1,
            }
        }
    }
    remove_orphan_records(trash);
    (deleted, failed)
}

/// Renames without replacing what may be at the new name.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::{
        fs::{renameat_with, RenameFlags, CWD},
        io::Errno,
    };
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        // A file system that cannot do this in one step: look first, then rename.
        Err(Errno::INVAL | Errno::NOSYS) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        Err(error) => Err(error.into()),
    }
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
    // The record is created first and exclusively: its name reserves the item's name.
    for attempt in 0..10_000 {
        let name = if attempt == 0 {
            original.clone()
        } else {
            format!("{original}.{attempt}")
        };
        let record_path = record_of(trash, OsStr::new(&name));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&record_path)
        {
            Ok(mut file) => {
                let moved = file
                    .write_all(record.as_bytes())
                    .and_then(|()| rename_new(&path, &files.join(&name)));
                match moved {
                    Ok(()) => return Ok(name),
                    Err(error) => {
                        let _ = fs::remove_file(&record_path);
                        // An item without a record has this name: it is not replaced.
                        if error.kind() != io::ErrorKind::AlreadyExists {
                            return Err(error);
                        }
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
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
    if let Some(parent) = item.original.parent() {
        fs::create_dir_all(parent)?;
    }
    rename_new(&trash.join("files").join(name), &item.original).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(io::ErrorKind::AlreadyExists, "something is at the original place")
        } else {
            error
        }
    })?;
    let _ = fs::remove_file(record_of(trash, OsStr::new(name)));
    Ok(item.original)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{file, scratch};

    #[test]
    fn paths_survive_the_record() {
        let path = Path::new("/home/u/My Files/100% done & more/ünïcode.txt");
        let encoded = encode(path);
        assert!(encoded.is_ascii() && !encoded.contains(' '));
        assert_eq!(decode(&encoded), path);
        assert_eq!(decode("/plain/path"), Path::new("/plain/path"));
        // A name that is not text comes back byte for byte.
        let bytes = Path::new(OsStr::from_bytes(b"/home/u/caf\xe9.txt"));
        assert_eq!(decode(&encode(bytes)), bytes);
        // Percent signs that do not introduce two hexadecimal digits are kept.
        for literal in ["/odd%/name%4", "/sign%+4", "/x%zz", "/end%"] {
            assert_eq!(decode(literal), Path::new(literal));
        }
    }

    #[test]
    fn the_data_directory_must_be_absolute() {
        let home = Path::new("/home/u");
        assert_eq!(data_home(None, home), home.join(".local/share"));
        assert_eq!(data_home(Some("/data".into()), home), Path::new("/data"));
        assert_eq!(
            data_home(Some("relative/data".into()), home),
            home.join(".local/share")
        );
        assert_eq!(data_home(Some("".into()), home), home.join(".local/share"));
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
        // Something is at the second item's place now: it is not put over it.
        file(root.join("other/note.txt"), 99);
        assert!(restore(&trash, "note.txt.1").is_err());
        assert_eq!(fs::read(root.join("other/note.txt")).unwrap().len(), 99);
        assert_eq!(fs::read(trash.join("files/note.txt.1")).unwrap().len(), 20);
        assert!(restore(&trash, "note.txt").is_err());
        assert!(move_to_trash(&root.join("missing"), &trash).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_item_without_a_record_is_not_replaced() {
        let root = scratch("orphan");
        let trash = root.join("Trash");
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::write(trash.join("files/note.txt"), "an item whose record was lost").unwrap();
        file(root.join("docs/note.txt"), 10);

        assert_eq!(
            move_to_trash(&root.join("docs/note.txt"), &trash).unwrap(),
            "note.txt.1"
        );
        assert_eq!(
            fs::read(trash.join("files/note.txt")).unwrap(),
            b"an item whose record was lost"
        );
        assert!(!trash.join("info/note.txt.trashinfo").exists());
        assert!(trash.join("info/note.txt.1.trashinfo").exists());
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
        // A link in the trash is deleted as a link: what it points to stays.
        file(root.join("kept/precious.txt"), 5);
        std::os::unix::fs::symlink(root.join("kept"), trash.join("files/link")).unwrap();

        let now = NaiveDateTime::parse_from_str("2026-11-21T12:00:00", DATE_FORMAT).unwrap();
        assert_eq!(purge_older_than(&trash, 30, now), 1);
        let mut left: Vec<String> = items(&trash).into_iter().map(|item| item.name).collect();
        left.sort();
        assert_eq!(left, ["link", "new", "undated"]);
        assert_eq!(empty(&trash), (3, 0));
        assert!(items(&trash).is_empty());
        assert_eq!(fs::read_dir(trash.join("info")).unwrap().count(), 0);
        assert!(root.join("kept/precious.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_record_is_deleted_only_when_its_item_is_gone() {
        let root = scratch("records");
        let trash = root.join("Trash");
        file(trash.join("files/still-here"), 5);
        file(trash.join("info/still-here.trashinfo"), 5);
        file(trash.join("info/gone.trashinfo"), 5);
        file(trash.join("info/not-a-record"), 5);

        remove_orphan_records(&trash);

        assert!(trash.join("info/still-here.trashinfo").exists());
        assert!(!trash.join("info/gone.trashinfo").exists());
        assert!(trash.join("info/not-a-record").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
