//! What the first-run setup reads from the system and what it changes (design screenshot
//! 06): the languages, keyboard layouts and time zones there are, the ones set now, and
//! applying the choices: systemd-firstboot for the language and time zone, the keyboard's
//! file, useradd and chpasswd for the account, Amity's settings in the new home, PackageKit
//! for the toolchains, and the mark that the setup is done.

use std::path::{Path, PathBuf};

/// The root of the system the setup changes: `AMITY_SETUP_ROOT`, else `/`.
pub fn root() -> PathBuf {
    std::env::var_os("AMITY_SETUP_ROOT")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// A path of the system: under the root, else on this computer.
fn system_file(root: &Path, path: &str) -> PathBuf {
    let under = root.join(path.trim_start_matches('/'));
    if under.exists() {
        under
    } else {
        PathBuf::from(path)
    }
}

/// A language the system has: its locale and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    pub locale: String,
    pub name: String,
}

impl std::fmt::Display for Language {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.name)
    }
}

/// The UTF-8 locales glibc supports (`i18n/SUPPORTED`), named by their locale files'
/// titles ("English locale for Britain" becomes "English (Britain)").
pub fn languages(root: &Path) -> Vec<Language> {
    let folder = std::env::var_os("AMITY_SETUP_I18N")
        .map(PathBuf::from)
        .unwrap_or_else(|| system_file(root, "/usr/share/i18n"));
    let supported = std::fs::read_to_string(folder.join("SUPPORTED")).unwrap_or_default();
    let mut languages: Vec<Language> = supported
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let locale = words.next()?;
            (words.next() == Some("UTF-8") && !locale.contains('@')).then(|| locale.to_owned())
        })
        .map(|locale| {
            let base = locale.split('.').next().unwrap_or(&locale).to_owned();
            let title = std::fs::read_to_string(folder.join("locales").join(&base))
                .ok()
                .and_then(|text| {
                    text.lines().find_map(|line| {
                        line.trim()
                            .strip_prefix("title")
                            .map(|rest| rest.trim().trim_matches('"').to_owned())
                    })
                });
            Language {
                name: title
                    .map(|title| language_name(&title))
                    .unwrap_or_else(|| base.clone()),
                locale,
            }
        })
        .collect();
    languages.sort_by(|a, b| a.name.cmp(&b.name));
    languages.dedup_by(|a, b| a.name == b.name);
    languages
}

/// "English locale for Britain" as people say it: "English (Britain)".
pub fn language_name(title: &str) -> String {
    let title = title.trim();
    match title
        .split_once(" locale for ")
        .or_else(|| title.split_once(" language locale for "))
    {
        Some((language, place)) => format!(
            "{} ({})",
            language.trim_end_matches(" language"),
            place.trim_start_matches("the ")
        ),
        None => title.trim_end_matches(" locale").to_owned(),
    }
}

/// A keyboard layout: its code and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub code: String,
    pub name: String,
}

impl std::fmt::Display for Layout {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.name)
    }
}

/// The layouts of XKB's list (`! layout` of `evdev.lst`), by name.
pub fn layouts(root: &Path) -> Vec<Layout> {
    let text =
        std::fs::read_to_string(system_file(root, "/usr/share/X11/xkb/rules/evdev.lst")).unwrap_or_default();
    parse_layouts(&text)
}

pub fn parse_layouts(text: &str) -> Vec<Layout> {
    let mut inside = false;
    let mut layouts: Vec<Layout> = Vec::new();
    for line in text.lines() {
        if let Some(section) = line.strip_prefix("! ") {
            inside = section.trim() == "layout";
            continue;
        }
        if inside {
            let line = line.trim();
            if let Some((code, name)) = line.split_once(char::is_whitespace) {
                layouts.push(Layout {
                    code: code.to_owned(),
                    name: name.trim().to_owned(),
                });
            }
        }
    }
    layouts.sort_by(|a, b| a.name.cmp(&b.name));
    layouts
}

/// The time zones (`zone1970.tab`, else `tzdata.zi`), sorted.
pub fn time_zones(root: &Path) -> Vec<String> {
    let folder = system_file(root, "/usr/share/zoneinfo");
    let mut zones: Vec<String> = std::fs::read_to_string(folder.join("zone1970.tab"))
        .ok()
        .map(|text| {
            text.lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split('\t').nth(2).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if zones.is_empty() {
        zones = std::fs::read_to_string(folder.join("tzdata.zi"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                line.strip_prefix("Z ")
                    .and_then(|rest| rest.split_whitespace().next())
                    .map(str::to_owned)
            })
            .filter(|zone| zone.contains('/') && !zone.starts_with("Etc/"))
            .collect();
    }
    zones.push("UTC".to_owned());
    zones.sort();
    zones.dedup();
    zones
}

/// The language, layout and time zone set now.
pub fn current(root: &Path) -> (Option<String>, Option<String>, Option<String>) {
    let locale = std::fs::read_to_string(root.join("etc/locale.conf"))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("LANG=")
                    .map(|value| value.trim_matches('"').to_owned())
            })
        })
        .or_else(|| std::env::var("LANG").ok())
        .filter(|locale| !locale.is_empty() && locale != "C" && locale != "POSIX");
    let layout = std::fs::read_to_string(root.join("etc/default/keyboard"))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("XKBLAYOUT=")
                    .map(|value| value.trim_matches('"').split(',').next().unwrap_or("").to_owned())
            })
        })
        .filter(|layout| !layout.is_empty());
    let zone = std::fs::read_to_string(root.join("etc/timezone"))
        .ok()
        .map(|text| text.trim().to_owned())
        .or_else(|| {
            std::fs::read_link(root.join("etc/localtime"))
                .ok()
                .and_then(|target| {
                    target
                        .to_string_lossy()
                        .split("zoneinfo/")
                        .nth(1)
                        .map(str::to_owned)
                })
        })
        .filter(|zone| !zone.is_empty());
    (locale, layout, zone)
}

