//! Amity in Amity Code (design screenshot 03): the workspace's conversation, and what
//! AmityOS does with what Amity proposes: files it read, files it changes (kept, looked
//! at as a diff, or undone), and commands, run in the workspace's terminal as Settings >
//! Amity allows: without asking, after asking, or never.

use std::path::{Path, PathBuf};

use amity_config::Allowance;
use amityd::Proposal;
use serde::{Deserialize, Serialize};

use crate::workspace;

/// What became of one thing Amity proposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Read(Vec<String>),
    /// A file was changed: its name, lines added and removed.
    Edited(String, usize, usize),
    /// A file was made, with so many lines.
    Created(String, usize),
    /// A command ran in the terminal; its status when it ended.
    Ran(String, Option<i32>),
    /// Something was not done, and why.
    NotDone(String),
}

/// A change Amity made to a file, kept until the user keeps or undoes it: what the file
/// held before (nothing: it was new) and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub name: String,
    pub before: Option<String>,
    pub after: String,
}

/// What waits for the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    Command(String),
    Edit(PathBuf, String),
}

/// What the user decided about the changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    #[default]
    Open,
    Kept,
    Undone,
}

/// One request and its answer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Turn {
    pub request: String,
    /// The answer's words, or why there is none; `None` while it is awaited.
    pub answer: Option<Result<String, String>>,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub changes: Vec<Change>,
    /// What is still to be done, in order: the first may wait for the user.
    #[serde(skip)]
    pub queue: Vec<Proposal>,
    #[serde(skip)]
    pub asking: Option<Ask>,
    pub outcome: Outcome,
}

impl Turn {
    pub fn new(request: String) -> Turn {
        Turn {
            request,
            ..Turn::default()
        }
    }
}

/// The program a command runs: its first word, past variables set before it.
pub fn program(command: &str) -> String {
    command
        .split_whitespace()
        .find(|word| !word.contains('='))
        .map(|word| word.rsplit('/').next().unwrap_or(word).to_owned())
        .unwrap_or_default()
}

/// What to do next with a turn's queue. `run` runs a command in the terminal.
pub enum Next {
    /// Nothing waits.
    Done,
    /// The user is asked.
    Asking,
    /// A command was started; the turn waits for it to end.
    Running,
}

/// Carries out a turn's proposals as far as it can without the user.
pub fn advance(
    turn: &mut Turn,
    root: &Path,
    settings: &amity_config::Amity,
    mut run: impl FnMut(&str),
) -> Next {
    if turn.asking.is_some() {
        return Next::Asking;
    }
    if turn.steps.iter().any(|step| matches!(step, Step::Ran(_, None))) {
        return Next::Running;
    }
    while !turn.queue.is_empty() {
        let proposal = turn.queue.remove(0);
        match proposal {
            Proposal::Read { paths } => {
                let names: Vec<String> = paths
                    .iter()
                    .filter(|path| workspace::inside(root, path).is_some())
                    .map(|path| path.display().to_string())
                    .collect();
                if !names.is_empty() {
                    turn.steps.push(Step::Read(names));
                }
            }
            Proposal::Edit { path, text } => match settings.files {
                Allowance::Allowed => apply(turn, root, &path, text),
                Allowance::Ask => {
                    turn.asking = Some(Ask::Edit(path, text));
                    return Next::Asking;
                }
                Allowance::Never => turn.steps.push(Step::NotDone(format!(
                    "Changing {} is not allowed (Settings > Amity)",
                    path.display()
                ))),
            },
            Proposal::Command { command } => {
                let allowed = settings.commands == Allowance::Allowed
                    || (settings.commands == Allowance::Ask
                        && settings.allowed_programs.contains(&program(&command)));
                if settings.commands == Allowance::Never {
                    turn.steps.push(Step::NotDone(format!(
                        "Running {command} is not allowed (Settings > Amity)"
                    )));
                } else if allowed {
                    run(&command);
                    turn.steps.push(Step::Ran(command, None));
                    return Next::Running;
                } else {
                    turn.asking = Some(Ask::Command(command));
                    return Next::Asking;
                }
            }
        }
    }
    Next::Done
}

/// Makes the change to a file the user allowed (or Amity may make): kept for undoing.
pub fn apply(turn: &mut Turn, root: &Path, path: &Path, text: String) {
    let Some(full) = workspace::inside(root, path) else {
        turn.steps.push(Step::NotDone(format!(
            "{} is not in the workspace",
            path.display()
        )));
        return;
    };
    let before = std::fs::read_to_string(&full).ok();
    if let Some(folder) = full.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let name = path.display().to_string();
    match write_whole(&full, &text) {
        Ok(()) => {
            turn.steps.push(match &before {
                Some(old) => {
                    let (_, added, removed) = workspace::diff(&name, old, &text);
                    Step::Edited(name.clone(), added, removed)
                }
                None => Step::Created(name.clone(), text.lines().count()),
            });
            turn.changes.push(Change {
                path: full,
                name,
                before,
                after: text,
            });
        }
        Err(problem) => turn
            .steps
            .push(Step::NotDone(format!("{name} could not be written: {problem}"))),
    }
}

