//! What uses the disk, and what of it can be cleaned up (Settings > Storage).
//!
//! One walk over the home directory sorts everything into the four groups the design
//! shows:
//!
//! - **Caches:** `~/.cache`, the trash, and build caches inside projects
//!   (`node_modules`, Cargo `target` directories and the like). All of it can be made
//!   again or is already thrown away.
//! - **Apps:** Flatpak applications and their data, `/opt` and `/snap`.
//! - **Projects:** everything else in the home directory: the user's own files.
//! - **System:** the rest of the used space.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{disk_usage, trash};

/// Build caches are offered for cleaning when their project was not touched this long.
pub const IDLE_DAYS: u64 = 30;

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
    Other,
}

/// A directory inside a project that a build tool makes again when needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildCache {
    pub path: PathBuf,
    pub kind: CacheKind,
    pub bytes: u64,
    /// Days since anything else in its project changed.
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
    /// Build caches of projects that were not touched for [`IDLE_DAYS`]: what the page
    /// offers to free in one step.
    pub fn idle_caches(&self) -> Vec<&BuildCache> {
        self.build_caches
            .iter()
            .filter(|cache| cache.idle_days >= IDLE_DAYS)
            .collect()
    }
}

/// Which kind of build cache a directory is, if it is one.
fn cache_kind(path: &Path) -> Option<CacheKind> {
    let name = path.file_name()?.to_str()?;
    match name {
        "node_modules" => Some(CacheKind::NodeModules),
        // A Cargo target directory says so itself, or sits next to a manifest.
        "target" => (path.join("CACHEDIR.TAG").is_file()
            || path
                .parent()
                .is_some_and(|project| project.join("Cargo.toml").is_file()))
        .then_some(CacheKind::RustTarget),
        "__pycache__" | ".gradle" | ".next" | ".turbo" | ".parcel-cache" | ".pytest_cache"
        | ".mypy_cache" => Some(CacheKind::Other),
        _ => None,
    }
}

/// Days since the newest change among a project's entries, its build caches aside.
fn idle_days(project: &Path, now: SystemTime) -> u64 {
    let newest = fs::read_dir(project)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| cache_kind(&entry.path()).is_none())
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .max();
    match newest {
        Some(time) => now.duration_since(time).unwrap_or(Duration::ZERO).as_secs() / 86_400,
        None => 0,
    }
}

struct Walk<'a> {
    home: &'a Path,
    device: u64,
    now: SystemTime,
    trash: PathBuf,
    projects: u64,
    apps: u64,
    app_caches: u64,
    trash_bytes: u64,
    build_caches: Vec<BuildCache>,
}

