//! When an application quits unexpectedly (design screenshot 23): how its service ended,
//! as systemd says it to the shell (`org.amityos.Shell.AppEnded`, sent by the service's
//! `ExecStopPost`), whether that is a crash, and the crash report systemd-coredump kept
//! (`coredumpctl info`).

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

/// How an application's service ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    /// The service: `app-AmityOS-<id>-<n>.service`.
    pub unit: String,
    /// systemd's `$SERVICE_RESULT`: "success", "exit-code", "signal", "core-dump",
    /// "oom-kill", "timeout", ...
    pub result: String,
    /// `$EXIT_CODE`: "exited", "killed", "dumped".
    pub code: String,
    /// `$EXIT_STATUS`: an exit status, or a signal's name ("SEGV").
    pub status: String,
}

impl Ended {
    /// Whether it quit unexpectedly: by a signal it did not ask for (not one that asks a
    /// program to end), with a core dump, or because memory ran out.
    pub fn is_crash(&self) -> bool {
        const ASKED: [&str; 5] = ["TERM", "INT", "HUP", "KILL", "PIPE"];
        match self.result.as_str() {
            "core-dump" | "oom-kill" => true,
            "signal" => !ASKED.contains(&self.status.trim_start_matches("SIG")),
            _ => false,
        }
    }

    /// What it says to people: "out of memory", "segmentation fault (SEGV)".
    pub fn cause(&self) -> String {
        if self.result == "oom-kill" {
            return "out of memory".to_owned();
        }
        let signal = self.status.trim_start_matches("SIG");
        let words = match signal {
            "SEGV" => "segmentation fault",
            "ABRT" => "aborted",
            "BUS" => "bus error",
            "FPE" => "arithmetic error",
            "ILL" => "illegal instruction",
            "TRAP" => "trap",
            "SYS" => "bad system call",
            _ => "ended by a signal",
        };
        format!("{words} ({signal})")
    }

    /// The application's desktop file id, from the service's name.
    pub fn application(&self) -> Option<String> {
        let rest = self.unit.strip_prefix("app-AmityOS-")?.strip_suffix(".service")?;
        let (id, _) = rest.rsplit_once('-')?;
        (!id.is_empty()).then(|| id.to_owned())
    }
}

/// A frame of the crashed thread's stack: the function, and the module or source place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub function: String,
    pub location: String,
}

/// What systemd-coredump kept of a crash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub process: String,
    pub pid: Option<u32>,
    /// "SEGV", "ABRT"
    pub signal: Option<String>,
    /// The command line it was started with (what it had open).
    pub command: String,
    pub frames: Vec<Frame>,
}

/// The report in `coredumpctl info` text: its PID, Signal and the first thread's stack.
pub fn parse(text: &str) -> Option<Report> {
    let mut report = Report::default();
    let mut in_stack = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("PID:") {
            // "PID: 4182 (pixel-forge)"
            let value = value.trim();
            let (pid, name) = value.split_once(' ').unwrap_or((value, ""));
            report.pid = pid.parse().ok();
            report.process = name.trim_matches(|c| c == '(' || c == ')').to_owned();
        } else if let Some(value) = trimmed.strip_prefix("Command Line:") {
            report.command = value.trim().chars().take(1000).collect();
        } else if let Some(value) = trimmed.strip_prefix("Signal:") {
            // "Signal: 11 (SEGV)"
            report.signal = value
                .split_once('(')
                .map(|(_, name)| name.trim_end_matches(')').trim().to_owned());
        } else if trimmed.starts_with("Stack trace of thread") {
            // Only the first thread: the one that crashed.
            if !report.frames.is_empty() {
                break;
            }
            in_stack = true;
        } else if in_stack {
            // "#0  0x00005581 texture::decode_png (pixel-forge + 0x1a2b3)"
            let Some(rest) = trimmed.strip_prefix('#') else {
                if trimmed.is_empty() && !report.frames.is_empty() {
                    in_stack = false;
                }
                continue;
            };
            // The frame's number and address, then the function and where it is.
            let words: Vec<&str> = rest.split_whitespace().skip(2).collect();
            let rest = words.join(" ");
            let rest = rest.as_str();
            let (function, location) = match rest.rsplit_once(" (") {
                Some((function, location)) => (function.trim(), location.trim_end_matches(')')),
                None => (rest, ""),
            };
            let function = if function.is_empty() || function == "n/a" {
                "?"
            } else {
                function
            };
            report.frames.push(Frame {
                function: function.to_owned(),
                location: location.to_owned(),
            });
        }
    }
    (report.pid.is_some() || !report.frames.is_empty()).then_some(report)
}

