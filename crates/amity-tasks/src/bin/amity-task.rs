//! `amity-task`: project tasks from a terminal (docs/specs/tasks.md §9), in the Space the
//! terminal runs in (its control group says which).
//!
//!   amity-task                       list the Space's tasks and jobs
//!   amity-task define NAME PROGRAM [ARGUMENT…] [--folder DIR] [--seconds N]
//!   amity-task run NAME              run a task and follow it (build, test, run: the same)
//!   amity-task exec PROGRAM [ARGUMENT…]   run once, without keeping it, for 60 seconds
//!   amity-task log ID                a job's output
//!   amity-task cancel ID             stop a running job
//!   amity-task explain ID            ask Amity why a job failed (its output goes with it)
//!   amity-task remove NAME
//!
//! The exit status is the job's when one ran, 2 for a mistake in the command, 1 otherwise.

use std::{io::Write, path::PathBuf, process::ExitCode};

use amity_spaces::{catalog::Catalog, launch, places::Places};
use amity_tasks::{Definition, Problem, State};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(code) => code,
        Err(Problem::Invalid(why)) => {
            eprintln!("amity-task: {why}");
            ExitCode::from(2)
        }
        Err(problem) => {
            eprintln!("amity-task: {problem}");
            ExitCode::from(1)
        }
    }
}

fn session() -> Result<amity_tasks::Session, Problem> {
    let places = Places::detect().ok_or_else(|| Problem::Failed("HOME is not set.".to_owned()))?;
    let catalog = Catalog::load(&places.catalog()).map_err(|error| Problem::Failed(error.to_string()))?;
    // The Space of this terminal, from its control group (Personal outside any Space).
    let space = launch::space_of_process(std::process::id()).unwrap_or(amity_spaces::places::PERSONAL);
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    Ok(amity_tasks::Session {
        places,
        catalog,
        space,
        runtime,
        by_amity: false,
    })
}