impl Walk<'_> {
    fn directory(&mut self, path: &Path) {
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
                continue;
            }
            if child == self.home.join(".cache") {
                self.app_caches += disk_usage(&child);
            } else if child == self.trash {
                self.trash_bytes += disk_usage(&child);
            } else if child == self.home.join(".var/app") || child == self.home.join(".local/share/flatpak") {
                self.apps += disk_usage(&child);
            } else if let Some(kind) = cache_kind(&child) {
                let bytes = disk_usage(&child);
                let idle_days = idle_days(path, self.now);
                self.build_caches.push(BuildCache {
                    path: child,
                    kind,
                    bytes,
                    idle_days,
                });
            } else {
                self.projects += metadata.blocks() * 512;
                self.directory(&child);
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

/// Measures the disk and the home directory. This reads every directory below `home`
/// and can take a while: run it off the interface's thread.
pub fn scan(home: &Path, now: SystemTime) -> Scan {
    let (total, free) = capacity(home);
    let device = fs::metadata(home).map(|metadata| metadata.dev()).unwrap_or(0);
    let trash = trash::home_trash(home);
    let mut walk = Walk {
        home,
        device,
        now,
        trash: trash.clone(),
        projects: 0,
        apps: 0,
        app_caches: 0,
        trash_bytes: 0,
        build_caches: Vec::new(),
    };
    walk.directory(home);
    let system_apps: u64 = ["/var/lib/flatpak", "/opt", "/snap"]
        .iter()
        .map(|path| disk_usage(Path::new(path)))
        .sum();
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
        (CacheKind::Other, "Other build caches", "*"),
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
        location: tilde(&trash, home),
        bytes: walk.trash_bytes,
        kind: FolderKind::Trash(trash),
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

/// Deletes build caches. A path is deleted only if it still is a build cache inside
/// `home`; anything else is refused. Returns the bytes freed and what went wrong.
pub fn delete_build_caches(paths: &[PathBuf], home: &Path) -> (u64, Vec<(PathBuf, io::Error)>) {
    let mut freed = 0;
    let mut failures = Vec::new();
    for path in paths {
        if !path.starts_with(home) || cache_kind(path).is_none() || path.is_symlink() {
            failures.push((
                path.clone(),
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a build cache in the home directory",
                ),
            ));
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

/// Deletes what is inside a directory, keeping the directory. Returns the bytes freed.
pub fn empty_directory(path: &Path) -> io::Result<u64> {
    let mut freed = 0;
    for entry in fs::read_dir(path)?.flatten() {
        let child = entry.path();
        let bytes = disk_usage(&child);
        let removed = if child.is_dir() && !child.is_symlink() {
            fs::remove_dir_all(&child)
        } else {
            fs::remove_file(&child)
        };
        if removed.is_ok() {
            freed += bytes;
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{file, scratch};

    fn age(path: &Path, days: u64, now: SystemTime) {
        let then = now - Duration::from_secs(days * 86_400);
        fs::File::open(path).unwrap().set_modified(then).unwrap();
    }

    fn home(name: &str, now: SystemTime) -> PathBuf {
        let home = scratch(name);
        // An idle web project and a Rust project that was worked on today.
        file(home.join("projects/web/package.json"), 100);
        file(home.join("projects/web/node_modules/big/index.js"), 300_000);
        file(home.join("projects/tool/Cargo.toml"), 100);
        file(home.join("projects/tool/src/main.rs"), 2_000);
        file(home.join("projects/tool/target/debug/tool"), 200_000);
        // A directory that is only called "target".
        file(home.join("projects/shooting/target/notes.txt"), 50_000);
        file(home.join(".cache/thumbnails/a.png"), 80_000);
        file(home.join("Downloads/setup.bin"), 150_000);
        file(home.join("Documents/letter.txt"), 10_000);
        for path in ["projects/web/package.json", "projects/web"] {
            age(&home.join(path), 45, now);
        }
        home
    }

    #[test]
    fn a_home_directory_is_sorted_into_groups() {
        let now = SystemTime::now();
        let home = home("groups", now);
        let scan = scan(&home, now);

        let kinds: Vec<(CacheKind, u64)> = scan.build_caches.iter().map(|c| (c.kind, c.idle_days)).collect();
        assert_eq!(kinds, [(CacheKind::NodeModules, 45), (CacheKind::RustTarget, 0)]);
        // Only the idle project's cache is offered in one step.
        let idle: Vec<&Path> = scan
            .idle_caches()
            .iter()
            .map(|cache| cache.path.as_path())
            .collect();
        assert_eq!(idle, [home.join("projects/web/node_modules")]);

        let breakdown = scan.breakdown;
        // Caches: node_modules, target and ~/.cache; the lookalike directory is a project file.
        assert!((580_000..800_000).contains(&breakdown.caches), "{breakdown:?}");
        assert!(breakdown.projects >= 50_000 + 150_000 + 10_000, "{breakdown:?}");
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
                "App caches"
            ]
        );
        assert_eq!(scan.folders[0].location, "~/projects/web/node_modules");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn only_build_caches_inside_home_are_deleted() {
        let now = SystemTime::now();
        let home = home("delete", now);
        let outside = scratch("delete-outside");
        file(outside.join("node_modules/x"), 10);
        let (freed, failures) = delete_build_caches(
            &[
                home.join("projects/web/node_modules"),
                home.join("Documents"),
                home.join("projects/shooting/target"),
                outside.join("node_modules"),
            ],
            &home,
        );
        assert!(freed >= 300_000);
        assert_eq!(failures.len(), 3);
        assert!(!home.join("projects/web/node_modules").exists());
        assert!(home.join("Documents/letter.txt").exists());
        assert!(home.join("projects/shooting/target/notes.txt").exists());
        assert!(outside.join("node_modules/x").exists());
        fs::remove_dir_all(home).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn emptying_keeps_the_directory() {
        let dir = scratch("empty");
        file(dir.join("a/b"), 70_000);
        file(dir.join("c"), 30_000);
        assert!(empty_directory(&dir).unwrap() >= 100_000);
        assert!(dir.is_dir());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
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
