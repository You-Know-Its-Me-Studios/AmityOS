//! Finding the image file of an application's icon.
//!
//! A desktop entry names its icon either by path or by name. A name is looked up in the
//! icon themes below the XDG data directories, largest size first, then in `pixmaps`.
//! This covers what applications install for themselves (the `hicolor` theme); theme
//! inheritance and per-size selection of a user-chosen theme are not implemented.

use std::path::{Path, PathBuf};

/// Theme directories searched, in order.
const THEMES: [&str; 2] = ["hicolor", "Adwaita"];
/// Size directories searched, best first: vector, then large bitmaps.
const SIZES: [&str; 9] = [
    "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "24x24",
];
const EXTENSIONS: [&str; 2] = ["svg", "png"];

/// The directories that can hold `icons/` and `pixmaps/`, most specific first.
pub fn data_dirs(home: Option<&Path>, data_home: Option<&str>, data_dirs: Option<&str>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match (data_home.filter(|value| !value.is_empty()), home) {
        (Some(data_home), _) => dirs.push(PathBuf::from(data_home)),
        (None, Some(home)) => dirs.push(home.join(".local/share")),
        (None, None) => {}
    }
    if let Some(home) = home {
        dirs.push(home.join(".local/share/flatpak/exports/share"));
    }
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    let system = data_dirs
        .filter(|value| !value.is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    dirs.extend(
        system
            .split(':')
            .filter(|part| !part.is_empty())
            .map(PathBuf::from),
    );
    dirs.dedup();
    dirs
}

/// The image file for the icon `name` of a desktop entry, if one is installed.
pub fn find_icon_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let as_path = Path::new(name);
    if as_path.is_absolute() {
        return as_path.is_file().then(|| as_path.to_path_buf());
    }
    // A name is a file name without directories; anything else is not looked up.
    if name.contains('/') || name.contains("..") {
        return None;
    }
    for dir in dirs {
        for theme in THEMES {
            for size in SIZES {
                for extension in EXTENSIONS {
                    let candidate = dir.join(format!("icons/{theme}/{size}/apps/{name}.{extension}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    for dir in dirs {
        for extension in EXTENSIONS {
            let candidate = dir.join(format!("pixmaps/{name}.{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// [`find_icon_in`] with the directories of the current process environment.
pub fn find_icon(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var("XDG_DATA_HOME").ok();
    let system = std::env::var("XDG_DATA_DIRS").ok();
    find_icon_in(
        name,
        &data_dirs(home.as_deref(), data_home.as_deref(), system.as_deref()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amity-icons-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn the_largest_theme_icon_wins_over_pixmaps() {
        let root = scratch("order");
        touch(&root.join("pixmaps/tool.png"));
        touch(&root.join("icons/hicolor/48x48/apps/tool.png"));
        touch(&root.join("icons/hicolor/256x256/apps/tool.png"));
        let found = find_icon_in("tool", &[root.clone()]).unwrap();
        assert!(found.ends_with("icons/hicolor/256x256/apps/tool.png"));
        touch(&root.join("icons/hicolor/scalable/apps/tool.svg"));
        let found = find_icon_in("tool", &[root.clone()]).unwrap();
        assert!(found.ends_with("icons/hicolor/scalable/apps/tool.svg"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pixmaps_are_the_fallback_and_earlier_directories_win() {
        let (first, second) = (scratch("first"), scratch("second"));
        touch(&second.join("pixmaps/tool.png"));
        assert!(find_icon_in("tool", &[first.clone(), second.clone()])
            .unwrap()
            .starts_with(&second));
        touch(&first.join("pixmaps/tool.svg"));
        assert!(find_icon_in("tool", &[first.clone(), second.clone()])
            .unwrap()
            .starts_with(&first));
        fs::remove_dir_all(first).unwrap();
        fs::remove_dir_all(second).unwrap();
    }

    #[test]
    fn paths_and_odd_names() {
        let root = scratch("paths");
        let file = root.join("custom.png");
        touch(&file);
        assert_eq!(find_icon_in(file.to_str().unwrap(), &[]), Some(file.clone()));
        assert_eq!(find_icon_in("/no/such/icon.png", &[root.clone()]), None);
        assert_eq!(find_icon_in("", &[root.clone()]), None);
        assert_eq!(find_icon_in("../custom", &[root.clone()]), None);
        assert_eq!(find_icon_in("missing", &[root.clone()]), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn data_directories_follow_the_environment() {
        let dirs = data_dirs(Some(Path::new("/home/u")), None, None);
        assert_eq!(dirs[0], PathBuf::from("/home/u/.local/share"));
        assert!(dirs.contains(&PathBuf::from("/usr/share")));
        let dirs = data_dirs(Some(Path::new("/home/u")), Some("/d"), Some("/a:/b"));
        assert_eq!(dirs[0], PathBuf::from("/d"));
        assert_eq!(
            &dirs[dirs.len() - 2..],
            [PathBuf::from("/a"), PathBuf::from("/b")]
        );
    }
}
