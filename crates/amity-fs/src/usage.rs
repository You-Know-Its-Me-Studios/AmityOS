//! What uses the disk, and what of it can be cleaned up (Settings > Storage).
//!
//! The home directory is sorted into the four groups the design shows:
//!
//! - **Caches:** `~/.cache`, the trash, and build caches inside projects: `node_modules`
//!   of a project with a lock file, and Cargo `target` directories. All of it can be
//!   made again or is already thrown away.
//! - **Apps:** what applications keep: the hidden entries of the home directory
//!   (`~/.config`, `~/.local`, `~/.var`, tool chains such as `~/.cargo`), Flatpak,
//!   `/opt` and `/snap`.
//! - **Projects:** the visible folders of the home directory: the user's own files.
//! - **System:** the rest of the used space.
//!
//! Only caches are ever offered for cleaning, and build caches are looked for in the
//! visible folders only: a `node_modules` directory below `~/.vscode` is part of an
//! application, not something to delete.

use std::{
    ffi::OsStr,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{disk_usage, trash};

/// Build caches are offered for cleaning when their project was not used this long.
pub const IDLE_DAYS: u64 = 30;

/// How many entries of a project are looked at to tell whether it is in use.
const IDLE_BUDGET: usize = 20_000;
/// How many folders deep they are looked for.
const IDLE_DEPTH: usize = 8;

/// Size of the file system at `path` and the space a user can still fill, in bytes.
pub fn capacity(path: &Path) -> (u64, u64) {
    rustix::fs::statvfs(path)
        .map(|stat| (stat.f_blocks * stat.f_frsize, stat.f_bavail * stat.f_frsize))
        .unwrap_or((0, 0))
}

/// The used space by group, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub total: u64,
    pub free: u64,
    pub system: u64,
    pub apps: u64,
    pub projects: u64,
    pub caches: u64,
}

impl Breakdown {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CacheKind {
    NodeModules,
    RustTarget,
}

/// A directory inside a project that a build tool makes again when needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildCache {
    pub path: PathBuf,
    pub kind: CacheKind,
    pub bytes: u64,
    /// Days since its project was last used.
    pub idle_days: u64,
}

/// What a row of "Largest folders" stands for, and so what "Clean up" does with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderKind {
    /// Build caches of one kind: deleted.
    BuildCaches(Vec<PathBuf>),
    /// `~/.cache`: its content is deleted.
    AppCaches(PathBuf),
    /// The trash: emptied.
    Trash(PathBuf),
    /// The user's downloads: shown, not deleted.
    Downloads(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub title: String,
    /// Where it is, as shown: `~/projects/*/node_modules`.
    pub location: String,
    pub bytes: u64,
    pub kind: FolderKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub breakdown: Breakdown,
    pub build_caches: Vec<BuildCache>,
    /// The largest folders that can be cleaned up, largest first.
    pub folders: Vec<Folder>,
}

impl Scan {
    /// Build caches of projects that were not used for [`IDLE_DAYS`]: what the page
    /// offers to free in one step.
    pub fn idle_caches(&self) -> Vec<&BuildCache> {
        self.build_caches
            .iter()
            .filter(|cache| cache.idle_days >= IDLE_DAYS)
            .collect()
    }
}

fn hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().first() == Some(&b'.')
}

/// Which kind of build cache a directory is, if it is one. The name is not enough: what
/// the cache is made again from has to be next to it.
///
/// - `node_modules` needs `package.json` and a lock file. An unpacked application has
///   the first but not the second, and could not get its modules back.
/// - `target` needs to say that it is a cache (`CACHEDIR.TAG`, which Cargo writes), or
///   a `Cargo.toml`.
fn cache_kind(path: &Path) -> Option<CacheKind> {
    const LOCK_FILES: [&str; 6] = [
        "package-lock.json",
        "npm-shrinkwrap.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "bun.lock",
        "bun.lockb",
    ];
    let name = path.file_name()?.to_str()?;
    let project = path.parent()?;
    let beside = |files: &[&str]| files.iter().any(|file| project.join(file).is_file());
    match name {
        "node_modules" => {
            (beside(&["package.json"]) && beside(&LOCK_FILES)).then_some(CacheKind::NodeModules)
        }
        "target" => {
            (path.join("CACHEDIR.TAG").is_file() || beside(&["Cargo.toml"])).then_some(CacheKind::RustTarget)
        }
        _ => None,
    }
}

