//! Spaces on Linux (decision 0009): project workspaces with their own files, a quota,
//! folders shared into them, applications grouped by Space, and the session each Space
//! had.
//!
//! - [`catalog`]: the Spaces, their quotas and shares, and which one is visible.
//! - [`places`]: where a Space's files are, and the variables its applications get.
//! - [`environment`]: a Space's environment document.
//! - [`storage`]: a Space's folder (a btrfs subvolume where it can be), its quota (a btrfs
//!   qgroup limit) and its usage.
//! - [`landlock`]: what an application started in a Space may reach, and applying that.
//! - [`launch`]: the systemd user slice of a Space, starting applications in it, and
//!   finding the Space of a running process.
//! - [`session`]: the windows each Space had, and how they come back after a reboot.
//!
//! Commands the system runs (`btrfs`, `stat`, `systemctl`) go through [`Tool`], so that
//! tests stand in for them. Nothing here invents a Space, a file or a process: what is
//! shown comes from the catalogue and the system.

pub mod catalog;
pub mod environment;
pub mod landlock;
pub mod launch;
pub mod places;
pub mod session;
pub mod storage;

use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};

pub use catalog::{Catalog, CatalogError, Share, Space, SpaceId};
pub use places::{Places, SpacePlaces};

/// How the system's programs are run. Tests bring their own.
pub trait Tool {
    /// Runs `program` with `arguments`. Returns what it printed, or what it said went
    /// wrong.
    fn run(&self, program: &str, arguments: &[&str]) -> Result<String, String>;
}

/// The system's programs.
pub struct System;

impl Tool for System {
    fn run(&self, program: &str, arguments: &[&str]) -> Result<String, String> {
        let output = Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            // Their words are read here: they are asked for in one language.
            .env("LC_ALL", "C")
            .output()
            .map_err(|error| format!("{program} could not be run: {error}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let said = String::from_utf8_lossy(&output.stderr);
            let line = said
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim();
            Err(if line.is_empty() {
                format!("{program} ended with {}", output.status)
            } else {
                line.to_owned()
            })
        }
    }
}

/// Replaces `path` with `bytes` in one step: a new file beside it is written and synced,
/// then renamed over it, and the folder is synced. A reader sees the old content or the
/// new one, never a part of either, and a failure leaves the old file as it was.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder to write in"))?;
    fs::create_dir_all(folder)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?
        .to_string_lossy()
        .into_owned();
    let partial = folder.join(format!(".{name}.partial-{}", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&partial)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&partial, path)?;
        fs::File::open(folder)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

#[cfg(test)]
pub(crate) mod testing {
    use std::{cell::RefCell, path::PathBuf};

    use super::Tool;

    /// A stand-in for the system's programs: it answers by the words a request contains
    /// and keeps what it was asked.
    pub struct Fake {
        pub answers: Vec<(&'static str, Result<String, String>)>,
        pub asked: RefCell<Vec<String>>,
    }

    impl Fake {
        pub fn new(answers: &[(&'static str, Result<&str, &str>)]) -> Fake {
            Fake {
                answers: answers
                    .iter()
                    .map(|(words, answer)| (*words, answer.map(str::to_owned).map_err(str::to_owned)))
                    .collect(),
                asked: RefCell::new(Vec::new()),
            }
        }

        pub fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
    }

    impl Tool for Fake {
        fn run(&self, program: &str, arguments: &[&str]) -> Result<String, String> {
            let request = format!("{program} {}", arguments.join(" "));
            self.asked.borrow_mut().push(request.clone());
            self.answers
                .iter()
                .find(|(words, _)| request.contains(words))
                .map_or(Ok(String::new()), |(_, answer)| answer.clone())
        }
    }

    /// A folder of the test's own.
    pub fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("amity-spaces-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whole() {
        let folder = testing::scratch("atomic");
        let file = folder.join("deep/spaces.json");
        write_atomically(&file, b"one").unwrap();
        write_atomically(&file, b"two").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        // Nothing is left beside it.
        let names: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(names.len(), 1);
        let _ = fs::remove_dir_all(&folder);
    }
}
