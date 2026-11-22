//! Updates the shell installs (Settings > Updates, design screenshot 37): one scheduled
//! for tonight, and, with "Install updates automatically", a new version at night. The
//! shell looks once a minute whether one is due; installing is systemd's update service
//! (`updatectl update`), off the interface's thread. Nothing is closed or restarted: the
//! new version starts with the next restart.

use std::{
    process::{Command, Stdio},
    time::Duration,
};

/// Whether an install is due at `now` (seconds since 1970) with the local hour `hour`:
/// a scheduled time that has come, or, installing automatically, a known new version
/// between 03:00 and 05:00. Never while a version waits for its restart.
pub fn due(settings: &amity_config::Updates, now: u64, hour: u32) -> bool {
    if settings.available.is_none() || settings.pending_restart.is_some() {
        return false;
    }
    match settings.scheduled {
        Some(at) => now >= at,
        None => settings.auto_install && (3..5).contains(&hour),
    }
}

/// Whether updates are to be looked for: installing automatically, six hours after the
/// last look.
pub fn check_due(settings: &amity_config::Updates, now: u64) -> bool {
    settings.auto_install
        && settings
            .checked
            .is_none_or(|checked| now.saturating_sub(checked) >= 6 * 3600)
}

fn updatectl(argument: &str, limit: Duration) -> Result<String, String> {
    let mut child = Command::new("updatectl")
        .arg(argument)
        .env("LC_ALL", "C.UTF-8")
        .env("SYSTEMD_COLORS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("updatectl could not be started: {error}"))?;
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the update service did not answer".to_owned());
            }
        }
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .next()
            .unwrap_or("updatectl failed")
            .to_owned())
    }
}

/// Looks for a newer version: the one after `updatectl check`'s arrow.
pub fn check() -> Result<Option<String>, String> {
    let output = updatectl("check", Duration::from_secs(120))?;
    Ok(output.lines().find_map(|line| {
        let (_, after) = line.split_once('→').or_else(|| line.split_once("->"))?;
        after
            .split_whitespace()
            .find(|word| word.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .map(str::to_owned)
    }))
}

/// Installs the newest version.
pub fn install() -> Result<(), String> {
    updatectl("update", Duration::from_secs(3600)).map(|_| ())
}

/// The local hour of `time`.
pub fn local_hour(time: u64) -> u32 {
    // SAFETY: localtime_r only writes into the struct it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = time as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return (time % 86400 / 3600) as u32;
        }
        tm.tm_hour.max(0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_is_due_when_scheduled_or_at_night() {
        let mut settings = amity_config::Updates {
            available: Some("0.2.0".into()),
            auto_install: false,
            ..amity_config::Updates::default()
        };
        assert!(!due(&settings, 1000, 3));
        settings.scheduled = Some(2000);
        assert!(!due(&settings, 1000, 3));
        assert!(due(&settings, 2000, 14));
        settings.scheduled = None;
        settings.auto_install = true;
        assert!(due(&settings, 1000, 3) && !due(&settings, 1000, 12));
        settings.pending_restart = Some("0.2.0".into());
        assert!(!due(&settings, 1000, 3));
        assert!(check_due(&amity_config::Updates::default(), 1));
    }
}
