//! What Settings > Developer reads from the system and writes to it: the versions of the
//! tool chains, the Git identity, the shells, the environment variables of the session
//! and the SSH key.
//!
//! Reading what programs print is separate from running them, so that it can be tested.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// What a program prints when it is run with `arguments`, if it runs and succeeds.
fn output_of(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The first word of `text` that starts with a digit: "rustc 1.91.1 (ed61e7d7e)" gives
/// "1.91.1".
fn version_word(text: &str) -> Option<&str> {
    text.split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
}

/// What is shown for Rust: the release channel, when the active tool chain follows one,
/// and the compiler's version. `rustc` is what `rustc --version` prints, `toolchain`
/// what `rustup show active-toolchain` prints.
pub fn rust_version(rustc: &str, toolchain: Option<&str>) -> Option<String> {
    let version = version_word(rustc)?;
    let channel = toolchain
        .and_then(|toolchain| toolchain.split(['-', ' ']).next())
        .filter(|channel| matches!(*channel, "stable" | "beta" | "nightly"));
    Some(match channel {
        Some(channel) => format!("{channel} {version}"),
        None => version.to_owned(),
    })
}

/// What is shown for Node.js. `version` is what `node --version` prints and `lts` what
/// `node -p "process.release.lts || ''"` prints: the release's code name, or nothing.
pub fn node_version(version: &str, lts: &str) -> Option<String> {
    let version = version_word(version)?;
    let is_lts = !matches!(lts.trim(), "" | "undefined" | "false");
    Some(if is_lts {
        format!("LTS {version}")
    } else {
        version.to_owned()
    })
}

/// The version in what `python3 --version` or `git --version` prints.
pub fn plain_version(printed: &str) -> Option<String> {
    version_word(printed).map(str::to_owned)
}

/// The versions of the tool chains on this computer; `None` for one that is not there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tools {
    pub rust: Option<String>,
    pub node: Option<String>,
    pub python: Option<String>,
    pub git: Option<String>,
}

fn tools() -> Tools {
    Tools {
        rust: output_of("rustc", &["--version"]).and_then(|rustc| {
            let toolchain = output_of("rustup", &["show", "active-toolchain"]);
            rust_version(&rustc, toolchain.as_deref())
        }),
        node: output_of("node", &["--version"]).and_then(|version| {
            let lts = output_of("node", &["-p", "process.release.lts || ''"]).unwrap_or_default();
            node_version(&version, &lts)
        }),
        python: output_of("python3", &["--version"]).and_then(|printed| plain_version(&printed)),
        git: output_of("git", &["--version"]).and_then(|printed| plain_version(&printed)),
    }
}

/// A shell a terminal can start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    /// "bash"
    pub name: String,
    /// "/bin/bash"
    pub path: PathBuf,
}

impl std::fmt::Display for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// The shells `/etc/shells` lists, each name once (the file names most of them twice,
/// below `/bin` and below `/usr/bin`).
pub fn shells(etc_shells: &str) -> Vec<Shell> {
    let mut found: Vec<Shell> = Vec::new();
    for line in etc_shells.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let path = Path::new(line);
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_absolute() && !found.iter().any(|shell| shell.name == name) {
            found.push(Shell {
                name: name.to_owned(),
                path: path.to_owned(),
            });
        }
    }
    found
}

/// Whether `name` can be the name of an environment variable.
pub fn valid_variable_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The variables in an `environment.d` file (systemd's format: `NAME=VALUE` lines,
/// `#` comments). A value below the home directory is shown with `~`, as people write it.
pub fn parse_environment(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') {
                return None;
            }
            let (name, value) = line.split_once('=')?;
            let (name, value) = (name.trim(), value.trim());
            valid_variable_name(name).then(|| {
                let value = match value.strip_prefix("${HOME}/") {
                    Some(rest) => format!("~/{rest}"),
                    None => value.to_owned(),
                };
                (name.to_owned(), value)
            })
        })
        .collect()
}

/// The content of the `environment.d` file for `variables`. Rows whose name is not a
/// variable name (still being typed, or empty) are left out. `~/` at the start of a
/// value is written as `${HOME}/`, which is what systemd expands.
pub fn format_environment(variables: &[(String, String)]) -> String {
    let mut text = String::from(
        "# Environment variables of the session, set in Settings > Developer.\n\
         # They apply from the next sign-in.\n",
    );
    for (name, value) in variables {
        let (name, value) = (name.trim(), value.trim());
        if !valid_variable_name(name) || value.contains(['\n', '\r']) {
            continue;
        }
        match value.strip_prefix("~/") {
            Some(rest) => text.push_str(&format!("{name}=${{HOME}}/{rest}\n")),
            None => text.push_str(&format!("{name}={value}\n")),
        }
    }
    text
}

/// The session's configuration directory: `$XDG_CONFIG_HOME` when it is an absolute
/// path, `~/.config` otherwise.
pub(crate) fn config_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
}

