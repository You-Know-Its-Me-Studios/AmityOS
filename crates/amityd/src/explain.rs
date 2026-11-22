//! "Explain this" (decision 0006): what Amity is told about something that failed, read
//! from the system itself: a systemd unit's state and its journal, a project task's job
//! and output, a process's state and its journal, or text the caller gives.

use std::{path::PathBuf, process::Command};

use serde::{Deserialize, Serialize};

/// What to explain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// A systemd unit of the user's (or else the system's).
    Unit(String),
    /// A project task's job, by its number (`amity-task`).
    Task(u64),
    /// A process, by its id.
    Process(u32),
    /// Text the caller has: a failed command's output, an error.
    Text(String),
}

/// At most this many characters of what was gathered go to Amity.
const MOST: usize = 12_000;

fn run(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C")
        .env("SYSTEMD_COLORS", "0")
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
        })
        .unwrap_or_else(|error| format!("({program} could not be run: {error})\n"))
}

/// Whether a unit name is one: letters, digits and `@._:-`.
fn unit_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._:-\\".contains(c))
}

/// What is known of `target`.
pub fn gather(target: &Target) -> String {
    let text = match target {
        Target::Text(text) => text.clone(),
        Target::Unit(unit) if !unit_name(unit) => format!("\"{unit}\" is not a unit's name."),
        Target::Unit(unit) => {
            let mut user = run(
                "systemctl",
                &["--user", "status", "--no-pager", "--lines=0", unit],
            );
            let mut journal = run(
                "journalctl",
                &["--user", "--no-pager", "-o", "short", "-n", "60", "-u", unit],
            );
            if user.contains("could not be found") || user.contains("not be found") {
                user = run("systemctl", &["status", "--no-pager", "--lines=0", unit]);
                journal = run(
                    "journalctl",
                    &["--no-pager", "-o", "short", "-n", "60", "-u", unit],
                );
            }
            format!("The unit's state:\n{user}\nIts last journal lines:\n{journal}")
        }
        Target::Task(id) => {
            let folder = std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .map(|folder| folder.join("amity-tasks"));
            match folder.as_ref().and_then(|folder| {
                std::fs::read_to_string(folder.join(format!("{id}.json")))
                    .ok()
                    .map(|job| (folder.clone(), job))
            }) {
                Some((folder, job)) => {
                    let output = String::from_utf8_lossy(
                        &std::fs::read(folder.join(format!("{id}.out"))).unwrap_or_default(),
                    )
                    .into_owned();
                    format!("The project task's job:\n{job}\nIts output:\n{output}")
                }
                None => format!("There is no job {id} in this session."),
            }
        }
        Target::Process(pid) => {
            let read =
                |file: &str| std::fs::read_to_string(format!("/proc/{pid}/{file}")).unwrap_or_default();
            let command = read("cmdline").replace('\0', " ");
            if command.is_empty() && read("status").is_empty() {
                let journal = run(
                    "journalctl",
                    &[
                        "--user",
                        "--no-pager",
                        "-o",
                        "short",
                        "-n",
                        "60",
                        &format!("_PID={pid}"),
                    ],
                );
                format!("Process {pid} has ended. Its last journal lines:\n{journal}")
            } else {
                let status: String = read("status")
                    .lines()
                    .filter(|line| {
                        ["Name:", "State:", "PPid:", "VmRSS:", "Threads:"]
                            .iter()
                            .any(|key| line.starts_with(key))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let journal = run(
                    "journalctl",
                    &[
                        "--user",
                        "--no-pager",
                        "-o",
                        "short",
                        "-n",
                        "40",
                        &format!("_PID={pid}"),
                    ],
                );
                format!("Process {pid}: {command}\n{status}\nIts last journal lines:\n{journal}")
            }
        }
    };
    let mut text: String = text.chars().take(MOST).collect();
    if text.chars().count() >= MOST {
        text.push_str("\n(cut)");
    }
    text
}

/// The request that asks Amity to explain `target`.
pub fn request_text(target: &Target) -> String {
    format!("Explain why this failed and how to fix it.\n\n{}", gather(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_gathered() {
        assert!(request_text(&Target::Text("error: x".into())).ends_with("error: x"));
        assert!(gather(&Target::Unit("a b; rm".into())).contains("is not a unit's name"));
        let me = std::process::id();
        let mine = gather(&Target::Process(me));
        assert!(mine.starts_with(&format!("Process {me}:")) && mine.contains("State:"));
        assert!(gather(&Target::Text("x".repeat(20_000))).ends_with("(cut)"));
    }
}