fn run(arguments: &[String]) -> Result<ExitCode, Problem> {
    let session = session()?;
    let folder = session.space_places().task_definitions();
    let jobs_folder = amity_tasks::jobs_folder()
        .ok_or_else(|| Problem::Failed("The session has no runtime folder.".to_owned()))?;
    let word = |index: usize| arguments.get(index).map(String::as_str);
    match word(0) {
        None | Some("tasks") | Some("list") => {
            let name = session
                .catalog
                .space(session.space)
                .map(|space| space.name.clone())
                .unwrap_or_default();
            println!("Project tasks in {name}");
            let found = amity_tasks::definitions(&folder);
            if found.good.is_empty() && found.damaged.is_empty() {
                println!(
                    "  No tasks yet: amity-task define NAME PROGRAM [ARGUMENT…] [--folder DIR] [--seconds N]"
                );
            }
            for definition in &found.good {
                println!(
                    "  {}  {} {}  in {}  [{} s]",
                    definition.name,
                    definition.program,
                    definition.arguments.join(" "),
                    definition.folder,
                    definition.seconds
                );
            }
            for damaged in &found.damaged {
                println!("  {damaged}: damaged, not run (left as it is)");
            }
            let jobs: Vec<_> = amity_tasks::jobs(&jobs_folder)
                .into_iter()
                .filter(|job| job.space == session.space)
                .collect();
            if !jobs.is_empty() {
                println!("Jobs");
            }
            for job in jobs {
                let output = amity_tasks::output(&jobs_folder, job.id).len();
                println!(
                    "  {} {} {} output={output}{}",
                    job.id,
                    job.task,
                    state_words(job.state),
                    if job.truncated { " (truncated)" } else { "" }
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("define") => {
            let name =
                word(1).ok_or_else(|| Problem::Invalid("define needs a name and a program.".to_owned()))?;
            let program = word(2).ok_or_else(|| Problem::Invalid("define needs a program.".to_owned()))?;
            let mut rest = Vec::new();
            let mut task_folder = std::env::current_dir()
                .map(|dir| dir.display().to_string())
                .unwrap_or_default();
            let mut seconds = 60;
            let mut index = 3;
            while index < arguments.len() {
                match arguments[index].as_str() {
                    "--folder" => {
                        let given = word(index + 1)
                            .ok_or_else(|| Problem::Invalid("--folder needs a folder.".to_owned()))?;
                        let path = PathBuf::from(given);
                        let path = if path.is_absolute() {
                            path
                        } else {
                            std::env::current_dir().unwrap_or_default().join(path)
                        };
                        task_folder = path.display().to_string();
                        index += 2;
                    }
                    "--seconds" => {
                        seconds = word(index + 1)
                            .and_then(|n| n.parse().ok())
                            .ok_or_else(|| Problem::Invalid("--seconds needs a number.".to_owned()))?;
                        index += 2;
                    }
                    other => {
                        rest.push(other.to_owned());
                        index += 1;
                    }
                }
            }
            let definition = Definition {
                name: name.to_owned(),
                program: program.to_owned(),
                arguments: rest,
                folder: task_folder,
                variables: Vec::new(),
                seconds,
            };
            amity_tasks::define(&folder, &definition)?;
            println!("Task {name} kept; nothing was run.");
            Ok(ExitCode::SUCCESS)
        }
        Some(verb @ ("run" | "build" | "test")) => {
            // `build`, `test` and `run` with no name run only the task of that name.
            let name = if verb == "run" {
                word(1).unwrap_or("run")
            } else {
                verb
            };
            let found = amity_tasks::definitions(&folder);
            let definition = found
                .good
                .into_iter()
                .find(|definition| definition.name == name)
                .ok_or_else(|| {
                    Problem::NotFound(format!("There is no task called {name}: nothing was run."))
                })?;
            follow(&session, &definition)
        }
        Some("exec") => {
            let program = word(1).ok_or_else(|| Problem::Invalid("exec needs a program.".to_owned()))?;
            let definition = Definition {
                name: "command".to_owned(),
                program: program.to_owned(),
                arguments: arguments[2..].to_vec(),
                folder: std::env::current_dir()
                    .map(|dir| dir.display().to_string())
                    .unwrap_or_default(),
                variables: Vec::new(),
                seconds: 60,
            };
            follow(&session, &definition)
        }
        Some("log") => {
            let id: u64 = word(1)
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| Problem::Invalid("log needs a job's number.".to_owned()))?;
            let job = amity_tasks::jobs(&jobs_folder)
                .into_iter()
                .find(|job| job.id == id && job.space == session.space)
                .ok_or_else(|| Problem::NotFound(format!("There is no job {id} in this Space.")))?;
            print!("{}", amity_tasks::output(&jobs_folder, job.id));
            Ok(ExitCode::SUCCESS)
        }
        Some("cancel") => {
            let id: u64 = word(1)
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| Problem::Invalid("cancel needs a job's number.".to_owned()))?;
            amity_tasks::cancel(&jobs_folder, session.space, id)?;
            println!(
                "Job {id} stopped. What it already wrote stays; look at the files if it was interrupted."
            );
            Ok(ExitCode::SUCCESS)
        }
        Some("explain") => {
            let id: u64 = word(1)
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| Problem::Invalid("explain needs a job's number.".to_owned()))?;
            let job = amity_tasks::jobs(&jobs_folder)
                .into_iter()
                .find(|job| job.id == id && job.space == session.space)
                .ok_or_else(|| Problem::NotFound(format!("There is no job {id} in this Space.")))?;
            let task_folder = amity_tasks::definitions(&folder)
                .good
                .into_iter()
                .find(|definition| definition.name == job.task)
                .map(|definition| PathBuf::from(definition.folder));
            match amityd::wire::explain(&amityd::explain::Target::Task(job.id), task_folder) {
                Ok(reply) => {
                    println!("{}", reply.text);
                    Ok(ExitCode::SUCCESS)
                }
                Err(error) => Err(Problem::Failed(error.to_string())),
            }
        }
        Some("remove") => {
            let name = word(1).ok_or_else(|| Problem::Invalid("remove needs a name.".to_owned()))?;
            amity_tasks::remove(&folder, name)?;
            println!("Task {name} removed; its files and earlier output stay.");
            Ok(ExitCode::SUCCESS)
        }
        Some(other) => Err(Problem::Invalid(format!(
            "\"{other}\" is not a command of amity-task."
        ))),
    }
}

fn follow(session: &amity_tasks::Session, definition: &Definition) -> Result<ExitCode, Problem> {
    let job = amity_tasks::run(session, definition, |chunk| {
        let mut out = std::io::stdout();
        let _ = out.write_all(chunk);
        let _ = out.flush();
    })?;
    println!(
        "Job {} ({}) {}{}",
        job.id,
        job.task,
        state_words(job.state),
        if job.truncated {
            "; only the first 32 KiB of its output were kept"
        } else {
            ""
        }
    );
    if !matches!(job.state, State::Exited(0) | State::Cancelled) {
        println!("Ask Amity why: amity-task explain {}", job.id);
    }
    Ok(match job.state {
        State::Exited(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        _ => ExitCode::from(1),
    })
}

fn state_words(state: State) -> String {
    match state {
        State::Running => "is running".to_owned(),
        State::Exited(0) => "finished".to_owned(),
        State::Exited(code) => format!("failed ({code})"),
        State::Cancelled => "was stopped".to_owned(),
        State::TimedOut => "ran out of time".to_owned(),
        State::Failed => "could not start".to_owned(),
    }
}