/// The file the session's environment variables are kept in. systemd reads it when the
/// user's session starts.
pub fn environment_file(home: &Path) -> PathBuf {
    config_home(home).join("environment.d/60-amityos.conf")
}

/// Stores the variables, replacing the file in one step.
pub fn save_environment(home: &Path, variables: &[(String, String)]) -> io::Result<()> {
    let path = environment_file(home);
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    let partial = path.with_extension("conf.partial");
    fs::write(&partial, format_environment(variables))?;
    fs::rename(&partial, &path)
}

/// The name and e-mail address Git signs commits with, for all repositories of the user
/// whose home directory is `home`.
pub fn git_identity(home: &Path) -> (String, String) {
    let value = |key: &str| {
        Command::new("git")
            .env("HOME", home)
            .args(["config", "--global", "--get", key])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    (value("user.name"), value("user.email"))
}

/// Stores the Git identity. An empty value removes the setting.
pub fn set_git_identity(home: &Path, name: &str, email: &str) -> Result<(), String> {
    for (key, value) in [("user.name", name.trim()), ("user.email", email.trim())] {
        // Git would read a value that starts with a dash as one of its options.
        if value.starts_with('-') {
            return Err("A name or address cannot start with a dash.".to_owned());
        }
        let mut command = Command::new("git");
        command.env("HOME", home).args(["config", "--global"]);
        if value.is_empty() {
            command.args(["--unset-all", key]);
        } else {
            command.args([key, value]);
        }
        let output = command
            .output()
            .map_err(|error| format!("Git could not be started: {error}"))?;
        // Removing a setting that is not there is reported with status 5.
        if !output.status.success() && !(value.is_empty() && output.status.code() == Some(5)) {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
    }
    Ok(())
}

/// An SSH key of the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshKey {
    /// "id_ed25519"
    pub name: String,
    /// "SHA256:..."; empty when it could not be worked out.
    pub fingerprint: String,
    /// The content of the `.pub` file: what is given to a server.
    pub public: String,
}

/// The fingerprint in what `ssh-keygen -lf KEY.pub` prints
/// ("256 SHA256:... comment (ED25519)").
pub fn fingerprint(printed: &str) -> Option<String> {
    printed
        .split_whitespace()
        .find(|word| word.starts_with("SHA256:") || word.starts_with("MD5:"))
        .map(str::to_owned)
}

/// The user's SSH key: the first of the usual names that has a public half.
fn ssh_key(home: &Path) -> Option<SshKey> {
    ["id_ed25519", "id_ecdsa", "id_rsa"].iter().find_map(|name| {
        let file = home.join(".ssh").join(format!("{name}.pub"));
        let public = fs::read_to_string(&file).ok()?.trim().to_owned();
        let printed = output_of("ssh-keygen", &["-l", "-f", &file.to_string_lossy()]);
        Some(SshKey {
            name: (*name).to_owned(),
            fingerprint: printed.as_deref().and_then(fingerprint).unwrap_or_default(),
            public,
        })
    })
}

/// Everything the page shows that comes from the system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub tools: Tools,
    pub git_name: String,
    pub git_email: String,
    pub shells: Vec<Shell>,
    /// The shell the user's account starts, from `$SHELL`.
    pub login_shell: Option<PathBuf>,
    pub variables: Vec<(String, String)>,
    pub key: Option<SshKey>,
}

