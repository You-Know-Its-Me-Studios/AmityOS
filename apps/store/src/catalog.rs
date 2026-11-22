//! What the Store offers (design screenshot 11): the applications of the Flatpak remotes
//! (their AppStream data), which of them are installed, the kits (`amityos/store/kits.json`
//! in the system's data folders), and the toolchains, installed and updated through
//! PackageKit (`pkcon`).

use std::path::{Path, PathBuf};

/// An application a remote offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub developer: Option<String>,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub icon: Option<PathBuf>,
    pub remote: String,
}

/// A shelf of the sidebar: which applications it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    GameDev,
    Design,
    Mobile,
}

impl Shelf {
    /// Whether an application belongs on the shelf, by its AppStream categories and
    /// keywords.
    pub fn holds(self, app: &App) -> bool {
        let has = |names: &[&str]| {
            app.categories
                .iter()
                .any(|category| names.contains(&category.as_str()))
        };
        let says = |words: &[&str]| {
            let text = format!("{} {} {}", app.name, app.summary, app.keywords.join(" ")).to_lowercase();
            words.iter().any(|word| text.contains(word))
        };
        match self {
            Shelf::GameDev => {
                (has(&["Development"]) && (has(&["Game"]) || says(&["game", "sprite", "level"])))
                    || says(&["game engine", "sprite"])
            }
            Shelf::Design => {
                has(&[
                    "Graphics",
                    "2DGraphics",
                    "3DGraphics",
                    "VectorGraphics",
                    "RasterGraphics",
                ]) || says(&["design", "prototype"])
            }
            Shelf::Mobile => says(&["android", "mobile", "flutter", "ios "]),
        }
    }
}

/// The text of the first element `tag` in `xml` that has no language set.
fn first(xml: &str, tag: &str) -> Option<String> {
    let mut rest = xml;
    loop {
        let start = rest.find(&format!("<{tag}"))?;
        let after = &rest[start + tag.len() + 1..];
        let close = after.find('>')?;
        let attributes = &after[..close];
        // `<name>` but not `<names>`; the untranslated one.
        if (attributes.is_empty() || attributes.starts_with(' '))
            && !attributes.contains("xml:lang")
            && !attributes.ends_with('/')
        {
            let body = &after[close + 1..];
            let end = body.find(&format!("</{tag}>"))?;
            return Some(unescape(body[..end].trim()));
        }
        rest = &after[close..];
    }
}

/// The texts of every element `tag` in `xml`.
fn all(xml: &str, tag: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&format!("<{tag}>")) {
        let body = &rest[start + tag.len() + 2..];
        let Some(end) = body.find(&format!("</{tag}>")) else {
            break;
        };
        found.push(unescape(body[..end].trim()));
        rest = &body[end..];
    }
    found
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The desktop applications of an AppStream file of `remote`, with the icons of `folder`.
pub fn parse_appstream(xml: &str, remote: &str, folder: &Path) -> Vec<App> {
    let mut apps = Vec::new();
    let mut rest = xml;
    // `<component …>`, not `<components>`.
    while let Some(start) = rest.find("<component ").or_else(|| rest.find("<component>")) {
        let Some(end) = rest[start..].find("</component>") else {
            break;
        };
        let component = &rest[start..start + end];
        rest = &rest[start + end + 12..];
        let head = &component[..component.find('>').unwrap_or(0)];
        if !(head.contains("desktop-application") || head.contains("type=\"desktop\"")) {
            continue;
        }
        let Some(id) = first(component, "id").map(|id| id.trim_end_matches(".desktop").to_owned()) else {
            continue;
        };
        let developer = first(component, "developer_name").or_else(|| {
            let developer = &component[component.find("<developer")?..];
            first(developer, "name")
        });
        let icon = ["128x128", "64x64"]
            .iter()
            .map(|size| folder.join("icons").join(size).join(format!("{id}.png")))
            .find(|icon| icon.is_file());
        apps.push(App {
            name: first(component, "name").unwrap_or_else(|| id.clone()),
            summary: first(component, "summary").unwrap_or_default(),
            developer,
            categories: all(component, "category"),
            keywords: all(component, "keyword"),
            icon,
            remote: remote.to_owned(),
            id,
        });
    }
    apps
}

/// The folders where Flatpak keeps the remotes' AppStream data: the user's and the system's.
fn appstream_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    vec![
        data.join("flatpak/appstream"),
        PathBuf::from("/var/lib/flatpak/appstream"),
    ]
}