/// What is built here: it decides the toolchains installed with the setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Web,
    Games,
    Mobile,
    Design,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Web, Kind::Games, Kind::Mobile, Kind::Design];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Web => "Web apps",
            Kind::Games => "Games",
            Kind::Mobile => "Mobile apps",
            Kind::Design => "Design",
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Kind::Web => "Sites, services and their APIs. Node.js and Git are installed.",
            Kind::Games => "Engines, sprites and levels. Git is installed; the Store has kits.",
            Kind::Mobile => "Apps for phones. Git is installed; the Store has the tools.",
            Kind::Design => "Interfaces, pictures and prototypes. The Store has kits.",
        }
    }

    /// The system's packages it installs.
    pub fn packages(self) -> &'static [&'static str] {
        match self {
            Kind::Web => &["nodejs", "npm", "git"],
            Kind::Games | Kind::Mobile => &["git"],
            Kind::Design => &[],
        }
    }
}

/// Everything chosen, which the privileged part applies.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub locale: Option<String>,
    pub layout: Option<String>,
    pub time_zone: Option<String>,
    pub full_name: String,
    pub user: String,
    pub kinds: Vec<Kind>,
    pub amity: amity_config::Amity,
    #[serde(default)]
    pub diagnostics: amity_config::Diagnostics,
}

/// A user name from a full name: its first word, in small letters, without what a user
/// name cannot have.
pub fn user_name(full_name: &str) -> String {
    let first = full_name.split_whitespace().next().unwrap_or("");
    let name: String = first
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-' || *c == '_')
        .take(31)
        .collect();
    name.trim_start_matches(|c: char| c.is_ascii_digit() || c == '-')
        .to_owned()
}

/// Why a user name cannot be used, if it cannot.
pub fn user_problem(user: &str, root: &Path) -> Option<String> {
    if user.is_empty() {
        return Some("Choose a user name.".to_owned());
    }
    let good = user
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && user
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && user.len() <= 32;
    if !good {
        return Some(
            "A user name has small letters, digits, \"-\" and \"_\", and starts with a letter.".to_owned(),
        );
    }
    let passwd = std::fs::read_to_string(root.join("etc/passwd")).unwrap_or_default();
    if passwd.lines().any(|line| line.split(':').next() == Some(user)) {
        return Some(format!("There is a user called {user} already."));
    }
    None
}

/// Why a password cannot be used, if it cannot.
pub fn password_problem(password: &str, again: &str) -> Option<&'static str> {
    if password.chars().count() < 8 {
        Some("A password needs at least 8 characters.")
    } else if password != again {
        Some("The two passwords are not the same.")
    } else if password.contains('\n') || password.contains(':') {
        Some("A password cannot have \":\" or a new line in it.")
    } else {
        None
    }
}

