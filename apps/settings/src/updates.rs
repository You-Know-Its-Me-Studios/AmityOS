//! The system code behind Settings > Updates (design screenshot 37): the running version
//! (os-release's `IMAGE_VERSION`), looking for a new one and installing it through
//! systemd's update service (`updatectl check`, `updatectl update`; decision 0009), and
//! what is published about a version beside its parts (`amityos_VERSION.notes.json`:
//! its release notes and download size), found at the address the update definitions
//! name.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use serde::Deserialize;

/// Where the update definitions are; tests and captures name others.
pub const DEFINITIONS_ENV: &str = "AMITY_SYSUPDATE_DIR";

/// The running version: os-release's `IMAGE_VERSION`, else `VERSION_ID`.
pub fn running_version(os_release: &str) -> Option<String> {
    let value = |key: &str| {
        os_release.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
        })
    };
    value("IMAGE_VERSION")
        .or_else(|| value("VERSION_ID"))
        .filter(|version| !version.is_empty())
}

fn looks_like_version(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_digit())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '~' | '-' | '+' | '_'))
}

/// The newest version `updatectl check` found: the one after its arrow ("0.1.0 → 0.2.0");
/// `None` when it says there is none.
pub fn checked_version(output: &str) -> Option<String> {
    for line in output.lines() {
        let line = line.trim();
        if let Some((_, after)) = line.split_once('→').or_else(|| line.split_once("->")) {
            if let Some(word) = after.split_whitespace().find(|word| looks_like_version(word)) {
                return Some(word.to_owned());
            }
        }
    }
    None
}

/// Runs `updatectl` with a time limit: what it printed, or why not.
fn updatectl(arguments: &[&str], limit: Duration) -> Result<String, String> {
    let mut child = Command::new("updatectl")
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .env("SYSTEMD_COLORS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "systemd's update service is not installed".to_owned(),
            _ => format!("updatectl could not be started: {error}"),
        })?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the update service did not answer".to_owned());
            }
        }
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(said)
    } else {
        let error = String::from_utf8_lossy(&output.stderr);
        Err(error
            .lines()
            .next()
            .unwrap_or("updatectl failed")
            .trim()
            .to_owned())
    }
}

/// Looks for a newer version.
pub fn check() -> Result<Option<String>, String> {
    updatectl(&["check"], Duration::from_secs(120)).map(|output| checked_version(&output))
}

/// Installs the newest version (into the other slot: it starts with the next restart).
pub fn install() -> Result<(), String> {
    updatectl(&["update"], Duration::from_secs(3600)).map(|_| ())
}

/// The address of the update folder: the `Path=` of the update definitions' `/usr`.
pub fn update_url(definitions: &Path) -> Option<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(definitions)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "transfer"))
        .collect();
    files.sort();
    files.iter().find_map(|file| {
        let text = std::fs::read_to_string(file).ok()?;
        let mut in_source = false;
        text.lines().find_map(|line| {
            let line = line.trim();
            if line.starts_with('[') {
                in_source = line == "[Source]";
                return None;
            }
            let path = line.strip_prefix("Path=").filter(|_| in_source)?.trim();
            (path.contains("://")).then(|| path.to_owned())
        })
    })
}

pub fn definitions() -> PathBuf {
    std::env::var_os(DEFINITIONS_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/lib/sysupdate.d"))
}

/// What is published about a version.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// One line per change.
    pub notes: Vec<String>,
    /// The download, in bytes.
    pub size: u64,
    /// Where the full release notes are.
    pub url: Option<String>,
}

/// Fetches what is published about `version` at the update folder `url`.
pub fn notes(url: &str, version: &str) -> Result<Notes, String> {
    if !version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '~' | '-' | '+' | '_'))
    {
        return Err("the version has characters a file name cannot have".to_owned());
    }
    let address = format!("{}/amityos_{version}.notes.json", url.trim_end_matches('/'));
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "15",
            "--max-filesize",
            "1048576",
        ])
        .arg(&address)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("curl could not be started: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(said.trim().trim_start_matches("curl: ").to_owned());
    }
    let mut notes: Notes = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("the release notes cannot be read: {error}"))?;
    notes.notes.truncate(12);
    for note in &mut notes.notes {
        *note = note.chars().take(200).collect();
    }
    Ok(notes)
}

/// "420 MB"
pub fn size_words(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1_000_000.0;
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1000.0)
    } else {
        format!("{} MB", megabytes.round().max(1.0))
    }
}

/// "10 min ago", "just now", "3 h ago", "2 days ago"
pub fn ago(seconds: u64) -> String {
    match seconds {
        0..=59 => "just now".to_owned(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} h ago", seconds / 3600),
        _ => {
            let days = seconds / 86400;
            if days == 1 {
                "yesterday".to_owned()
            } else {
                format!("{days} days ago")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read() {
        assert_eq!(
            running_version("NAME=AmityOS\nVERSION_ID=26.04\nIMAGE_VERSION=0.1.0\n").as_deref(),
            Some("0.1.0")
        );
        assert_eq!(
            running_version("VERSION_ID=\"26.04\"\n").as_deref(),
            Some("26.04")
        );
        assert_eq!(
            checked_version("TARGET  UPDATE\nhost    0.1.0 → 0.2.0\n").as_deref(),
            Some("0.2.0")
        );
        assert_eq!(
            checked_version("host 0.1.0 -> 0.2.1~rc1\n").as_deref(),
            Some("0.2.1~rc1")
        );
        assert_eq!(checked_version("No updates available.\n"), None);
    }

    #[test]
    fn the_update_folder_is_named_by_the_definitions() {
        let folder = std::env::temp_dir().join(format!("amity-sysupdate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("12-usr.transfer"),
            "[Transfer]\nVerify=yes\n\n[Source]\nType=url-file\nPath=https://updates.example/amityos/\n\n[Target]\nPath=auto\n",
        )
        .unwrap();
        assert_eq!(
            update_url(&folder).as_deref(),
            Some("https://updates.example/amityos/")
        );
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(size_words(420_000_000), "420 MB");
        assert_eq!(ago(600), "10 min ago");
    }
}
