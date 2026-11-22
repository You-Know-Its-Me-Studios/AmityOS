//! `amity-space-quota FOLDER BYTES`: sets the storage limit of a workspace's btrfs
//! subvolume (decision 0011), as root through pkexec, for the user who asked
//! (`PKEXEC_UID`). BYTES 0 removes the limit. It refuses a folder that is not one of that
//! user's workspaces (`~/.local/share/amityos/spaces/<id>`, an id above 1) or not a
//! subvolume, and turns btrfs quotas on for the file system when they are off.
//!
//! The exit status is 0 when the limit is set, 2 for a request it refuses, 1 when btrfs
//! refused.

use std::{os::unix::fs::MetadataExt, path::PathBuf, process::Command};

fn main() {
    std::process::exit(match run() {
        Ok(()) => 0,
        Err((code, why)) => {
            eprintln!("amity-space-quota: {why}");
            code
        }
    });
}

/// The home folder of the user with this id, from the password database.
fn home_of(uid: u32) -> Option<PathBuf> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let home = fields.get(5)?;
        (fields.get(2)?.parse::<u32>().ok()? == uid).then(|| PathBuf::from(home))
    })
}

fn run() -> Result<(), (i32, String)> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, bytes] = arguments.as_slice() else {
        return Err((2, "use: amity-space-quota FOLDER BYTES".to_owned()));
    };
    let bytes: u64 = bytes
        .parse()
        .map_err(|_| (2, "BYTES is a whole number".to_owned()))?;
    let uid: u32 = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|uid| uid.parse().ok())
        .ok_or((2, "it is run through pkexec only".to_owned()))?;
    let home = home_of(uid).ok_or((2, format!("user {uid} has no home folder")))?;
    let spaces = home.join(".local/share/amityos/spaces");
    let folder = PathBuf::from(folder)
        .canonicalize()
        .map_err(|error| (2, format!("{folder}: {error}")))?;
    // A user without workspaces has no such folder.
    let spaces = spaces.canonicalize().map_err(|_| {
        (
            2,
            format!("{} is not one of this user's workspaces", folder.display()),
        )
    })?;
    // One of the user's workspaces: spaces/<id>, never Personal (1) or anything deeper.
    let id: Option<u64> = folder
        .strip_prefix(&spaces)
        .ok()
        .filter(|rest| rest.components().count() == 1)
        .and_then(|rest| rest.to_str()?.parse().ok());
    if !id.is_some_and(|id| id > 1) {
        return Err((
            2,
            format!("{} is not one of this user's workspaces", folder.display()),
        ));
    }
    let metadata = std::fs::metadata(&folder).map_err(|error| (2, error.to_string()))?;
    if metadata.uid() != uid || metadata.ino() != 256 {
        return Err((
            2,
            format!("{} is not this user's btrfs subvolume", folder.display()),
        ));
    }
    let btrfs = |arguments: &[&str]| -> Result<(), (i32, String)> {
        let output = Command::new("btrfs")
            .args(arguments)
            .env("LC_ALL", "C")
            .output()
            .map_err(|error| (1, format!("btrfs could not be run: {error}")))?;
        if output.status.success() {
            Ok(())
        } else {
            Err((1, String::from_utf8_lossy(&output.stderr).trim().to_owned()))
        }
    };
    let path = folder.display().to_string();
    if bytes > 0 {
        // Quotas are off on a new file system; turning them on twice changes nothing.
        btrfs(&["quota", "enable", &path])?;
    }
    let limit = if bytes == 0 {
        "none".to_owned()
    } else {
        bytes.to_string()
    };
    btrfs(&["qgroup", "limit", &limit, &path])
}
