//! Project tasks (docs/specs/tasks.md): named definitions of a program to run in a Space's
//! project, kept in the Space's records, and jobs that run them as transient systemd user
//! services (`amity-task-s<space>-<job>.service`) in the Space's slice, with the Space's
//! folders, environment and confinement, a time limit, and their output kept (at most
//! 32 KiB) while the session lasts.
//!
//! What the Linux port changes from the original, and why, is in the spec's §13 and in
//! `docs/specs/tasks.md`'s Linux notes: programs are those on the search path (installed
//! packages), arguments are a list (no shell), and the time limit is in seconds.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use amity_spaces::{
    catalog::{Catalog, SpaceId},
    environment, launch,
    places::{Places, SpacePlaces},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// At most this many definitions in a Space.
pub const MOST_DEFINITIONS: usize = 32;
/// At most this many jobs at once, and in one Space.
pub const MOST_JOBS: usize = 4;
pub const MOST_JOBS_IN_SPACE: usize = 2;
/// How much of a job's output is kept.
pub const OUTPUT_BYTES: usize = 32 * 1024;
/// The longest time limit, in seconds (an hour).
pub const MOST_SECONDS: u64 = 3600;

/// A task: what to run, where, with what, and for how long at most.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    /// The program: a name on the search path (an installed package's), or a whole path.
    pub program: String,
    pub arguments: Vec<String>,
    /// The folder it runs in: a whole path.
    pub folder: String,
    /// Its own variables, after the Space's.
    #[serde(default)]
    pub variables: Vec<(String, String)>,
    pub seconds: u64,
}

/// Why something was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Invalid(String),
    NotFound(String),
    TooMany(String),
    Failed(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Invalid(why) | Problem::NotFound(why) | Problem::TooMany(why) | Problem::Failed(why) => {
                formatter.write_str(why)
            }
        }
    }
}

fn clean(text: &str, most: usize) -> bool {
    text.len() <= most && !text.chars().any(char::is_control)
}

impl Definition {
    /// Checks the definition as the spec's §3.1 says (seconds in place of ticks).
    pub fn check(&self) -> Result<(), Problem> {
        let name_ok = (1..=32).contains(&self.name.len())
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !name_ok {
            return Err(Problem::Invalid(format!(
                "\"{}\" is not a task name: 1 to 32 letters, digits, \"_\" and \"-\".",
                self.name
            )));
        }
        if self.program.is_empty()
            || !clean(&self.program, 1023)
            || self.program.contains(char::is_whitespace)
        {
            return Err(Problem::Invalid(
                "A task needs one program, without spaces.".to_owned(),
            ));
        }
        if !self.folder.starts_with('/') || !clean(&self.folder, 1023) {
            return Err(Problem::Invalid(
                "A task's folder is a whole path (starting with \"/\").".to_owned(),
            ));
        }
        if self.arguments.iter().map(String::len).sum::<usize>() > 1023
            || !self.arguments.iter().all(|argument| clean(argument, 1023))
        {
            return Err(Problem::Invalid(
                "A task's arguments are at most 1023 characters, without control characters.".to_owned(),
            ));
        }
        if !(1..=MOST_SECONDS).contains(&self.seconds) {
            return Err(Problem::Invalid(format!(
                "A task's time limit is 1 to {MOST_SECONDS} seconds."
            )));
        }
        for (key, value) in &self.variables {
            let key_ok = !key.is_empty()
                && key.len() <= environment::KEY_BYTES
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !key.starts_with(|c: char| c.is_ascii_digit());
            if !key_ok || environment::RESERVED.contains(&key.as_str()) || !clean(value, 1023) {
                return Err(Problem::Invalid(format!("{key} cannot be a task's variable.")));
            }
        }
        Ok(())
    }
}

/// A definition as kept: with a SHA-256 of its contents, so that a damaged file is seen.
#[derive(Serialize, Deserialize)]
struct Kept {
    definition: Definition,
    sha256: String,
}

fn digest(definition: &Definition) -> String {
    let bytes = serde_json::to_vec(definition).unwrap_or_default();
    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A Space's definitions: the good ones, and the files that are not (kept as they are).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definitions {
    pub good: Vec<Definition>,
    pub damaged: Vec<String>,
}