/// Every remote's applications (the first remote that offers one wins), by name.
pub fn load_apps() -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for root in appstream_roots() {
        let Ok(remotes) = std::fs::read_dir(&root) else {
            continue;
        };
        for remote in remotes.flatten() {
            let name = remote.file_name().to_string_lossy().into_owned();
            let Ok(arches) = std::fs::read_dir(remote.path()) else {
                continue;
            };
            for arch in arches.flatten() {
                let folder = arch.path().join("active");
                let xml = std::fs::read_to_string(folder.join("appstream.xml"))
                    .ok()
                    .or_else(|| {
                        let output = std::process::Command::new("gzip")
                            .arg("-dc")
                            .arg(folder.join("appstream.xml.gz"))
                            .stderr(std::process::Stdio::null())
                            .output()
                            .ok()?;
                        output
                            .status
                            .success()
                            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
                    });
                for app in xml
                    .map(|xml| parse_appstream(&xml, &name, &folder))
                    .unwrap_or_default()
                {
                    if !apps.iter().any(|known| known.id == app.id) {
                        apps.push(app);
                    }
                }
            }
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// The installed Flatpak applications: their ids and names.
pub fn installed_apps() -> Vec<(String, String)> {
    let Ok(output) = std::process::Command::new("flatpak")
        .args(["list", "--app", "--columns=application,name"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let id = columns.next()?.trim().to_owned();
            let name = columns.next().unwrap_or("").trim().to_owned();
            (!id.is_empty() && id != "Application ID").then_some((id, name))
        })
        .collect()
}

/// Removes an installed application (the user's or the system's installation).
pub fn uninstall(id: &str) -> Result<(), String> {
    let output = std::process::Command::new("flatpak")
        .args(["uninstall", "--noninteractive", "-y", id])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Flatpak could not be run: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("Flatpak refused.")
            .trim_start_matches("error: ")
            .to_owned())
    }
}

/// A kit: applications that are installed together.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Kit {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub description: String,
    pub apps: Vec<String>,
    /// The shelf it is shown on ("game-dev", "design", "mobile").
    #[serde(default)]
    pub shelf: String,
}

/// The kits of the system's data folders (`amityos/store/kits.json`), the first found.
pub fn load_kits() -> Vec<Kit> {
    let folders = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    folders
        .split(':')
        .filter(|folder| !folder.is_empty())
        .find_map(|folder| {
            let text = std::fs::read_to_string(Path::new(folder).join("amityos/store/kits.json")).ok()?;
            serde_json::from_str::<Vec<Kit>>(&text).ok()
        })
        .unwrap_or_default()
}

/// A toolchain: what it is called, the letters on its tile, the system's packages that make
/// it, and what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toolchain {
    pub name: &'static str,
    pub letters: &'static str,
    pub holds: &'static str,
    pub packages: &'static [&'static str],
    pub ink: u32,
    pub tile: u32,
}

pub const TOOLCHAINS: [Toolchain; 4] = [
    Toolchain {
        name: "Rust",
        letters: "Rs",
        holds: "rustc, cargo, rust-analyzer",
        packages: &["rustc", "cargo", "rust-analyzer"],
        ink: 0xFDBA74,
        tile: 0x372632,
    },
    Toolchain {
        name: "Node.js",
        letters: "JS",
        holds: "node, npm",
        packages: &["nodejs", "npm"],
        ink: 0x86EFAC,
        tile: 0x1B3330,
    },
    Toolchain {
        name: "Python",
        letters: "Py",
        holds: "python, pip, venv",
        packages: &["python3", "python3-pip", "python3-venv"],
        ink: 0x93C5FD,
        tile: 0x1E2A4A,
    },
    Toolchain {
        name: "Git",
        letters: "Git",
        holds: "git, lfs, credential helper",
        packages: &["git", "git-lfs"],
        ink: 0xFCA5A5,
        tile: 0x3A1E2E,
    },
];

/// A toolchain's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Unknown,
    Missing,
    Installed,
    /// Installed, and a newer version of one of its packages is offered.
    Outdated,
}

/// Whether a package line of `pkcon` ("git-1:2.43.0-1.amd64 (installed:…)") is of
/// `package`.
fn names(line_package: &str, package: &str) -> bool {
    line_package
        .strip_prefix(package)
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
}

/// Which packages `pkcon resolve` says are installed, and which `pkcon get-updates` says
/// have updates.
pub fn parse_pkcon(resolve: &str, updates: &str, packages: &[&str]) -> (Vec<bool>, bool) {
    let installed = packages
        .iter()
        .map(|package| {
            resolve.lines().any(|line| {
                let mut words = line.split_whitespace();
                words.next() == Some("Installed") && words.next().is_some_and(|word| names(word, package))
            })
        })
        .collect();
    let outdated = updates.lines().any(|line| {
        line.split_whitespace()
            .nth(1)
            .is_some_and(|word| packages.iter().any(|package| names(word, package)))
    });
    (installed, outdated)
}