fn run(program: &str, arguments: &[String], input: Option<&str>) -> Result<(), String> {
    use std::io::Write;
    let mut command = std::process::Command::new(program);
    command
        .args(arguments)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    command.stdin(if input.is_some() {
        std::process::Stdio::piped()
    } else {
        std::process::Stdio::null()
    });
    let mut child = command
        .spawn()
        .map_err(|error| format!("{program} could not be run: {error}"))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(input.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Applies the plan to the system at `root`, as root: the password comes apart from the
/// plan, so that it is never written to a file.
pub fn apply(plan: &Plan, password: &str, root: &Path) -> Result<(), String> {
    // Once only: the setup's session may run this as root without a password.
    if root.join("var/lib/amityos/setup-done").exists() {
        return Err("The setup is done already.".to_owned());
    }
    let root_word = root.display().to_string();
    // Language and time zone.
    let mut firstboot = vec![format!("--root={root_word}"), "--force".to_owned()];
    if let Some(locale) = &plan.locale {
        firstboot.push(format!("--locale={locale}"));
    }
    if let Some(zone) = &plan.time_zone {
        firstboot.push(format!("--timezone={zone}"));
    }
    run("systemd-firstboot", &firstboot, None)?;
    // The keyboard's layout, for the console and the session (Debian's file).
    if let Some(layout) = &plan.layout {
        let file = root.join("etc/default/keyboard");
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let text = format!("XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{layout}\"\nXKBVARIANT=\"\"\nXKBOPTIONS=\"\"\nBACKSPACE=\"guess\"\n");
        std::fs::write(&file, text).map_err(|error| format!("The keyboard could not be set: {error}"))?;
    }
    // The account, in the groups of the system that exist.
    if let Some(problem) = user_problem(&plan.user, root) {
        return Err(problem);
    }
    let groups_file = std::fs::read_to_string(root.join("etc/group")).unwrap_or_default();
    let groups: Vec<&str> = ["sudo", "video", "audio", "input", "render"]
        .into_iter()
        .filter(|group| {
            groups_file
                .lines()
                .any(|line| line.split(':').next() == Some(*group))
        })
        .collect();
    let mut useradd = vec![
        format!("--root={root_word}"),
        "--create-home".to_owned(),
        "--shell".to_owned(),
        "/bin/bash".to_owned(),
        "--comment".to_owned(),
        plan.full_name.replace(':', " "),
    ];
    if !groups.is_empty() {
        useradd.push("--groups".to_owned());
        useradd.push(groups.join(","));
    }
    useradd.push(plan.user.clone());
    run("useradd", &useradd, None)?;
    run(
        "chpasswd",
        &[format!("--root={root_word}")],
        Some(&format!("{}:{password}\n", plan.user)),
    )?;
    // Amity's settings and what is built, in the new home, the user's.
    let home = root.join("home").join(&plan.user);
    let config = home.join(".config/amityos");
    std::fs::create_dir_all(&config).map_err(|error| error.to_string())?;
    std::fs::write(
        config.join("amity.json"),
        serde_json::to_string_pretty(&plan.amity).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    std::fs::write(
        config.join("setup.json"),
        serde_json::json!({ "kinds": plan.kinds }).to_string(),
    )
    .map_err(|error| error.to_string())?;
    std::fs::write(
        config.join("diagnostics.json"),
        serde_json::to_string_pretty(&plan.diagnostics).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if let Some((uid, gid)) = ids(root, &plan.user) {
        for path in [
            home.join(".config"),
            config.clone(),
            config.join("amity.json"),
            config.join("setup.json"),
            config.join("diagnostics.json"),
        ] {
            let _ = std::os::unix::fs::chown(&path, Some(uid), Some(gid));
        }
    }
    // The toolchains of what is built.
    let mut packages: Vec<&str> = plan
        .kinds
        .iter()
        .flat_map(|kind| kind.packages().iter().copied())
        .collect();
    packages.sort_unstable();
    packages.dedup();
    if !packages.is_empty() {
        let mut arguments = vec!["--plain".to_owned(), "-y".to_owned(), "install".to_owned()];
        arguments.extend(packages.iter().map(|package| (*package).to_owned()));
        // A toolchain that cannot be installed now can be from the Store later.
        let _ = run("pkcon", &arguments, None);
    }
    let done = root.join("var/lib/amityos/setup-done");
    if let Some(folder) = done.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    std::fs::write(done, format!("{}\n", plan.user)).map_err(|error| error.to_string())
}

fn ids(root: &Path, user: &str) -> Option<(u32, u32)> {
    let passwd = std::fs::read_to_string(root.join("etc/passwd")).ok()?;
    let line = passwd.lines().find(|line| line.split(':').next() == Some(user))?;
    let fields: Vec<&str> = line.split(':').collect();
    Some((fields.get(2)?.parse().ok()?, fields.get(3)?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_systems_files() {
        assert_eq!(language_name("English locale for Britain"), "English (Britain)");
        assert_eq!(
            language_name("German language locale for Germany"),
            "German (Germany)"
        );
        let lst = "! model\n  pc105  Generic\n\n! layout\n  us              English (US)\n  gb              English (UK)\n\n! variant\n  intl  us: English (intl)\n";
        assert_eq!(
            parse_layouts(lst),
            vec![
                Layout {
                    code: "gb".into(),
                    name: "English (UK)".into()
                },
                Layout {
                    code: "us".into(),
                    name: "English (US)".into()
                }
            ]
        );
    }

    #[test]
    fn user_names_and_passwords() {
        assert_eq!(user_name("Robin Ashby"), "robin");
        assert_eq!(user_name("  Ève "), "ve");
        let root = std::env::temp_dir().join(format!("amity-setup-names-{}", std::process::id()));
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::write(
            root.join("etc/passwd"),
            "root:x:0:0::/root:/bin/bash\namity:x:1000:1000::/home/amity:/bin/bash\n",
        )
        .unwrap();
        assert!(user_problem("amity", &root).unwrap().contains("already"));
        assert!(user_problem("Robin", &root).is_some());
        assert_eq!(user_problem("robin", &root), None);
        assert_eq!(
            password_problem("short", "short"),
            Some("A password needs at least 8 characters.")
        );
        assert_eq!(
            password_problem("long enough", "long enougj"),
            Some("The two passwords are not the same.")
        );
        assert_eq!(password_problem("long enough", "long enough"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
