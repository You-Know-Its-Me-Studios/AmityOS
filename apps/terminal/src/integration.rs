//! The shell's integration: after the user's own start-up file, bash and zsh are given
//! hooks that tell the Terminal when a command starts (OSC 133;C), when it ends and with
//! what status (OSC 633;E with its words, then OSC 133;D), and the folder (OSC 7). Amity
//! watches for errors with them (design screenshot 17). Other shells start as they are.

use std::{collections::HashMap, path::PathBuf};

/// bash's start-up file: the user's ~/.bashrc first. PS0 is written when a command is read
/// (not for an empty line), the prompt command after it ends.
const BASH: &str = r#"# The AmityOS Terminal's hooks, after your own ~/.bashrc.
[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc"
__amity_prompt() {
    local status=$?
    local command
    command=$(HISTTIMEFORMAT= builtin history 1 2>/dev/null | sed 's/^ *[0-9]*\*\{0,1\} *//')
    command=${command//[$'\a\e']/}
    printf '\e]633;E;%s\a\e]133;D;%s\a' "$command" "$status"
    printf '\e]7;file://%s%s\a' "${HOSTNAME:-localhost}" "$PWD"
    return $status
}
PS0="${PS0}\e]133;C\a"
PROMPT_COMMAND="__amity_prompt${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
"#;

/// zsh's: ZDOTDIR points here; the user's files are read from the home folder.
const ZSHENV: &str = r#"# The AmityOS Terminal's hooks.
ZDOTDIR=$HOME
[ -f "$HOME/.zshenv" ] && . "$HOME/.zshenv"
"#;
const ZSHRC: &str = r#"# The AmityOS Terminal's hooks, after your own ~/.zshrc.
ZDOTDIR=$HOME
[ -f "$HOME/.zshrc" ] && . "$HOME/.zshrc"
autoload -Uz add-zsh-hook
__amity_preexec() { __amity_command=$1; printf '\e]133;C\a'; }
__amity_precmd() {
    local s=$?
    if [ -n "$__amity_command" ]; then
        printf '\e]633;E;%s\a\e]133;D;%s\a' "${__amity_command//$'\a'/}" "$s"
    fi
    __amity_command=
    printf '\e]7;file://%s%s\a' "${HOST:-localhost}" "$PWD"
}
add-zsh-hook preexec __amity_preexec
add-zsh-hook precmd __amity_precmd
"#;

/// Where the hooks are written: the session's runtime folder.
fn folder() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| {
            // SAFETY: getuid cannot fail.
            std::env::temp_dir().join(format!("amity-terminal-{}", unsafe { libc::getuid() }))
        });
    base.join("amity-terminal")
}

fn write(path: &std::path::Path, text: &str) -> bool {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    std::fs::read_to_string(path).is_ok_and(|now| now == text) || std::fs::write(path, text).is_ok()
}

/// The shell's arguments and environment that bring the hooks in.
pub fn prepare(shell: &str) -> (Vec<String>, HashMap<String, String>) {
    let mut env = HashMap::new();
    let here = folder();
    match shell {
        "bash" => {
            let rc = here.join("bashrc");
            if write(&rc, BASH) {
                return (
                    vec!["--rcfile".to_owned(), rc.display().to_string(), "-i".to_owned()],
                    env,
                );
            }
        }
        "zsh" => {
            let dir = here.join("zsh");
            if write(&dir.join(".zshenv"), ZSHENV) && write(&dir.join(".zshrc"), ZSHRC) {
                env.insert("ZDOTDIR".to_owned(), dir.display().to_string());
            }
        }
        _ => {}
    }
    (Vec::new(), env)
}