/// The standing of every toolchain, asked of PackageKit; Unknown without it.
pub fn standings() -> Vec<Standing> {
    let run = |arguments: &[&str]| -> Option<String> {
        let output = std::process::Command::new("pkcon")
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let every: Vec<&str> = TOOLCHAINS
        .iter()
        .flat_map(|toolchain| toolchain.packages.iter().copied())
        .collect();
    let mut arguments = vec!["--plain", "resolve"];
    arguments.extend(&every);
    let Some(resolve) = run(&arguments) else {
        return vec![Standing::Unknown; TOOLCHAINS.len()];
    };
    let updates = run(&["--plain", "get-updates"]).unwrap_or_default();
    TOOLCHAINS
        .iter()
        .map(|toolchain| {
            let (installed, outdated) = parse_pkcon(&resolve, &updates, toolchain.packages);
            // The first package is the toolchain itself; the others come with it.
            match (installed.first().copied().unwrap_or(false), outdated) {
                (false, _) => Standing::Missing,
                (true, true) => Standing::Outdated,
                (true, false) => Standing::Installed,
            }
        })
        .collect()
}

/// Installs or updates a toolchain's packages through PackageKit (an administrator is
/// asked by polkit).
pub fn apply(toolchain: &Toolchain, update: bool) -> Result<(), String> {
    let mut command = std::process::Command::new("pkcon");
    command
        .args(["--plain", "-y", if update { "update" } else { "install" }])
        .args(toolchain.packages)
        .stdin(std::process::Stdio::null());
    let output = command
        .output()
        .map_err(|error| format!("PackageKit could not be run: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let text =
            String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
        Err(text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("PackageKit refused.")
            .trim()
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appstream_gives_the_desktop_applications() {
        let xml = r#"<components origin="flathub">
  <component type="desktop-application"><id>org.example.Engine.desktop</id>
    <name>Engine</name><name xml:lang="de">Motor</name><summary>Make games &amp; levels</summary>
    <developer><name>Example Studio</name></developer>
    <categories><category>Development</category><category>Game</category></categories>
    <keywords><keyword>gamedev</keyword></keywords></component>
  <component type="runtime"><id>org.example.Platform</id><name>Platform</name></component>
  <component type="desktop-application"><id>org.example.Draw</id><name>Draw</name><summary>Vector drawing</summary>
    <developer_name>Draw People</developer_name><categories><category>Graphics</category></categories></component>
</components>"#;
        let apps = parse_appstream(xml, "flathub", Path::new("/nowhere"));
        assert_eq!(apps.len(), 2);
        assert_eq!(
            (
                apps[0].id.as_str(),
                apps[0].name.as_str(),
                apps[0].summary.as_str()
            ),
            ("org.example.Engine", "Engine", "Make games & levels")
        );
        assert_eq!(apps[0].developer.as_deref(), Some("Example Studio"));
        assert_eq!(apps[1].developer.as_deref(), Some("Draw People"));
        assert!(Shelf::GameDev.holds(&apps[0]) && !Shelf::GameDev.holds(&apps[1]));
        assert!(Shelf::Design.holds(&apps[1]));
    }

    #[test]
    fn packagekits_answers_are_read() {
        let resolve = "Installed\trustc-1.75.0+dfsg0ubuntu1-0ubuntu7.amd64 (installed:ubuntu-noble-main)\nAvailable\tcargo-1.75.0+dfsg0ubuntu1-0ubuntu7.amd64 (ubuntu-noble-main)\nInstalled\tgit-1:2.43.0-1ubuntu7.amd64 (installed:ubuntu-noble-main)\nInstalled\tgit-lfs-3.4.1-1.amd64 (installed:ubuntu-noble-main)\n";
        let updates = "Normal\tgit-1:2.43.0-1ubuntu7.2.amd64 (ubuntu-noble-updates)\n";
        assert_eq!(
            parse_pkcon(resolve, updates, &["rustc", "cargo"]),
            (vec![true, false], false)
        );
        // "git" is not "git-lfs", and git has an update.
        assert_eq!(
            parse_pkcon(resolve, updates, &["git", "git-lfs"]),
            (vec![true, true], true)
        );
        assert_eq!(parse_pkcon(resolve, updates, &["nodejs"]), (vec![false], false));
    }
}