/// Writes a file in one step (a new file beside it, then renamed over it).
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let temporary = path.with_file_name(format!(
        ".{}.amity-new",
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

/// Puts the files back as they were before Amity changed them (a file it made is
/// removed), when they still hold what Amity wrote; says what could not be put back.
pub fn undo(turn: &mut Turn) -> Vec<String> {
    let mut problems = Vec::new();
    for change in turn.changes.drain(..).rev() {
        let now = std::fs::read_to_string(&change.path).ok();
        if now.as_deref() != Some(change.after.as_str()) {
            problems.push(format!("{} changed since; it was left as it is", change.name));
            continue;
        }
        let result = match &change.before {
            Some(before) => write_whole(&change.path, before),
            None => std::fs::remove_file(&change.path),
        };
        if let Err(problem) = result {
            problems.push(format!("{}: {problem}", change.name));
        }
    }
    turn.outcome = Outcome::Undone;
    problems
}

/// The diff of every change of a turn.
pub fn review(turn: &Turn) -> String {
    turn.changes
        .iter()
        .map(|change| {
            workspace::diff(
                &change.name,
                change.before.as_deref().unwrap_or(""),
                &change.after,
            )
            .0
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Where the conversations of a workspace are kept: `$AMITY_STATE_DIR/code`, else
/// `$XDG_STATE_HOME/amity/code`, else `~/.local/state/amity/code`.
fn file_of(root: &Path) -> Option<PathBuf> {
    let base = std::env::var_os("AMITY_STATE_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_STATE_HOME").map(|folder| PathBuf::from(folder).join("amity")))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state/amity")))?;
    // One file a workspace, named by its folder (FNV-1a of the path).
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in root.as_os_str().as_encoded_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    Some(base.join("code").join(format!("{hash:016x}.json")))
}

/// The earlier turns of a workspace (at most 200).
pub fn load(root: &Path) -> Vec<Turn> {
    file_of(root)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(root: &Path, turns: &[Turn]) {
    let Some(path) = file_of(root) else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let answered: Vec<&Turn> = turns.iter().filter(|turn| turn.answer.is_some()).collect();
    let kept = &answered[answered.len().saturating_sub(200)..];
    if let Ok(text) = serde_json::to_string(&kept) {
        let _ = write_whole(&path, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("amity-code-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn proposals_are_done_as_the_settings_allow_and_undone() {
        let root = scratch("agent");
        std::fs::write(root.join("a.ts"), "one\ntwo\n").unwrap();
        let mut turn = Turn::new("make it".into());
        turn.queue = vec![
            Proposal::Read {
                paths: vec!["a.ts".into(), "../secret".into()],
            },
            Proposal::Edit {
                path: "a.ts".into(),
                text: "one\n2\nthree\n".into(),
            },
            Proposal::Edit {
                path: "b/new.ts".into(),
                text: "x\n".into(),
            },
            Proposal::Command {
                command: "git commit -m x".into(),
            },
        ];
        let settings = amity_config::Amity::default();
        let mut ran = Vec::new();
        assert!(matches!(
            advance(&mut turn, &root, &settings, |command| ran
                .push(command.to_owned())),
            Next::Asking
        ));
        assert_eq!(
            turn.steps,
            vec![
                Step::Read(vec!["a.ts".into()]),
                Step::Edited("a.ts".into(), 2, 1),
                Step::Created("b/new.ts".into(), 1)
            ]
        );
        assert_eq!(turn.asking, Some(Ask::Command("git commit -m x".into())));
        assert!(ran.is_empty());
        // Always for git: it runs without asking.
        let mut turn2 = Turn::new("again".into());
        turn2.queue = vec![Proposal::Command {
            command: "git status".into(),
        }];
        let always = amity_config::Amity {
            allowed_programs: vec!["git".into()],
            ..settings.clone()
        };
        assert!(matches!(
            advance(&mut turn2, &root, &always, |command| ran.push(command.to_owned())),
            Next::Running
        ));
        assert_eq!(ran, ["git status"]);
        assert!(undo(&mut turn).is_empty());
        assert_eq!(std::fs::read_to_string(root.join("a.ts")).unwrap(), "one\ntwo\n");
        assert!(!root.join("b/new.ts").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn programs_and_paths() {
        assert_eq!(program("CI=1 /usr/bin/npm test -- projects"), "npm");
        assert_eq!(program("git commit -m \"feat\""), "git");
        let root = scratch("never");
        let mut turn = Turn::new("x".into());
        turn.queue = vec![
            Proposal::Edit {
                path: "a".into(),
                text: "b".into(),
            },
            Proposal::Command {
                command: "rm -rf /".into(),
            },
        ];
        let never = amity_config::Amity {
            files: Allowance::Never,
            commands: Allowance::Never,
            ..amity_config::Amity::default()
        };
        assert!(matches!(
            advance(&mut turn, &root, &never, |_| panic!("ran")),
            Next::Done
        ));
        assert_eq!(turn.steps.len(), 2);
        assert!(!root.join("a").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
