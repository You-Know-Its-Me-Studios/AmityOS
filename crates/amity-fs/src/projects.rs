//! The user's projects: folders with a project file, looked for in the visible folders of
//! the home directory (the launcher's "Recent projects").
//!
//! Nothing is remembered between runs: which projects there are, and when each was last
//! used, is read from the file system every time. The work of one search is bounded, so
//! that a home directory with hundreds of projects, or a folder of a million files,
//! cannot hold the launcher up:
//!
//! - folders are looked at level by level, nearest to the home directory first, and no
//!   more than [`FOLDERS`] of them and [`ENTRIES`] entries in all;
//! - every project found gets a first impression of when it was last used from its top
//!   folder alone; only the [`LOOKED_THROUGH`] that look the most recent are looked
//!   through, [`PROJECT_ENTRIES`] entries each;
//! - only the projects that are returned have their files read for a name.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::usage;

/// How many folders below the home directory a project can be: `~/work/client/site`.
const DEPTH: usize = 3;
/// How many folders are asked whether they are a project, in all.
const FOLDERS: usize = 4000;
/// How many of the folders in one folder are asked: a folder with more is a heap of
/// something else, and must not use up what the folders next to it need.
const FOLDERS_IN_ONE: usize = 1000;
/// How many entries of folders are read while looking for projects, in all and in one
/// folder.
const ENTRIES: usize = 200_000;
const ENTRIES_IN_ONE: usize = 20_000;
/// How many entries of one folder are read to see what it is.
const FOLDER_ENTRIES: usize = 512;
/// How many of the projects found are looked through for when they were last used.
const LOOKED_THROUGH: usize = 8;
/// How many entries of one project are looked at for that.
const PROJECT_ENTRIES: usize = 4000;

/// What a project is for, where its files say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectKind {
    Web,
    Game,
    Mobile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// The name its project file gives it, or its folder's name.
    pub name: String,
    pub path: PathBuf,
    pub kind: Option<ProjectKind>,
    /// When something in it was last changed or read, as far as it was looked at; `None`
    /// when it could not be read.
    pub last_used: Option<SystemTime>,
}

/// Files that make a folder a project.
const MARKERS: [&str; 13] = [
    ".git",
    "package.json",
    "Cargo.toml",
    "project.godot",
    "pyproject.toml",
    "go.mod",
    "pubspec.yaml",
    "Package.swift",
    "CMakeLists.txt",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
];

/// Whether one of the first entries of a folder has the extension: an engine's project
/// file stands at the top of a project, among few others.
fn has_extension(directory: &Path, extension: &str) -> bool {
    fs::read_dir(directory).is_ok_and(|entries| {
        entries
            .flatten()
            .take(FOLDER_ENTRIES)
            .any(|entry| entry.path().extension().is_some_and(|found| found == extension))
    })
}

fn is_unity(directory: &Path) -> bool {
    directory.join("ProjectSettings/ProjectVersion.txt").is_file()
}

fn is_project(directory: &Path) -> bool {
    MARKERS.iter().any(|marker| directory.join(marker).exists())
        || is_unity(directory)
        || has_extension(directory, "uproject")
}

/// How much of a project's file is read for its name and kind: more than a real one has.
const PROJECT_FILE_LIMIT: u64 = 1 << 20;

/// Reads a project's own file without that being a use of the project: the file's
/// access time stays as it was. When a project's files were last read is how projects
/// are ordered here, and how Settings > Storage tells which projects are idle; looking
/// for projects must not change it. `None` when there is no such file, when it is not
/// text, or when it is someone else's (only its owner may read a file this way).
fn read_unnoticed(path: &Path) -> Option<String> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};

    use rustix::fs::OFlags;

    // Not waiting, in case the name belongs to a pipe that nobody writes to.
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOATIME | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(PROJECT_FILE_LIMIT).read_to_string(&mut text).ok()?;
    Some(text)
}

/// What a project is for: a game engine's project, a mobile application, or a web
/// project. Other projects have no kind. `package` is the text of its `package.json`,
/// where that could be read.
fn kind_of(directory: &Path, package: Option<&str>) -> Option<ProjectKind> {
    if directory.join("project.godot").is_file()
        || is_unity(directory)
        || has_extension(directory, "uproject")
    {
        return Some(ProjectKind::Game);
    }
    let depends_on = |name: &str| package.is_some_and(|text| text.contains(&format!("\"{name}\"")));
    if directory.join("pubspec.yaml").is_file()
        || (directory.join("android").is_dir() && directory.join("ios").is_dir())
        || directory.join("app/src/main/AndroidManifest.xml").is_file()
        || depends_on("react-native")
        || depends_on("expo")
    {
        return Some(ProjectKind::Mobile);
    }
    directory
        .join("package.json")
        .is_file()
        .then_some(ProjectKind::Web)
}

