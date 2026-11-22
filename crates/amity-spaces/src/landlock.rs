//! What an application started in a Space may reach, and confining it to that with
//! Landlock (decision 0011).
//!
//! An application in a Space other than Personal may read the system and write only its
//! Space's home and state, the session's runtime folder, `/tmp` and `/dev`, plus the
//! folders shared into the Space as each share allows. The user's other Spaces, the
//! records of its own Space and the rest of the user's home are out of its reach.
//! `/sys` is only readable, so a confined application cannot move itself into another
//! Space's control group either.
//!
//! The rules are applied by `amity-space-run`, which systemd starts in front of the
//! application: it reads the rules from its arguments, restricts itself and then runs the
//! application, which cannot lift the restriction. Landlock needs no privileges; a kernel
//! without it runs the application unconfined, and the wrapper says so.

use std::{
    ffi::{OsStr, OsString},
    fmt,
    path::{Path, PathBuf},
};

use crate::{catalog::Share, places::SpacePlaces};

/// What the system offers every confined application to read (and run).
pub const SYSTEM: [&str; 12] = [
    "/usr", "/etc", "/opt", "/var", "/proc", "/sys", "/run", "/bin", "/sbin", "/lib", "/lib64", "/srv",
];
/// What every confined application may write.
pub const SCRATCH: [&str; 2] = ["/tmp", "/dev"];
/// Folders in the user's home a confined application may read: fonts, icons, themes and
/// the user's own Flatpak applications.
pub const HOME_READABLE: [&str; 6] = [
    ".local/share/fonts",
    ".fonts",
    ".local/share/icons",
    ".icons",
    ".local/share/themes",
    ".local/share/flatpak",
];

/// The folders an application may read, and those it may also write.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
}

/// The rules of an application started in `space`, which has `shares` shared into it.
/// `home` is the user's own home and `runtime` the session's runtime folder
/// (`XDG_RUNTIME_DIR`), where the display, sound and session bus sockets are. None for
/// Personal, which is not confined.
pub fn rules<'a>(
    space: &SpacePlaces,
    shares: impl IntoIterator<Item = &'a Share>,
    home: &Path,
    runtime: Option<&Path>,
) -> Option<Rules> {
    if !space.confined {
        return None;
    }
    let mut rules = Rules::default();
    rules.read.extend(SYSTEM.iter().map(PathBuf::from));
    rules
        .read
        .extend(HOME_READABLE.iter().map(|inside| home.join(inside)));
    rules.write.extend(SCRATCH.iter().map(PathBuf::from));
    rules.write.extend(runtime.map(Path::to_path_buf));
    rules.write.extend(
        [
            &space.home,
            &space.config,
            &space.data,
            &space.cache,
            &space.state,
            &space.temp,
            &space.build,
        ]
        .into_iter()
        .cloned(),
    );
    for share in shares {
        if share.target != space.id {
            continue;
        }
        if share.writable {
            rules.write.push(share.source.clone());
        } else {
            rules.read.push(share.source.clone());
        }
    }
    Some(rules)
}

impl Rules {
    /// The rules as `amity-space-run` reads them: `--read <folder>` and `--write <folder>`
    /// for each, then `--`, after which the application's command line follows. A folder
    /// whose name is not UTF-8 is left out, so it stays out of reach.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        for (flag, folders) in [("--read", &self.read), ("--write", &self.write)] {
            for folder in folders {
                if let Some(folder) = folder.to_str() {
                    arguments.push(flag.to_owned());
                    arguments.push(folder.to_owned());
                }
            }
        }
        arguments.push("--".to_owned());
        arguments
    }

    /// Reads what [`Rules::arguments`] wrote, followed by the command line to run.
    pub fn from_arguments(arguments: &[OsString]) -> Result<(Rules, Vec<OsString>), String> {
        let mut rules = Rules::default();
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            let list = match argument.to_str() {
                Some("--") => {
                    let command: Vec<OsString> = rest.cloned().collect();
                    if command.is_empty() {
                        return Err("no program to run after \"--\"".to_owned());
                    }
                    return Ok((rules, command));
                }
                Some("--read") => &mut rules.read,
                Some("--write") => &mut rules.write,
                _ => {
                    return Err(format!(
                        "{} is not --read, --write or --",
                        argument.to_string_lossy()
                    ))
                }
            };
            let folder = rest.next().map(PathBuf::from).ok_or("a folder is missing")?;
            if !folder.is_absolute() {
                return Err(format!("{} is not a whole path", folder.display()));
            }
            list.push(folder);
        }
        Err("no \"--\" before the program to run".to_owned())
    }
}

