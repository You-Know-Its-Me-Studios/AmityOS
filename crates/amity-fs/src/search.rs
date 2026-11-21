//! Finding files and folders by name in the visible folders of the home directory (the
//! launcher's search).
//!
//! There is no index: every search reads folders, nearest first, and stops at a budget.
//! What applications keep (hidden folders) and what build tools make (build caches) is
//! not searched.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
};

use crate::usage;

/// How many folders deep below the home directory a search goes.
const DEPTH: usize = 6;
/// How many entries a search looks at.
const BUDGET: usize = 40_000;
/// The shortest name part that is searched for.
pub const SHORTEST: usize = 2;

/// The files and folders below the visible folders of `home` whose name contains
/// `query`, whatever the case, nearest to the home directory first; at most `limit`.
/// This reads folders and can take a moment: run it off the interface's thread.
pub fn find_files(home: &Path, query: &str, limit: usize) -> Vec<PathBuf> {
    let wanted = query.trim().to_lowercase();
    let mut found = Vec::new();
    // The root of the file system is nobody's home directory.
    if wanted.chars().count() < SHORTEST || limit == 0 || home.parent().is_none() {
        return found;
    }
    let mut budget = BUDGET;
    let mut folders = VecDeque::from([(home.to_path_buf(), 1usize)]);
    while let Some((folder, depth)) = folders.pop_front() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        // In the order of their names, so that a search gives the same answer twice. No
        // more of a folder is read than the search may still look at: a folder of a
        // million files is not listed whole first.
        let mut entries: Vec<_> = entries.flatten().take(budget).collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if budget == 0 {
                return found;
            }
            budget -= 1;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let path = entry.path();
            // Links are not followed and are not results: what they point to is found
            // where it is.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') || kind.is_symlink() || usage::is_build_cache(&path) {
                continue;
            }
            if name.to_lowercase().contains(&wanted) {
                found.push(path.clone());
                if found.len() >= limit {
                    return found;
                }
            }
            if kind.is_dir() && depth < DEPTH {
                folders.push_back((path, depth + 1));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{file, scratch};

    #[test]
    fn names_are_found_nearest_first_and_only_in_the_users_folders() {
        let home = scratch("search");
        file(home.join("Documents/Report 2026.txt"), 10);
        file(home.join("Documents/old/annual-REPORT.pdf"), 10);
        file(home.join("projects/web/src/report.ts"), 10);
        file(home.join("projects/web/package.json"), 10);
        file(home.join("projects/web/package-lock.json"), 10);
        file(home.join("projects/web/node_modules/reporter/index.js"), 10);
        file(home.join(".config/app/report.conf"), 10);
        file(home.join("reports/summary.txt"), 10);
        std::os::unix::fs::symlink(home.join("Documents"), home.join("report-link")).unwrap();

        let found = find_files(&home, "  rePort ", 10);
        let names: Vec<String> = found
            .iter()
            .map(|path| path.strip_prefix(&home).unwrap().display().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "reports",
                "Documents/Report 2026.txt",
                "Documents/old/annual-REPORT.pdf",
                "projects/web/src/report.ts",
            ]
        );
        assert_eq!(find_files(&home, "report", 2).len(), 2);
        // Too short to search for, nothing asked for, and the root as a home directory.
        assert!(find_files(&home, "r", 10).is_empty());
        assert!(find_files(&home, "report", 0).is_empty());
        assert!(find_files(Path::new("/"), "report", 10).is_empty());
        fs::remove_dir_all(home).unwrap();
    }
}