/// The crash report of `unit`'s last crash, from systemd-coredump; `None` when it kept
/// none (yet: it may still be writing it).
pub fn read(unit: &str) -> Option<Report> {
    let output = Command::new("coredumpctl")
        .args([
            "info",
            "--no-pager",
            "--no-legend",
            "-1",
            &format!("COREDUMP_USER_UNIT={unit}"),
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

/// "00:41:07"
pub fn uptime_words(uptime: Duration) -> String {
    let seconds = uptime.as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The report's lines for "Technical details": a label, a value, and a place.
pub fn detail_lines(
    report: Option<&Report>,
    ended: &Ended,
    uptime: Option<Duration>,
) -> Vec<(String, String, String)> {
    let mut lines = Vec::new();
    if let Some(report) = report {
        let process = match report.pid {
            Some(pid) => format!("{} (pid {pid})", report.process),
            None => report.process.clone(),
        };
        lines.push(("process".to_owned(), process, String::new()));
    }
    lines.push(("signal".to_owned(), ended.cause(), String::new()));
    if let Some(report) = report {
        for frame in report.frames.iter().take(3) {
            lines.push(("at".to_owned(), frame.function.clone(), frame.location.clone()));
        }
    }
    if let Some(uptime) = uptime {
        lines.push(("uptime".to_owned(), uptime_words(uptime), String::new()));
    }
    lines
}

/// Keeps a report in the user's folder of crash reports, `~/.local/state/amityos/
/// crash-reports` (honouring `XDG_STATE_HOME`): where it waits to be sent once AmityOS
/// can send reports.
pub fn keep(home: &Path, application: &str, text: &str) -> std::io::Result<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"));
    let folder = state.join("amityos/crash-reports");
    std::fs::create_dir_all(&folder)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0);
    let name: String = application
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = folder.join(format!("{stamp}-{name}.txt"));
    std::fs::write(&path, text)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "           PID: 4182 (editor)
           UID: 1000 (amity)
        Signal: 11 (SEGV)
     Timestamp: Fri 2026-11-20 23:46:01 UTC
  Command Line: editor notes.txt
    Executable: /usr/bin/editor
       Message: Process 4182 (editor) of user 1000 dumped core.

                Stack trace of thread 4182:
                #0  0x00005581c2a1 buffer::insert (editor + 0x1a2b3)
                #1  0x00005581c2b2 n/a (libc.so.6 + 0x29d90)
                #2  0x00005581c2c3 main (editor + 0x1000)

                Stack trace of thread 4183:
                #0  0x00007f0000001 poll (libc.so.6 + 0x11a2b)
";

    #[test]
    fn a_crash_report_is_read() {
        let report = parse(INFO).unwrap();
        assert_eq!((report.process.as_str(), report.pid), ("editor", Some(4182)));
        assert_eq!(report.signal.as_deref(), Some("SEGV"));
        assert_eq!(report.frames.len(), 3);
        assert_eq!(report.frames[0].function, "buffer::insert");
        assert_eq!(report.frames[0].location, "editor + 0x1a2b3");
        assert_eq!(report.frames[1].function, "?");
        assert!(parse("No coredumps found.").is_none());
    }

    #[test]
    fn only_what_was_not_asked_for_is_a_crash() {
        let ended = |result: &str, status: &str| Ended {
            unit: "app-AmityOS-org.test.Editor-2a.service".into(),
            result: result.into(),
            code: String::new(),
            status: status.into(),
        };
        assert!(ended("core-dump", "SEGV").is_crash());
        assert!(ended("signal", "ABRT").is_crash());
        assert!(ended("oom-kill", "KILL").is_crash());
        assert!(!ended("signal", "TERM").is_crash());
        assert!(!ended("success", "0").is_crash());
        assert!(!ended("exit-code", "1").is_crash());
        assert_eq!(ended("core-dump", "SEGV").cause(), "segmentation fault (SEGV)");
        assert_eq!(ended("oom-kill", "KILL").cause(), "out of memory");
        assert_eq!(
            ended("core-dump", "SEGV").application().as_deref(),
            Some("org.test.Editor")
        );
        assert_eq!(uptime_words(Duration::from_secs(2467)), "00:41:07");
    }
}