// The kernel's interface (linux/landlock.h).
const CREATE_RULESET_VERSION: u32 = 1;
const RULE_PATH_BENEATH: libc::c_int = 1;
const EXECUTE: u64 = 1 << 0;
const WRITE_FILE: u64 = 1 << 1;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
const REMOVE_DIR: u64 = 1 << 4;
const REMOVE_FILE: u64 = 1 << 5;
const MAKE_CHAR: u64 = 1 << 6;
const MAKE_DIR: u64 = 1 << 7;
const MAKE_REG: u64 = 1 << 8;
const MAKE_SOCK: u64 = 1 << 9;
const MAKE_FIFO: u64 = 1 << 10;
const MAKE_BLOCK: u64 = 1 << 11;
const MAKE_SYM: u64 = 1 << 12;
/// Version 2: moving and linking files between folders.
const REFER: u64 = 1 << 13;
/// Version 3: truncating files.
const TRUNCATE: u64 = 1 << 14;

/// What a rule for reading grants.
const READ: u64 = EXECUTE | READ_FILE | READ_DIR;
/// What is restricted, and what a rule for writing grants: everything the kernel's
/// `version` can restrict about files. Ioctls on devices (version 5) and the network
/// (version 4) are left alone.
fn handled(version: i64) -> u64 {
    let mut access = READ
        | WRITE_FILE
        | REMOVE_DIR
        | REMOVE_FILE
        | MAKE_CHAR
        | MAKE_DIR
        | MAKE_REG
        | MAKE_SOCK
        | MAKE_FIFO
        | MAKE_BLOCK
        | MAKE_SYM;
    if version >= 2 {
        access |= REFER;
    }
    if version >= 3 {
        access |= TRUNCATE;
    }
    access
}
/// What a rule for a file rather than a folder may grant.
const FILE_ACCESS: u64 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

/// What applying the rules did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The kernel's Landlock version.
    pub version: i64,
    /// Folders of the rules that do not exist, which therefore grant nothing.
    pub missing: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LandlockError {
    /// The kernel has no Landlock, or it is switched off: why.
    Unsupported(String),
    /// It is there, but the rules could not be applied: why.
    Failed(String),
}

impl fmt::Display for LandlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LandlockError::Unsupported(why) => write!(f, "Landlock is not available: {why}"),
            LandlockError::Failed(why) => write!(f, "Landlock rules could not be applied: {why}"),
        }
    }
}

impl std::error::Error for LandlockError {}

/// The kernel's Landlock version, or why there is none.
pub fn version() -> Result<i64, LandlockError> {
    // SAFETY: asking for the version passes no memory.
    let version = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0usize,
            CREATE_RULESET_VERSION,
        )
    };
    if version < 0 {
        let error = std::io::Error::last_os_error();
        return Err(LandlockError::Unsupported(match error.raw_os_error() {
            Some(libc::ENOSYS) => "the kernel was built without it".to_owned(),
            Some(libc::EOPNOTSUPP) => "it is switched off in this kernel".to_owned(),
            _ => error.to_string(),
        }));
    }
    Ok(version)
}