/// The value of `key = "value"` in a section of a TOML or Godot project file. Enough
/// for the one line that names a project; not a parser of either format.
fn quoted_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            // A comment may follow the header: "[package] # the crate".
            let header = line.find(']').map_or(line, |end| &line[..=end]);
            in_section = header == section;
        } else if in_section {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            if name.trim() == key {
                let value = value.trim();
                // What stands between the quotes; what follows them is a comment.
                let quoted = ['"', '\''].into_iter().find_map(|quote| {
                    let rest = value.strip_prefix(quote)?;
                    Some(&rest[..rest.find(quote)?])
                });
                let value = quoted.unwrap_or_else(|| value.split(['#', ';']).next().unwrap_or("").trim());
                return (!value.is_empty()).then(|| value.to_owned());
            }
        }
    }
    None
}

/// The name a project's own file gives it. `package` is the text of its `package.json`,
/// where that could be read.
fn declared_name(directory: &Path, package: Option<&str>) -> Option<String> {
    let read = |file: &str| read_unnoticed(&directory.join(file));
    if let Some(text) = read("project.godot") {
        if let Some(name) = quoted_value(&text, "[application]", "config/name") {
            return Some(name);
        }
    }
    if let Some(text) = package {
        let name = serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|package| Some(package.get("name")?.as_str()?.trim().to_owned()))
            .filter(|name| !name.is_empty());
        if name.is_some() {
            return name;
        }
    }
    read("Cargo.toml").and_then(|text| quoted_value(&text, "[package]", "name"))
}

fn hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().first() == Some(&b'.'))
}

fn later(newest: &mut Option<SystemTime>, time: std::io::Result<SystemTime>) {
    if let Ok(time) = time {
        if newest.is_none_or(|known| time > known) {
            *newest = Some(time);
        }
    }
}

/// A first impression of when a project was last used, from its top folder alone: when
/// its files were changed or read and its folders changed, build caches aside. The same
/// for what Git keeps directly in `.git`, which it rewrites whenever the repository is
/// used.
fn use_at_the_top(project: &Path) -> Option<SystemTime> {
    let mut newest = None;
    for folder in [project.to_path_buf(), project.join(".git")] {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten().take(FOLDER_ENTRIES) {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_dir() {
                later(&mut newest, metadata.modified());
                later(&mut newest, metadata.accessed());
            } else if !usage::is_build_cache(&entry.path()) {
                later(&mut newest, metadata.modified());
            }
        }
    }
    newest
}

/// The folders of `home` that are projects, with the first impression of when each was
/// last used. Folders are looked at level by level, so that the nearest are found before
/// the work allowed for one search is used up.
fn project_folders(home: &Path) -> Vec<(PathBuf, Option<SystemTime>)> {
    let (mut folders, mut entries_left) = (FOLDERS, ENTRIES);
    let mut found = Vec::new();
    let mut level = vec![home.to_path_buf()];
    for depth in 1..=DEPTH {
        let mut next = Vec::new();
        for directory in &level {
            let Ok(entries) = fs::read_dir(directory) else {
                continue;
            };
            let mut asked_here = 0;
            for entry in entries.flatten().take(ENTRIES_IN_ONE) {
                if entries_left == 0 || folders == 0 {
                    return found;
                }
                if asked_here == FOLDERS_IN_ONE {
                    break;
                }
                entries_left -= 1;
                let path = entry.path();
                // Links are not followed, hidden folders belong to applications, and a
                // build cache holds other people's projects.
                let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                if !is_folder || hidden(&path) || usage::is_build_cache(&path) {
                    continue;
                }
                folders -= 1;
                asked_here += 1;
                if is_project(&path) {
                    let used = use_at_the_top(&path);
                    found.push((path, used));
                } else if depth < DEPTH {
                    next.push(path);
                }
            }
        }
        level = next;
    }
    found
}

/// The newest first; a project that could not be read last. Projects used at the same
/// moment stand in the order of their paths.
fn by_use(a: &(PathBuf, Option<SystemTime>), b: &(PathBuf, Option<SystemTime>)) -> std::cmp::Ordering {
    b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0))
}