/// Reads the facts. Several programs are run: do this off the interface's thread.
pub fn facts(home: &Path) -> Facts {
    let (git_name, git_email) = git_identity(home);
    Facts {
        tools: tools(),
        git_name,
        git_email,
        shells: shells(&fs::read_to_string("/etc/shells").unwrap_or_default()),
        login_shell: std::env::var_os("SHELL")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute()),
        variables: parse_environment(&fs::read_to_string(environment_file(home)).unwrap_or_default()),
        key: ssh_key(home),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_what_the_tools_print() {
        let rustc = "rustc 1.91.1 (ed61e7d7e 2025-11-07)";
        let stable = Some("stable-x86_64-unknown-linux-gnu (default)");
        assert_eq!(rust_version(rustc, stable).as_deref(), Some("stable 1.91.1"));
        // A pinned tool chain, and a compiler without rustup, have no channel.
        assert_eq!(
            rust_version(rustc, Some("1.91.1-x86_64-unknown-linux-gnu (overridden)")).as_deref(),
            Some("1.91.1")
        );
        assert_eq!(rust_version(rustc, None).as_deref(), Some("1.91.1"));
        assert_eq!(
            rust_version(
                "rustc 1.93.0-nightly (abc 2025-11-20)",
                Some("nightly-x86_64-unknown-linux-gnu")
            )
            .as_deref(),
            Some("nightly 1.93.0-nightly")
        );
        assert_eq!(rust_version("command not found", None), None);

        assert_eq!(node_version("v22.11.0", "Jod").as_deref(), Some("LTS 22.11.0"));
        assert_eq!(node_version("v23.1.0", "").as_deref(), Some("23.1.0"));
        assert_eq!(node_version("v23.1.0", "undefined").as_deref(), Some("23.1.0"));
        assert_eq!(node_version("", "Jod"), None);

        assert_eq!(plain_version("Python 3.13.1").as_deref(), Some("3.13.1"));
        assert_eq!(plain_version("git version 2.47.0").as_deref(), Some("2.47.0"));
        assert_eq!(
            plain_version("git version 2.39.2 (Apple Git-143)").as_deref(),
            Some("2.39.2")
        );
        assert_eq!(plain_version(""), None);
    }

    #[test]
    fn each_shell_is_listed_once() {
        let file = "# /etc/shells: valid login shells\n/bin/sh\n/usr/bin/sh\n/bin/bash\n/usr/bin/bash\n\n/usr/bin/zsh # extra\nrelative/shell\n";
        let names: Vec<String> = shells(file).iter().map(ToString::to_string).collect();
        assert_eq!(names, ["sh", "bash", "zsh"]);
        assert_eq!(shells(file)[1].path, Path::new("/bin/bash"));
        assert!(shells("").is_empty());
    }

    #[test]
    fn environment_variables_survive_their_file() {
        let variables = vec![
            ("EDITOR".to_owned(), "amity-code --wait".to_owned()),
            ("CARGO_HOME".to_owned(), "~/.cargo".to_owned()),
            ("PATH".to_owned(), "${HOME}bin:$PATH".to_owned()),
            // Still being typed, not a name, or more than a line: left out.
            ("".to_owned(), "nothing".to_owned()),
            ("2FAST".to_owned(), "x".to_owned()),
            ("WITH SPACE".to_owned(), "x".to_owned()),
            ("LINES".to_owned(), "a\nb".to_owned()),
        ];
        let text = format_environment(&variables);
        assert!(text.contains("EDITOR=amity-code --wait\n"));
        // The home directory is written the way systemd expands it.
        assert!(text.contains("CARGO_HOME=${HOME}/.cargo\n"));
        assert!(!text.contains("2FAST") && !text.contains("WITH SPACE") && !text.contains("LINES"));
        assert_eq!(parse_environment(&text), variables[..3]);

        let other = "# comment\n\nNAME = value with = sign \nbroken line\n=x\n_OK=1\n";
        assert_eq!(
            parse_environment(other),
            [
                ("NAME".to_owned(), "value with = sign".to_owned()),
                ("_OK".to_owned(), "1".to_owned())
            ]
        );
        assert!(valid_variable_name("NODE_ENV") && valid_variable_name("_x1"));
        assert!(!valid_variable_name("") && !valid_variable_name("1X") && !valid_variable_name("A-B"));
    }

    #[test]
    fn the_environment_is_stored_where_systemd_reads_it() {
        let home = std::env::temp_dir().join(format!("amity-developer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        // Whatever XDG_CONFIG_HOME says here, the file is below a configuration directory.
        let file = environment_file(&home);
        assert!(file.ends_with("environment.d/60-amityos.conf"));
        if file.starts_with(&home) {
            let variables = vec![("NODE_ENV".to_owned(), "development".to_owned())];
            save_environment(&home, &variables).unwrap();
            assert_eq!(parse_environment(&fs::read_to_string(&file).unwrap()), variables);
            assert!(!file.with_extension("conf.partial").exists());
            fs::remove_dir_all(&home).unwrap();
        }
    }

    #[test]
    fn the_git_identity_is_stored_and_read_back() {
        if output_of("git", &["--version"]).is_none() {
            // Nothing to store it with on this machine.
            return;
        }
        let home = std::env::temp_dir().join(format!("amity-developer-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();

        assert_eq!(git_identity(&home), (String::new(), String::new()));
        set_git_identity(&home, " Ada Lovelace ", "ada@example.org").unwrap();
        assert_eq!(
            git_identity(&home),
            ("Ada Lovelace".to_owned(), "ada@example.org".to_owned())
        );
        assert!(fs::read_to_string(home.join(".gitconfig"))
            .unwrap()
            .contains("Ada Lovelace"));
        // What Git would take for an option is refused, and changes nothing.
        assert!(set_git_identity(&home, "--unset-all", "ada@example.org").is_err());
        assert!(set_git_identity(&home, "Ada Lovelace", "-c core.editor=x").is_err());
        assert_eq!(
            git_identity(&home),
            ("Ada Lovelace".to_owned(), "ada@example.org".to_owned())
        );
        // An emptied field removes the setting; removing it twice is not an error.
        set_git_identity(&home, "Ada Lovelace", "").unwrap();
        set_git_identity(&home, "Ada Lovelace", "").unwrap();
        assert_eq!(git_identity(&home), ("Ada Lovelace".to_owned(), String::new()));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn fingerprints_are_found_in_what_ssh_keygen_prints() {
        assert_eq!(
            fingerprint("256 SHA256:AbCdEf0123456789/+xyz user@host (ED25519)").as_deref(),
            Some("SHA256:AbCdEf0123456789/+xyz")
        );
        assert_eq!(fingerprint("is not a public key file."), None);
    }
}