/// Reads the definitions in `folder` (at most 32 files).
pub fn definitions(folder: &Path) -> Definitions {
    let mut found = Definitions::default();
    let Ok(read) = std::fs::read_dir(folder) else {
        return found;
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    for path in files.into_iter().take(MOST_DEFINITIONS) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kept = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok());
        match kept {
            Some(kept)
                if kept.sha256 == digest(&kept.definition)
                    && kept.definition.check().is_ok()
                    && name == format!("{}.task", kept.definition.name) =>
            {
                found.good.push(kept.definition)
            }
            _ => found.damaged.push(name),
        }
    }
    found
}

/// Keeps a definition (replacing one of the same name): refused when it is not valid, or
/// when the folder has 32 files already and it is new.
pub fn define(folder: &Path, definition: &Definition) -> Result<(), Problem> {
    definition.check()?;
    std::fs::create_dir_all(folder).map_err(|error| Problem::Failed(error.to_string()))?;
    let path = folder.join(format!("{}.task", definition.name));
    let count = std::fs::read_dir(folder).map(|read| read.count()).unwrap_or(0);
    if !path.exists() && count >= MOST_DEFINITIONS {
        return Err(Problem::TooMany(format!(
            "A Space has at most {MOST_DEFINITIONS} tasks."
        )));
    }
    let kept = Kept {
        definition: definition.clone(),
        sha256: digest(definition),
    };
    let bytes = serde_json::to_vec_pretty(&kept).map_err(|error| Problem::Failed(error.to_string()))?;
    amity_spaces::write_atomically(&path, &bytes)
        .map_err(|error| Problem::Failed(format!("The task could not be kept: {error}")))
}

pub fn remove(folder: &Path, name: &str) -> Result<(), Problem> {
    let probe = Definition {
        name: name.to_owned(),
        program: "x".into(),
        arguments: Vec::new(),
        folder: "/".into(),
        variables: Vec::new(),
        seconds: 1,
    };
    probe.check()?;
    let path = folder.join(format!("{name}.task"));
    std::fs::remove_file(&path).map_err(|_| Problem::NotFound(format!("There is no task called {name}.")))
}

/// How a job ended, or that it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Running,
    Exited(i32),
    Cancelled,
    TimedOut,
    /// It could not be started.
    Failed,
}

/// A job, as kept while the session lasts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    pub space: SpaceId,
    pub task: String,
    pub unit: String,
    pub state: State,
    pub started: u64,
    pub ended: Option<u64>,
    pub truncated: bool,
}

/// `amity-task-s<space>-<job>.service`
pub fn unit_name(space: SpaceId, id: u64) -> String {
    format!("amity-task-s{space}-{id}.service")
}

/// The Space a task unit's name says.
pub fn space_of_unit(unit: &str) -> Option<SpaceId> {
    unit.strip_prefix("amity-task-s")?.split('-').next()?.parse().ok()
}

/// Where jobs are kept while the session lasts: `$XDG_RUNTIME_DIR/amity-tasks`.
pub fn jobs_folder() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("amity-tasks"))
}

/// The jobs kept, newest last (at most 16).
pub fn jobs(folder: &Path) -> Vec<Job> {
    let mut jobs: Vec<Job> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|entry| {
            std::fs::read(entry.path())
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        })
        .collect();
    jobs.sort_by_key(|job: &Job| job.id);
    let start = jobs.len().saturating_sub(16);
    jobs.split_off(start)
}

fn keep(folder: &Path, job: &Job) {
    if let Ok(bytes) = serde_json::to_vec(job) {
        let _ = amity_spaces::write_atomically(&folder.join(format!("{}.json", job.id)), &bytes);
    }
}