/// The `limit` most recently used projects in the visible folders of `home`, the most
/// recently used first. This reads folders and can take a moment: run it off the
/// interface's thread.
pub fn find(home: &Path, limit: usize) -> Vec<Project> {
    // The root of the file system is nobody's home directory.
    if home.parent().is_none() {
        return Vec::new();
    }
    let mut found = project_folders(home);
    found.sort_by(by_use);
    // Those that look the most recent are looked through: a file deep inside may have
    // been used after everything at the top. What is found in the part that is looked at
    // counts even when the project is too large to look through.
    for (path, used) in found.iter_mut().take(LOOKED_THROUGH) {
        let (newest, _all) = usage::newest_use(path, PROJECT_ENTRIES);
        *used = (*used).max(newest);
    }
    found.sort_by(by_use);
    found.truncate(limit);
    // Their files are read last, and unnoticed: when they were used is already known.
    found
        .into_iter()
        .map(|(path, last_used)| {
            let package = read_unnoticed(&path.join("package.json"));
            let name = declared_name(&path, package.as_deref())
                .or_else(|| Some(path.file_name()?.to_string_lossy().into_owned()))
                .unwrap_or_default();
            Project {
                name,
                kind: kind_of(&path, package.as_deref()),
                last_used,
                path,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{age, file, scratch};

    #[test]
    fn projects_are_found_named_and_ordered_by_use() {
        let home = scratch("projects");
        file(home.join("projects/amity-web/package.json"), 0);
        fs::write(
            home.join("projects/amity-web/package.json"),
            r#"{ "name": "amity-web", "dependencies": { "next": "15" } }"#,
        )
        .unwrap();
        file(home.join("projects/amity-web/node_modules/dep/package.json"), 10);
        file(home.join("projects/amity-web/package-lock.json"), 10);
        file(home.join("games/skyline/project.godot"), 0);
        fs::write(
            home.join("games/skyline/project.godot"),
            "config_version=5\n\n[application]\n\nconfig/name=\"skyline-platformer\"\n",
        )
        .unwrap();
        file(home.join("projects/tidy-mobile/package.json"), 0);
        fs::write(
            home.join("projects/tidy-mobile/package.json"),
            r#"{ "dependencies": { "react-native": "0.80" } }"#,
        )
        .unwrap();
        file(home.join("work/client/tool/Cargo.toml"), 0);
        fs::write(
            home.join("work/client/tool/Cargo.toml"),
            "[workspace]\nname = \"not this\"\n\n[package]\nname = \"tool\"\n",
        )
        .unwrap();
        // Not projects: plain folders, what applications keep, and a folder too deep.
        file(home.join("Documents/letter.txt"), 10);
        file(home.join(".vscode/extensions/x/package.json"), 10);
        file(home.join("a/b/c/d/package.json"), 10);
        // A project inside a project is part of it.
        file(home.join("games/skyline/addons/tool/package.json"), 10);
        age(&home.join("games"), 1);
        age(&home.join("projects/tidy-mobile"), 3);
        age(&home.join("work"), 40);

        let found = find(&home, 10);
        let seen: Vec<(&str, Option<ProjectKind>)> = found
            .iter()
            .map(|project| (project.name.as_str(), project.kind))
            .collect();
        assert_eq!(
            seen,
            [
                ("amity-web", Some(ProjectKind::Web)),
                ("skyline-platformer", Some(ProjectKind::Game)),
                ("tidy-mobile", Some(ProjectKind::Mobile)),
                ("tool", None),
            ]
        );
        assert_eq!(found[1].path, home.join("games/skyline"));
        // Only as many as were asked for, the most recently used.
        let two: Vec<String> = find(&home, 2).into_iter().map(|project| project.name).collect();
        assert_eq!(two, ["amity-web", "skyline-platformer"]);
        assert!(find(Path::new("/"), 10).is_empty());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_file_used_deep_inside_a_project_counts() {
        let home = scratch("deep");
        file(home.join("projects/old/Cargo.toml"), 10);
        file(home.join("projects/old/src/a/b/deep.rs"), 10);
        file(home.join("projects/newer/Cargo.toml"), 10);
        age(&home.join("projects/old"), 30);
        age(&home.join("projects/newer"), 5);
        // Nothing at the top of "old" was touched since, but a file deep inside was.
        age(&home.join("projects/old/src/a/b/deep.rs"), 1);
        let found = find(&home, 10);
        let names: Vec<&str> = found.iter().map(|project| project.name.as_str()).collect();
        assert_eq!(names, ["old", "newer"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_folder_of_very_many_others_does_not_hide_the_projects() {
        let home = scratch("many");
        // More folders in one place than the whole search may ask.
        for number in 0..FOLDERS + 50 {
            fs::create_dir_all(home.join(format!("heap/item-{number:05}"))).unwrap();
        }
        file(home.join("projects/site/package.json"), 2);
        // A folder with a name that is not text is still listed, by what can be read of it.
        use std::os::unix::ffi::OsStrExt;
        let odd = home
            .join("projects")
            .join(std::ffi::OsStr::from_bytes(b"caf\xE9"));
        fs::create_dir_all(odd.join(".git")).unwrap();

        // Whichever of the two folders the file system lists first: only a share of the
        // heap is asked, and the projects next to it are found.
        let mut names: Vec<String> = find(&home, 10).into_iter().map(|project| project.name).collect();
        names.sort();
        assert_eq!(names, ["caf\u{FFFD}", "site"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn looking_for_projects_is_not_a_use_of_them() {
        let home = scratch("unnoticed");
        let project_file = |folder: &str, name: &str| home.join("projects").join(folder).join(name);
        for (folder, name, text) in [
            ("web", "package.json", r#"{ "name": "web-shop" }"#),
            ("tool", "Cargo.toml", "[package]\nname = \"tool\"\n"),
            ("game", "project.godot", "[application]\nconfig/name=\"game\"\n"),
        ] {
            file(project_file(folder, name), 0);
            fs::write(project_file(folder, name), text).unwrap();
        }
        age(&home.join("projects/web"), 40);
        age(&home.join("projects/tool"), 3);
        age(&home.join("projects/game"), 10);
        let read_at = |folder: &str, name: &str| {
            fs::metadata(project_file(folder, name))
                .unwrap()
                .accessed()
                .unwrap()
        };
        let before = [
            read_at("web", "package.json"),
            read_at("tool", "Cargo.toml"),
            read_at("game", "project.godot"),
        ];

        // Twice: what the first look reads must not change what the second finds.
        let (first, second) = (find(&home, 10), find(&home, 10));
        let names: Vec<&str> = first.iter().map(|project| project.name.as_str()).collect();
        assert_eq!(names, ["tool", "game", "web-shop"]);
        assert_eq!(first, second);
        assert_eq!(
            before,
            [
                read_at("web", "package.json"),
                read_at("tool", "Cargo.toml"),
                read_at("game", "project.godot"),
            ],
            "the files were read for their names, and that is not on record"
        );
        // Settings > Storage still sees the first project as idle for 40 days.
        let idle = SystemTime::now()
            .duration_since(first[2].last_used.unwrap())
            .unwrap()
            .as_secs()
            / 86_400;
        assert_eq!(idle, 40);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_pipe_with_a_project_file_s_name_is_not_waited_for() {
        let home = scratch("pipe");
        fs::create_dir_all(home.join("projects/odd/.git")).unwrap();
        rustix::fs::mknodat(
            rustix::fs::CWD,
            home.join("projects/odd/package.json"),
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        let found = find(&home, 10);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].kind), ("odd", None));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn names_come_from_the_named_section_only() {
        let cargo = "[dependencies]\nname = \"wrong\"\n[package]\nversion = \"1\"\nname = \"right\"\n";
        assert_eq!(quoted_value(cargo, "[package]", "name").as_deref(), Some("right"));
        assert_eq!(quoted_value(cargo, "[lib]", "name"), None);
        assert_eq!(
            quoted_value("[package]\nname = \"\"\n", "[package]", "name"),
            None
        );
        // Comments after the header and the value, and the other kind of quotes.
        let commented = "[package] # the crate\nname = \"tool\" # its name\n";
        assert_eq!(
            quoted_value(commented, "[package]", "name").as_deref(),
            Some("tool")
        );
        assert_eq!(
            quoted_value("[package]\nname = 'tool'\n", "[package]", "name").as_deref(),
            Some("tool")
        );
        assert_eq!(
            quoted_value(
                "[application]\nconfig/name=\"a # b\"\n",
                "[application]",
                "config/name"
            )
            .as_deref(),
            Some("a # b")
        );
    }
}