/// Whether a directory is a build cache by its name and what is next to it.
pub fn is_build_cache(path: &Path) -> bool {
    cache_kind(path).is_some()
}

/// The newest change or reading found in a project while looking at no more than
/// `budget` of its entries, build caches aside, and whether that was all of the project.
/// For putting projects in order, where a part of the answer is better than none; what
/// may be deleted is decided by [`idle_days`], which takes an unfinished look as "used
/// today".
pub fn newest_use(project: &Path, mut budget: usize) -> (Option<SystemTime>, bool) {
    let mut newest = None;
    let all = last_use(project, 0, &mut budget, &mut newest);
    (newest, all)
}

/// Whether `path` is a build cache that a scan of `home` could have found: below
/// visible folders of `home` only, reached without a link, and still what its name says.
fn is_build_cache_of(path: &Path, home: &Path) -> bool {
    // Never with the root of the file system as the home directory: everything is
    // inside that.
    if home.parent().is_none() {
        return false;
    }
    let Ok(inside) = path.strip_prefix(home) else {
        return false;
    };
    let mut parts: Vec<Component> = inside.components().collect();
    // The cache itself is the last part; what leads to it may not be hidden.
    parts.pop();
    let visible = !parts.is_empty()
        && parts
            .iter()
            .all(|part| matches!(part, Component::Normal(name) if !hidden(name)));
    // What leads to it are folders of the home directory, not links out of it.
    let (Some(project), Some(inside_project), Ok(real_home)) =
        (path.parent(), inside.parent(), fs::canonicalize(home))
    else {
        return false;
    };
    let reached_directly = fs::canonicalize(project).is_ok_and(|real| real == real_home.join(inside_project));
    visible && reached_directly && !path.is_symlink() && cache_kind(path).is_some()
}

/// Days since a project was last used: since the newest change of one of its files or
/// folders, or reading of one of its files, build caches aside. A project that is too
/// large or too deep to look through, or that cannot be read, counts as used today.
///
/// Reading is known only where the file system records it (not when it is mounted with
/// `noatime`); there, a project that is only run and never changed looks unused.
fn idle_days(project: &Path, now: SystemTime) -> u64 {
    let (mut budget, mut newest) = (IDLE_BUDGET, None);
    if !last_use(project, 0, &mut budget, &mut newest) {
        return 0;
    }
    match newest {
        Some(time) => now.duration_since(time).unwrap_or(Duration::ZERO).as_secs() / 86_400,
        None => 0,
    }
}

fn later(newest: &mut Option<SystemTime>, time: io::Result<SystemTime>) {
    if let Ok(time) = time {
        if newest.is_none_or(|known| time > known) {
            *newest = Some(time);
        }
    }
}

/// Puts the newest use of anything below `dir` into `newest`. False when not everything
/// could be looked at.
fn last_use(dir: &Path, depth: usize, budget: &mut usize, newest: &mut Option<SystemTime>) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    // Git rewrites files directly in `.git` whenever a repository is used; its store of
    // objects below that is not looked through.
    let is_git = dir.file_name() == Some(OsStr::new(".git"));
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let Ok(metadata) = entry.metadata() else {
            return false;
        };
        if !metadata.is_dir() {
            later(newest, metadata.modified());
            later(newest, metadata.accessed());
        } else if cache_kind(&entry.path()).is_none() {
            later(newest, metadata.modified());
            if is_git {
                continue;
            }
            if depth >= IDLE_DEPTH || !last_use(&entry.path(), depth + 1, budget, newest) {
                return false;
            }
        }
    }
    true
}

struct Walk<'a> {
    home: &'a Path,
    trash: &'a Path,
    device: u64,
    now: SystemTime,
    projects: u64,
    apps: u64,
    app_caches: u64,
    trash_bytes: u64,
    build_caches: Vec<BuildCache>,
}