/// A job's output so far.
pub fn output(folder: &Path, id: u64) -> String {
    String::from_utf8_lossy(&std::fs::read(folder.join(format!("{id}.out"))).unwrap_or_default()).into_owned()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The task units that run now (systemd's list of the user's units).
pub fn running_units() -> Vec<String> {
    let output = Command::new("systemctl")
        .args([
            "--user",
            "list-units",
            "--plain",
            "--no-legend",
            "--state=active,activating",
            "amity-task-*",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    output
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether one more job may start in `space`, given the units that run.
pub fn room(units: &[String], space: SpaceId) -> Result<(), Problem> {
    let tasks: Vec<&String> = units
        .iter()
        .filter(|unit| unit.starts_with("amity-task-"))
        .collect();
    if tasks.len() >= MOST_JOBS {
        return Err(Problem::TooMany(format!(
            "At most {MOST_JOBS} tasks run at once."
        )));
    }
    if tasks
        .iter()
        .filter(|unit| space_of_unit(unit) == Some(space))
        .count()
        >= MOST_JOBS_IN_SPACE
    {
        return Err(Problem::TooMany(format!(
            "At most {MOST_JOBS_IN_SPACE} tasks run at once in a Space."
        )));
    }
    Ok(())
}

/// Finds a program on the search path.
pub fn find_program(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let path = PathBuf::from(program);
        return path.is_file().then_some(path);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .map(|folder| folder.join(program))
        .find(|path| path.is_file())
}

/// The command line that starts a job: systemd-run in the Space's slice, with its folder,
/// time limit, the Space's variables, the definition's, and `AMITY_PROJECT_TASK` naming
/// the task; a job Amity started also has `AMITY_TASK` naming the Space (the System
/// Monitor says such a job was started by Amity in it). Then the confinement wrapper of
/// the Space and the program.
pub fn command_line(
    definition: &Definition,
    unit: &str,
    place: &amity_apps::Place,
    by_amity: Option<&str>,
    document: &[(String, String)],
    program: &Path,
) -> Vec<String> {
    let mut line = vec![
        "systemd-run".to_owned(),
        "--user".to_owned(),
        "--quiet".to_owned(),
        "--collect".to_owned(),
        "--wait".to_owned(),
        "--pipe".to_owned(),
        format!("--unit={unit}"),
        format!("--slice={}", place.slice),
        format!("--working-directory={}", definition.folder),
        format!("--property=RuntimeMaxSec={}", definition.seconds),
        format!("--setenv=AMITY_PROJECT_TASK={}", definition.name),
    ];
    if let Some(space_name) = by_amity {
        line.push(format!("--setenv=AMITY_TASK={space_name}"));
    }
    for (key, value) in place
        .environment
        .iter()
        .chain(document.iter())
        .chain(definition.variables.iter())
    {
        line.push(format!("--setenv={key}={value}"));
    }
    line.push("--".to_owned());
    line.extend(place.wrapper.iter().cloned());
    line.push(program.display().to_string());
    line.extend(definition.arguments.iter().cloned());
    line
}

/// What a job's run needs from the session.
pub struct Session {
    pub places: Places,
    pub catalog: Catalog,
    pub space: SpaceId,
    pub runtime: Option<PathBuf>,
    /// Whether Amity asked for the job (not the user).
    pub by_amity: bool,
}

impl Session {
    pub fn space_places(&self) -> SpacePlaces {
        self.places.space(self.space)
    }
}

/// Runs a definition as a job, writing its output to `sink` as it comes, and returns the
/// job when it has ended. The job is kept in the jobs' folder while it runs and after.
pub fn run(session: &Session, definition: &Definition, mut sink: impl FnMut(&[u8])) -> Result<Job, Problem> {
    definition.check()?;
    let folder = Path::new(&definition.folder);
    if !folder.exists() {
        return Err(Problem::NotFound(format!(
            "{} does not exist.",
            definition.folder
        )));
    }
    if !folder.is_dir() {
        return Err(Problem::Invalid(format!(
            "{} is not a folder.",
            definition.folder
        )));
    }
    let program = find_program(&definition.program)
        .ok_or_else(|| Problem::NotFound(format!("{} is not installed.", definition.program)))?;
    room(&running_units(), session.space)?;
    let jobs_folder =
        jobs_folder().ok_or_else(|| Problem::Failed("The session has no runtime folder.".to_owned()))?;
    std::fs::create_dir_all(&jobs_folder).map_err(|error| Problem::Failed(error.to_string()))?;
    let id = jobs(&jobs_folder)
        .last()
        .map_or(1, |job| job.id + 1)
        .max(next_id(&jobs_folder));
    let space_places = session.space_places();
    let document = environment::load(&space_places.environment()).unwrap_or_default();
    let place = launch::place(
        &session.catalog,
        &session.places,
        session.space,
        &[],
        session.runtime.as_deref(),
        launch::WRAPPER,
    )
    .map_err(|error| Problem::Failed(error.to_string()))?;
    let space_name = session
        .catalog
        .space(session.space)
        .map(|space| space.name.clone())
        .unwrap_or_default();
    let unit = unit_name(session.space, id);
    let line = command_line(
        definition,
        &unit,
        &place,
        session.by_amity.then_some(space_name.as_str()),
        &document,
        &program,
    );
    let mut job = Job {
        id,
        space: session.space,
        task: definition.name.clone(),
        unit: unit.clone(),
        state: State::Running,
        started: now(),
        ended: None,
        truncated: false,
    };
    keep(&jobs_folder, &job);
    let started = Instant::now();
    let child = Command::new(&line[0])
        .args(&line[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            job.state = State::Failed;
            job.ended = Some(now());
            keep(&jobs_folder, &job);
            return Err(Problem::Failed(format!(
                "systemd-run could not be started: {error}"
            )));
        }
    };
    // Standard error joins standard output, as a terminal shows them.
    let (sender, receiver) = std::sync::mpsc::channel::<Vec<u8>>();
    let mut readers = Vec::new();
    for mut stream in [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            let mut buffer = [0u8; 8192];
            while let Ok(read) = stream.read(&mut buffer) {
                if read == 0 || sender.send(buffer[..read].to_vec()).is_err() {
                    break;
                }
            }
        }));
    }
    drop(sender);
    let mut kept: Vec<u8> = Vec::new();
    for chunk in receiver {
        sink(&chunk);
        let room = OUTPUT_BYTES.saturating_sub(kept.len());
        if chunk.len() > room {
            // Cut at a character's edge.
            let mut cut = room;
            while cut > 0 && (chunk[cut] & 0xC0) == 0x80 {
                cut -= 1;
            }
            kept.extend_from_slice(&chunk[..cut]);
            job.truncated = true;
        } else {
            kept.extend_from_slice(&chunk);
        }
        let _ = std::fs::write(jobs_folder.join(format!("{id}.out")), &kept);
    }
    for reader in readers {
        let _ = reader.join();
    }
    let status = child.wait().map_err(|error| Problem::Failed(error.to_string()))?;
    let cancelled = jobs_folder.join(format!("{id}.cancel")).exists();
    job.state = if cancelled {
        State::Cancelled
    } else if started.elapsed() >= Duration::from_secs(definition.seconds) && !status.success() {
        State::TimedOut
    } else {
        State::Exited(status.code().unwrap_or(-1))
    };
    job.ended = Some(now());
    keep(&jobs_folder, &job);
    Ok(job)
}

fn next_id(folder: &Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            entry
                .path()
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse::<u64>().ok())
        })
        .max()
        .map_or(1, |id| id + 1)
}