/// Restricts the calling thread, and every program it runs from now on, to `rules`.
/// It cannot be undone. Call it in the thread that then runs the application.
pub fn apply(rules: &Rules) -> Result<Applied, LandlockError> {
    use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};

    let version = version()?;
    let failed = |what: &str| LandlockError::Failed(format!("{what}: {}", std::io::Error::last_os_error()));
    let attribute = RulesetAttr {
        handled_access_fs: handled(version),
    };
    // SAFETY: the attribute lives across the call and its size is given.
    let ruleset = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attribute as *const RulesetAttr,
            std::mem::size_of::<RulesetAttr>(),
            0u32,
        )
    };
    if ruleset < 0 {
        return Err(failed("creating the rule set"));
    }
    let ruleset = ruleset as libc::c_int;
    let close = || {
        // SAFETY: the rule set's descriptor is ours and closed once.
        unsafe { libc::close(ruleset) };
    };
    let mut missing = Vec::new();
    let lists = [(&rules.read, READ), (&rules.write, handled(version))];
    for (folders, access) in lists {
        for folder in folders {
            let Ok(opened) = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_PATH)
                .open(folder)
            else {
                missing.push(folder.clone());
                continue;
            };
            let is_folder = opened.metadata().is_ok_and(|metadata| metadata.is_dir());
            let allowed =
                access & attribute.handled_access_fs & if is_folder { u64::MAX } else { FILE_ACCESS };
            let rule = PathBeneathAttr {
                allowed_access: allowed,
                parent_fd: opened.as_raw_fd(),
            };
            // SAFETY: the rule lives across the call; the descriptors are open.
            let added = unsafe {
                libc::syscall(
                    libc::SYS_landlock_add_rule,
                    ruleset,
                    RULE_PATH_BENEATH,
                    &rule as *const PathBeneathAttr,
                    0u32,
                )
            };
            if added < 0 {
                let error = failed(&format!("adding {}", folder.display()));
                close();
                return Err(error);
            }
        }
    }
    // SAFETY: plain calls on this thread with the rule set's open descriptor.
    let restricted = unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            -1
        } else {
            libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0u32)
        }
    };
    let result = if restricted < 0 {
        Err(failed("restricting the program"))
    } else {
        Ok(Applied { version, missing })
    };
    close();
    result
}