impl Walk<'_> {
    /// The home directory itself. Its hidden entries are what applications keep
    /// (settings, data, tool chains): they are measured whole, and nothing in them is
    /// offered for cleaning, whatever it is called.
    fn home(&mut self) {
        let Ok(entries) = fs::read_dir(self.home) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.dev() != self.device {
                continue;
            }
            let child = entry.path();
            let is_hidden = hidden(&entry.file_name());
            if !metadata.is_dir() {
                let bytes = metadata.blocks() * 512;
                if is_hidden {
                    self.apps += bytes;
                } else {
                    self.projects += bytes;
                }
            } else if child == self.home.join(".cache") {
                self.app_caches += disk_usage(&child);
            } else if is_hidden {
                let mut bytes = disk_usage(&child);
                // The trash is counted with the caches.
                if self.trash.starts_with(&child) {
                    let trash = disk_usage(self.trash);
                    self.trash_bytes += trash;
                    bytes = bytes.saturating_sub(trash);
                }
                self.apps += bytes;
            } else {
                self.projects += metadata.blocks() * 512;
                self.visible(&child);
            }
        }
    }

    /// A visible folder of the home directory and everything below it.
    fn visible(&mut self, path: &Path) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.dev() != self.device {
                continue;
            }
            let child = entry.path();
            if !metadata.is_dir() {
                self.projects += metadata.blocks() * 512;
            } else if child == self.trash {
                self.trash_bytes += disk_usage(&child);
            } else if let Some(kind) = cache_kind(&child) {
                self.build_caches.push(BuildCache {
                    bytes: disk_usage(&child),
                    idle_days: idle_days(path, self.now),
                    path: child,
                    kind,
                });
            } else if hidden(&entry.file_name()) {
                // `.git`, an editor's settings, a virtual environment: the user's, and
                // kept whole.
                self.projects += disk_usage(&child);
            } else {
                self.projects += metadata.blocks() * 512;
                self.visible(&child);
            }
        }
    }
}

/// `path` with the home directory written as `~`.
pub fn tilde(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Where build caches named `name` are, as one pattern: the common parent of their
/// projects, a star for the project, and the name.
fn pattern(paths: &[PathBuf], name: &str, home: &Path) -> String {
    let projects: Vec<&Path> = paths.iter().filter_map(|path| path.parent()).collect();
    let Some(first) = projects.first().and_then(|project| project.parent()) else {
        return name.to_owned();
    };
    if projects.len() > 1 && projects.iter().all(|project| project.parent() == Some(first)) {
        format!("{}/*/{name}", tilde(first, home))
    } else if projects.len() == 1 {
        format!("{}/{name}", tilde(projects[0], home))
    } else {
        format!("~/**/{name}")
    }
}

/// Measures the disk and the home directory, with the trash where the session keeps it.
/// This reads every directory below `home` and can take a while: run it off the
/// interface's thread.
pub fn scan(home: &Path, now: SystemTime) -> Scan {
    scan_with(home, &trash::home_trash(home), now)
}

/// [`scan`] with the trash directory given. Nothing is measured when `home` is the root
/// of the file system: that is not a home directory.
pub fn scan_with(home: &Path, trash: &Path, now: SystemTime) -> Scan {
    if home.parent().is_none() {
        return Scan::default();
    }
    let (total, free) = capacity(home);
    let device = fs::metadata(home).map(|metadata| metadata.dev()).unwrap_or(0);
    let on_this_disk = |path: &Path| fs::metadata(path).is_ok_and(|metadata| metadata.dev() == device);
    let mut walk = Walk {
        home,
        trash,
        device,
        now,
        projects: 0,
        apps: 0,
        app_caches: 0,
        trash_bytes: 0,
        build_caches: Vec::new(),
    };
    walk.home();
    // A trash that is kept outside the home directory.
    if !trash.starts_with(home) && on_this_disk(trash) {
        walk.trash_bytes += disk_usage(trash);
    }
    // Applications installed for every user, where they are on this disk. One of these
    // may be a link to where they really are.
    let mut system_apps = 0;
    for path in ["/var/lib/flatpak", "/opt", "/snap"] {
        if let Ok(real) = fs::canonicalize(path) {
            if on_this_disk(&real) {
                system_apps += disk_usage(&real);
            }
        }
    }
    let build_bytes: u64 = walk.build_caches.iter().map(|cache| cache.bytes).sum();
    let apps = walk.apps + system_apps;
    let caches = walk.app_caches + walk.trash_bytes + build_bytes;
    let used = total.saturating_sub(free);
    let breakdown = Breakdown {
        total,
        free,
        apps,
        projects: walk.projects,
        caches,
        system: used.saturating_sub(apps + walk.projects + caches),
    };

    let mut folders = Vec::new();
    for (kind, title, name) in [
        (CacheKind::NodeModules, "node_modules caches", "node_modules"),
        (CacheKind::RustTarget, "Rust build output", "target"),
    ] {
        let of_kind: Vec<&BuildCache> = walk
            .build_caches
            .iter()
            .filter(|cache| cache.kind == kind)
            .collect();
        let paths: Vec<PathBuf> = of_kind.iter().map(|cache| cache.path.clone()).collect();
        if !paths.is_empty() {
            folders.push(Folder {
                title: title.to_owned(),
                location: pattern(&paths, name, home),
                bytes: of_kind.iter().map(|cache| cache.bytes).sum(),
                kind: FolderKind::BuildCaches(paths),
            });
        }
    }
    let downloads = home.join("Downloads");
    folders.push(Folder {
        title: "Downloads".to_owned(),
        location: tilde(&downloads, home),
        bytes: disk_usage(&downloads),
        kind: FolderKind::Downloads(downloads),
    });
    folders.push(Folder {
        title: "App caches".to_owned(),
        location: "~/.cache".to_owned(),
        bytes: walk.app_caches,
        kind: FolderKind::AppCaches(home.join(".cache")),
    });
    folders.push(Folder {
        title: "Trash".to_owned(),
        location: tilde(trash, home),
        bytes: walk.trash_bytes,
        kind: FolderKind::Trash(trash.to_path_buf()),
    });
    folders.retain(|folder| folder.bytes > 0);
    folders.sort_by(|a, b| b.bytes.cmp(&a.bytes));

    walk.build_caches.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    Scan {
        breakdown,
        build_caches: walk.build_caches,
        folders,
    }
}

/// Deletes build caches. Every path is looked at again now: it is deleted only if it
/// still is a build cache that a scan of `home` could have found and, with `idle_for`,
/// only if its project has not been used for that many days. Anything else is refused.
/// Returns the bytes freed and what was not deleted, with the reason.
pub fn delete_build_caches(
    paths: &[PathBuf],
    home: &Path,
    idle_for: Option<u64>,
    now: SystemTime,
) -> (u64, Vec<(PathBuf, io::Error)>) {
    let refuse = |reason: &str| io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned());
    let mut freed = 0;
    let mut failures = Vec::new();
    for path in paths {
        if !is_build_cache_of(path, home) {
            failures.push((path.clone(), refuse("not a build cache in the home directory")));
            continue;
        }
        let in_use =
            idle_for.is_some_and(|days| path.parent().is_none_or(|project| idle_days(project, now) < days));
        if in_use {
            failures.push((path.clone(), refuse("its project was used since it was measured")));
            continue;
        }
        let bytes = disk_usage(path);
        match fs::remove_dir_all(path) {
            Ok(()) => freed += bytes,
            Err(error) => failures.push((path.clone(), error)),
        }
    }
    (freed, failures)
}