/// Stops a running job of `space` (a job of another Space is not found).
pub fn cancel(folder: &Path, space: SpaceId, id: u64) -> Result<(), Problem> {
    let job = jobs(folder)
        .into_iter()
        .find(|job| job.id == id && job.space == space)
        .ok_or_else(|| Problem::NotFound(format!("There is no job {id} in this Space.")))?;
    if job.state != State::Running {
        return Err(Problem::Invalid(format!("Job {id} has ended.")));
    }
    let _ = std::fs::write(folder.join(format!("{id}.cancel")), b"");
    let status = Command::new("systemctl")
        .args(["--user", "stop", &job.unit])
        .stdin(Stdio::null())
        .status()
        .map_err(|error| Problem::Failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Problem::Failed(format!("{} could not be stopped.", job.unit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(name: &str) -> Definition {
        Definition {
            name: name.to_owned(),
            program: "cargo".into(),
            arguments: vec!["build".into()],
            folder: "/project".into(),
            variables: Vec::new(),
            seconds: 600,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("amity-tasks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn definitions_are_checked_as_the_spec_says() {
        assert!(definition("build").check().is_ok());
        assert!(definition("a_b-1").check().is_ok());
        for bad in ["a b", "", &"x".repeat(33)] {
            assert!(
                matches!(definition(bad).check(), Err(Problem::Invalid(_))),
                "{bad}"
            );
        }
        assert!(Definition {
            folder: "project".into(),
            ..definition("x")
        }
        .check()
        .is_err());
        assert!(Definition {
            seconds: 0,
            ..definition("x")
        }
        .check()
        .is_err());
        assert!(Definition {
            seconds: MOST_SECONDS + 1,
            ..definition("x")
        }
        .check()
        .is_err());
        assert!(Definition {
            variables: vec![("TMPDIR".into(), "/x".into())],
            ..definition("x")
        }
        .check()
        .is_err());
        assert!(Definition {
            variables: vec![("RUST_LOG".into(), "debug".into())],
            ..definition("x")
        }
        .check()
        .is_ok());
    }

    #[test]
    fn definitions_are_kept_replaced_and_damaged_ones_left_alone() {
        let folder = scratch("keep");
        define(&folder, &definition("build")).unwrap();
        define(
            &folder,
            &Definition {
                arguments: vec!["build".into(), "--release".into()],
                ..definition("build")
            },
        )
        .unwrap();
        define(&folder, &definition("test")).unwrap();
        std::fs::write(folder.join("broken.task"), b"{\"definition\": 1}").unwrap();
        let mut tampered: serde_json::Value =
            serde_json::from_slice(&std::fs::read(folder.join("test.task")).unwrap()).unwrap();
        tampered["definition"]["program"] = "rm".into();
        std::fs::write(folder.join("test.task"), serde_json::to_vec(&tampered).unwrap()).unwrap();
        let found = definitions(&folder);
        assert_eq!(found.good.len(), 1);
        assert_eq!(found.good[0].arguments, ["build", "--release"]);
        assert_eq!(found.damaged, ["broken.task", "test.task"]);
        // Nothing damaged is removed or rewritten.
        assert!(folder.join("broken.task").exists());
        for index in 0..29 {
            define(&folder, &definition(&format!("t{index}"))).unwrap();
        }
        assert!(matches!(
            define(&folder, &definition("extra")),
            Err(Problem::TooMany(_))
        ));
        assert!(define(&folder, &definition("build")).is_ok());
        assert!(matches!(remove(&folder, "nothing"), Err(Problem::NotFound(_))));
        assert!(remove(&folder, "build").is_ok());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn jobs_have_room_and_units_name_their_space() {
        assert_eq!(unit_name(3, 12), "amity-task-s3-12.service");
        assert_eq!(space_of_unit("amity-task-s3-12.service"), Some(3));
        let units = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert!(room(&units(&["amity-task-s2-1.service"]), 2).is_ok());
        assert!(room(&units(&["amity-task-s2-1.service", "amity-task-s2-2.service"]), 2).is_err());
        assert!(room(&units(&["amity-task-s2-1.service", "amity-task-s2-2.service"]), 3).is_ok());
        assert!(room(
            &units(&[
                "amity-task-s1-1.service",
                "amity-task-s2-2.service",
                "amity-task-s3-3.service",
                "amity-task-s4-4.service"
            ]),
            5
        )
        .is_err());
    }

    #[test]
    fn the_command_line_runs_the_program_in_the_space() {
        let place = amity_apps::Place {
            slice: "app-AmitySpace2.slice".into(),
            environment: vec![("HOME".into(), "/s/2/home".into())],
            home: None,
            wrapper: vec!["amity-space-run".into(), "--rule".into()],
        };
        let line = command_line(
            &definition("build"),
            "amity-task-s2-1.service",
            &place,
            None,
            &[("NODE_ENV".into(), "development".into())],
            Path::new("/usr/bin/cargo"),
        );
        assert_eq!(
            &line[..6],
            [
                "systemd-run",
                "--user",
                "--quiet",
                "--collect",
                "--wait",
                "--pipe"
            ]
        );
        assert!(line.contains(&"--slice=app-AmitySpace2.slice".to_owned()));
        assert!(line.contains(&"--setenv=AMITY_PROJECT_TASK=build".to_owned()));
        // A job the user started is not Amity's.
        assert!(!line.iter().any(|word| word.starts_with("--setenv=AMITY_TASK=")));
        let amity = command_line(
            &definition("build"),
            "amity-task-s2-1.service",
            &place,
            Some("Web"),
            &[],
            Path::new("/usr/bin/cargo"),
        );
        assert!(amity.contains(&"--setenv=AMITY_TASK=Web".to_owned()));
        assert!(line.contains(&"--setenv=NODE_ENV=development".to_owned()));
        assert!(line.contains(&"--property=RuntimeMaxSec=600".to_owned()));
        let tail: Vec<&str> = line
            .iter()
            .skip_while(|word| *word != "--")
            .skip(1)
            .map(String::as_str)
            .collect();
        assert_eq!(tail, ["amity-space-run", "--rule", "/usr/bin/cargo", "build"]);
    }
}