/// The program `amity-space-run`: applies the rules in `arguments` and runs the command
/// line after them in its place. Returns only when that cannot be done, with the exit
/// status to end with.
pub fn run(arguments: &[OsString]) -> i32 {
    use std::os::unix::process::CommandExt;

    let (rules, command) = match Rules::from_arguments(arguments) {
        Ok(read) => read,
        Err(why) => {
            eprintln!("amity-space-run: {why}");
            return 2;
        }
    };
    match apply(&rules) {
        Ok(_) => {}
        Err(LandlockError::Unsupported(why)) => {
            eprintln!("amity-space-run: the Space's files are not protected from this program: {why}");
        }
        Err(error) => {
            // Better not to start than to start with more reach than the Space allows.
            eprintln!("amity-space-run: {error}");
            return 1;
        }
    }
    let program: &OsStr = &command[0];
    let error = std::process::Command::new(program).args(&command[1..]).exec();
    eprintln!(
        "amity-space-run: {} could not be run: {error}",
        program.to_string_lossy()
    );
    127
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{testing::scratch, Places};

    fn os(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_space_reaches_its_own_folders_the_system_and_its_shares() {
        let places = Places::new("/home/ada".into(), "/home/ada/.local/share/amityos/spaces".into());
        let work = places.space(2);
        let share = |target, source: &str, writable| Share {
            target,
            from: 1,
            source: source.into(),
            alias: "x".into(),
            writable,
        };
        let shares = [
            share(2, "/home/ada/Documents", false),
            share(2, "/home/ada/Music", true),
            share(3, "/home/ada/Secret", true),
        ];
        let rules = rules(&work, &shares, &places.home, Some(Path::new("/run/user/1000"))).unwrap();
        let root = Path::new("/home/ada/.local/share/amityos/spaces/2");
        assert!(rules.write.contains(&root.join("home")));
        assert!(rules.write.contains(&root.join("state/config")));
        assert!(rules.write.contains(&PathBuf::from("/run/user/1000")));
        assert!(rules.read.contains(&PathBuf::from("/usr")));
        assert!(rules
            .read
            .contains(&PathBuf::from("/home/ada/.local/share/fonts")));
        assert!(rules.read.contains(&PathBuf::from("/home/ada/Documents")));
        assert!(rules.write.contains(&PathBuf::from("/home/ada/Music")));
        // Not its records, not the home itself, not another Space's share.
        let everything: Vec<&PathBuf> = rules.read.iter().chain(&rules.write).collect();
        assert!(!everything
            .iter()
            .any(|path| path.starts_with(root.join("records"))));
        assert!(!everything.contains(&&PathBuf::from("/home/ada")));
        assert!(!everything.contains(&&PathBuf::from("/home/ada/Secret")));
        assert!(!everything
            .iter()
            .any(|path| path.starts_with("/sys") && rules.write.contains(path)));
        // Personal is not confined.
        assert_eq!(super::rules(&places.space(1), &shares, &places.home, None), None);
    }

    #[test]
    fn rules_travel_as_arguments() {
        let rules = Rules {
            read: vec!["/usr".into(), "/home/ada/Documents and Notes".into()],
            write: vec!["/tmp".into()],
        };
        let mut arguments: Vec<OsString> = rules.arguments().into_iter().map(OsString::from).collect();
        assert_eq!(
            arguments,
            os(&[
                "--read",
                "/usr",
                "--read",
                "/home/ada/Documents and Notes",
                "--write",
                "/tmp",
                "--"
            ])
        );
        arguments.extend(os(&["gnome-text-editor", "--", "notes.txt"]));
        let (read, command) = Rules::from_arguments(&arguments).unwrap();
        assert_eq!(read, rules);
        assert_eq!(command, os(&["gnome-text-editor", "--", "notes.txt"]));
        assert!(Rules::from_arguments(&os(&["--read", "/usr", "--"])).is_err());
        assert!(Rules::from_arguments(&os(&["--read", "/usr", "editor"])).is_err());
        assert!(Rules::from_arguments(&os(&["--read", "relative", "--", "editor"])).is_err());
        assert!(Rules::from_arguments(&os(&["--read"])).is_err());
        assert!(Rules::from_arguments(&os(&["editor"])).is_err());
    }

    #[test]
    fn what_is_restricted_follows_the_kernels_version() {
        assert_eq!(handled(1) & (REFER | TRUNCATE), 0);
        assert_eq!(handled(2) & REFER, REFER);
        assert_eq!(handled(3) & TRUNCATE, TRUNCATE);
        assert_eq!(handled(1) & READ, READ);
        assert_eq!(std::mem::size_of::<PathBeneathAttr>(), 12);
    }

    /// Applies rules in a thread of its own, as the wrapper does in its process, and checks
    /// that what they leave out is out of reach. On a kernel without Landlock it checks
    /// that this is said, and that nothing is restricted.
    #[test]
    fn rules_hold_on_this_kernel() {
        let folder = scratch("landlock");
        let open = folder.join("open");
        let shut = folder.join("shut");
        std::fs::create_dir_all(&open).unwrap();
        std::fs::create_dir_all(&shut).unwrap();
        std::fs::write(open.join("a"), "a").unwrap();
        std::fs::write(shut.join("b"), "b").unwrap();
        let rules = Rules {
            read: vec![open.clone(), folder.join("missing")],
            write: vec![],
        };
        let outcome = std::thread::spawn(move || {
            let applied = apply(&rules);
            let read_open = std::fs::read_to_string(open.join("a")).ok();
            let read_shut = std::fs::read_to_string(shut.join("b")).map_err(|error| error.kind());
            let write_open = std::fs::write(open.join("c"), "c").map_err(|error| error.kind());
            (applied, read_open, read_shut, write_open)
        })
        .join()
        .unwrap();
        match outcome {
            (Ok(applied), read_open, read_shut, write_open) => {
                println!("Landlock version {} applied", applied.version);
                assert_eq!(applied.missing, [folder.join("missing")]);
                assert_eq!(read_open.as_deref(), Some("a"));
                assert_eq!(read_shut, Err(std::io::ErrorKind::PermissionDenied));
                assert_eq!(write_open, Err(std::io::ErrorKind::PermissionDenied));
            }
            (Err(LandlockError::Unsupported(why)), read_open, read_shut, _) => {
                println!("Landlock is not available here: {why}");
                assert_eq!(read_open.as_deref(), Some("a"));
                assert_eq!(read_shut.as_deref(), Ok("b"));
            }
            (Err(error), ..) => panic!("{error}"),
        }
        // This thread was never restricted.
        assert!(std::fs::read_to_string(folder.join("shut/b")).is_ok());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