/// Deletes what is inside a directory, keeping the directory. A link to a directory is
/// refused. Returns the bytes freed and how many entries could not be deleted.
pub fn empty_directory(path: &Path) -> io::Result<(u64, usize)> {
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a link, not a directory",
        ));
    }
    let (mut freed, mut failed) = (0, 0);
    for entry in fs::read_dir(path)? {
        let Ok(entry) = entry else {
            failed += 1;
            continue;
        };
        let child = entry.path();
        let bytes = disk_usage(&child);
        let removed = if child.is_dir() && !child.is_symlink() {
            fs::remove_dir_all(&child)
        } else {
            fs::remove_file(&child)
        };
        match removed {
            Ok(()) => freed += bytes,
            Err(_) => failed += 1,
        }
    }
    Ok((freed, failed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{age, file, scratch};

    /// A home directory with projects, things that only look like caches, and what
    /// applications keep.
    fn home(name: &str) -> PathBuf {
        let home = scratch(name);
        // A web project that was left alone for 45 days, and a Rust project in use.
        file(home.join("projects/web/package.json"), 100);
        file(home.join("projects/web/package-lock.json"), 100);
        file(home.join("projects/web/src/index.js"), 1_000);
        file(home.join("projects/web/node_modules/big/index.js"), 300_000);
        age(&home.join("projects/web"), 45);
        file(home.join("projects/tool/Cargo.toml"), 100);
        file(home.join("projects/tool/src/main.rs"), 2_000);
        file(home.join("projects/tool/target/debug/tool"), 200_000);
        // Directories that are only called like caches.
        file(home.join("projects/shooting/target/notes.txt"), 50_000);
        file(home.join("stuff/node_modules/loose.js"), 40_000);
        // An unpacked application: modules that nothing could install again.
        file(home.join("projects/unpacked/package.json"), 100);
        file(home.join("projects/unpacked/node_modules/x.js"), 70_000);
        // What applications keep, some of it under the names of caches.
        file(home.join(".vscode/extensions/x/package.json"), 100);
        file(home.join(".vscode/extensions/x/package-lock.json"), 100);
        file(
            home.join(".vscode/extensions/x/node_modules/dep/index.js"),
            120_000,
        );
        file(home.join(".gradle/caches/big.bin"), 90_000);
        file(home.join(".cache/thumbnails/a.png"), 80_000);
        file(home.join(".local/share/Trash/files/gone.txt"), 30_000);
        file(home.join("Downloads/setup.bin"), 150_000);
        file(home.join("Documents/letter.txt"), 10_000);
        home
    }

    #[test]
    fn a_home_directory_is_sorted_into_groups() {
        let home = home("groups");
        let now = SystemTime::now();
        let scan = scan_with(&home, &home.join(".local/share/Trash"), now);

        let found: Vec<(PathBuf, CacheKind, u64)> = scan
            .build_caches
            .iter()
            .map(|cache| (cache.path.clone(), cache.kind, cache.idle_days))
            .collect();
        assert_eq!(
            found,
            [
                (home.join("projects/web/node_modules"), CacheKind::NodeModules, 45),
                (home.join("projects/tool/target"), CacheKind::RustTarget, 0),
            ]
        );
        // Only the idle project's cache is offered in one step.
        let idle: Vec<&Path> = scan
            .idle_caches()
            .iter()
            .map(|cache| cache.path.as_path())
            .collect();
        assert_eq!(idle, [home.join("projects/web/node_modules")]);

        let breakdown = scan.breakdown;
        // Caches: the two build caches, ~/.cache and the trash.
        assert!((610_000..820_000).contains(&breakdown.caches), "{breakdown:?}");
        // What applications keep is theirs, whatever it is called.
        assert!(breakdown.apps >= 120_000 + 90_000, "{breakdown:?}");
        // The user's files, with the directories that only look like caches.
        assert!(
            breakdown.projects >= 50_000 + 40_000 + 70_000 + 150_000 + 10_000,
            "{breakdown:?}"
        );
        assert!(breakdown.total > 0 && breakdown.used() <= breakdown.total);
        assert_eq!(
            breakdown.used(),
            breakdown.system + breakdown.apps + breakdown.projects + breakdown.caches
        );

        let titles: Vec<&str> = scan.folders.iter().map(|folder| folder.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "node_modules caches",
                "Rust build output",
                "Downloads",
                "App caches",
                "Trash"
            ]
        );
        assert_eq!(scan.folders[0].location, "~/projects/web/node_modules");
        assert_eq!(scan.folders[4].location, "~/.local/share/Trash");
        // The root of the file system is nobody's home directory.
        assert_eq!(
            scan_with(Path::new("/"), &home.join("Trash"), now),
            Scan::default()
        );
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_project_counts_as_idle_only_when_nothing_in_it_was_used() {
        let root = scratch("idle");
        // Asked at the moment of each check: the projects are aged as they are made.
        let idle_days = |project: &Path| idle_days(project, SystemTime::now());
        let project = |name: &str| {
            let project = root.join(name);
            file(project.join("package.json"), 10);
            file(project.join("package-lock.json"), 10);
            file(project.join("src/deep/file.ts"), 10);
            file(project.join(".git/index"), 10);
            file(project.join(".git/objects/aa/object"), 10);
            file(project.join("node_modules/dep.js"), 10);
            age(&project, 45);
            project
        };

        assert_eq!(idle_days(&project("untouched")), 45);

        // Edited in place, deep inside: no folder's time changes, the file's does.
        let edited = project("edited");
        fs::write(edited.join("src/deep/file.ts"), "changed").unwrap();
        assert_eq!(idle_days(&edited), 0);

        // Only read, as a program that is run is.
        let read = project("read");
        let times = fs::FileTimes::new().set_accessed(SystemTime::now());
        fs::File::open(read.join("package.json"))
            .unwrap()
            .set_times(times)
            .unwrap();
        assert_eq!(idle_days(&read), 0);

        // Used through Git only.
        let committed = project("committed");
        fs::write(committed.join(".git/index"), "changed").unwrap();
        assert_eq!(idle_days(&committed), 0);

        // What happens inside the build cache does not count, nor in Git's objects.
        let built = project("built");
        fs::write(built.join("node_modules/dep.js"), "changed").unwrap();
        fs::write(built.join(".git/objects/aa/object"), "changed").unwrap();
        assert_eq!(idle_days(&built), 45);

        // Too much to look through counts as in use.
        let (mut budget, mut newest) = (3, None);
        assert!(!last_use(&project("large"), 0, &mut budget, &mut newest));
        assert_eq!(idle_days(&root.join("missing")), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_build_caches_of_the_users_projects_are_deleted() {
        let home = home("delete");
        let now = SystemTime::now();
        let outside = scratch("delete-outside");
        for file_name in ["package.json", "package-lock.json", "node_modules/x"] {
            file(outside.join(file_name), 10);
        }
        // A link called like a cache, and a link to a project somewhere else.
        file(home.join("projects/linked/package.json"), 10);
        file(home.join("projects/linked/package-lock.json"), 10);
        std::os::unix::fs::symlink(home.join("Documents"), home.join("projects/linked/node_modules"))
            .unwrap();
        std::os::unix::fs::symlink(&outside, home.join("projects/elsewhere")).unwrap();

        let refused = [
            home.join("Documents"),
            home.join("projects"),
            home.join("projects/shooting/target"),
            home.join("stuff/node_modules"),
            home.join("projects/unpacked/node_modules"),
            home.join(".vscode/extensions/x/node_modules"),
            home.join(".gradle"),
            home.join("projects/linked/node_modules"),
            home.join("projects/elsewhere/node_modules"),
            home.join("projects/web/../../Documents"),
            outside.join("node_modules"),
            home.clone(),
        ];
        let mut paths = vec![
            home.join("projects/web/node_modules"),
            home.join("projects/tool/target"),
        ];
        paths.extend(refused.iter().cloned());

        // With the root as "home", nothing is a build cache of it.
        let (freed, failures) = delete_build_caches(&paths, Path::new("/"), None, now);
        assert_eq!((freed, failures.len()), (0, paths.len()));
        // Asked for idle projects only, the project in use keeps its cache.
        let (freed, failures) = delete_build_caches(&paths, &home, Some(IDLE_DAYS), now);
        assert!(freed >= 300_000);
        assert_eq!(failures.len(), refused.len() + 1);
        assert!(!home.join("projects/web/node_modules").exists());
        assert!(home.join("projects/tool/target/debug/tool").exists());
        // Asked outright, it goes too; everything else stays.
        let (freed, failures) = delete_build_caches(&paths[1..], &home, None, now);
        assert!(freed >= 200_000);
        assert_eq!(failures.len(), refused.len());
        assert!(!home.join("projects/tool/target").exists());
        for path in &refused {
            assert!(path.exists(), "{path:?} was deleted");
        }
        assert!(home.join("Documents/letter.txt").exists());
        assert!(home
            .join(".vscode/extensions/x/node_modules/dep/index.js")
            .exists());
        assert!(home.join("projects/unpacked/node_modules/x.js").exists());
        assert!(outside.join("node_modules/x").exists());
        fs::remove_dir_all(home).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn emptying_keeps_the_directory_and_refuses_a_link() {
        let dir = scratch("empty");
        file(dir.join("cache/a/b"), 70_000);
        file(dir.join("cache/c"), 30_000);
        std::os::unix::fs::symlink(dir.join("cache"), dir.join("link")).unwrap();

        assert!(empty_directory(&dir.join("link")).is_err());
        assert!(dir.join("cache/c").exists());
        let (freed, failed) = empty_directory(&dir.join("cache")).unwrap();
        assert!(freed >= 100_000 && failed == 0);
        assert!(dir.join("cache").is_dir());
        assert_eq!(fs::read_dir(dir.join("cache")).unwrap().count(), 0);
        assert!(empty_directory(&dir.join("missing")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn locations_are_written_as_patterns() {
        let home = Path::new("/home/u");
        let two = [
            home.join("projects/a/node_modules"),
            home.join("projects/b/node_modules"),
        ];
        assert_eq!(pattern(&two, "node_modules", home), "~/projects/*/node_modules");
        let apart = [
            home.join("projects/a/node_modules"),
            home.join("games/b/node_modules"),
        ];
        assert_eq!(pattern(&apart, "node_modules", home), "~/**/node_modules");
        assert_eq!(tilde(home, home), "~");
        assert_eq!(tilde(Path::new("/opt/x"), home), "/opt/x");
    }
}
