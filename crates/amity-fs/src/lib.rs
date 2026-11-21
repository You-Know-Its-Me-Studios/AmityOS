//! File-system work shared by AmityOS components.
//!
//! - [`usage`]: how much space is used and by what, and what can be cleaned up
//!   (Settings > Storage).
//! - [`trash`]: the freedesktop.org trash of the home directory.
//! - [`projects`]: the user's projects and when they were last used (the launcher).

pub mod projects;
pub mod search;
pub mod trash;
pub mod usage;

use std::{fs, os::unix::fs::MetadataExt, path::Path};

/// The space a file or directory tree takes on disk, in bytes: allocated blocks, not
/// apparent sizes. Symbolic links are not followed, other file systems are not entered,
/// and a file with several hard links is counted once per link.
pub fn disk_usage(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    usage_on_device(path, &metadata, metadata.dev())
}

fn usage_on_device(path: &Path, metadata: &fs::Metadata, device: u64) -> u64 {
    let own = metadata.blocks() * 512;
    if !metadata.is_dir() || metadata.dev() != device {
        return if metadata.dev() == device { own } else { 0 };
    }
    let Ok(entries) = fs::read_dir(path) else {
        return own;
    };
    own + entries
        .flatten()
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            Some(usage_on_device(&entry.path(), &metadata, device))
        })
        .sum::<u64>()
}

/// A size as drives are sold: decimal units, at most one decimal ("412 GB", "2.5 TB").
pub fn size_label(bytes: u64) -> String {
    const UNITS: [(&str, f64); 5] = [("B", 1.0), ("KB", 1e3), ("MB", 1e6), ("GB", 1e9), ("TB", 1e12)];
    // The largest unit there is at least one of, or the next when rounding would say
    // "1000".
    let mut unit = UNITS
        .iter()
        .rposition(|(_, size)| bytes as f64 >= *size)
        .unwrap_or(0);
    if unit + 1 < UNITS.len() && (bytes as f64 / UNITS[unit].1).round() >= 1000.0 {
        unit += 1;
    }
    let (name, size) = UNITS[unit];
    let tenths = (bytes as f64 / size * 10.0).round() / 10.0;
    if unit == 0 || tenths >= 10.0 || tenths.fract() == 0.0 {
        format!("{} {name}", tenths.round() as u64)
    } else {
        format!("{tenths:.1} {name}")
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::{
        fs,
        path::{Path, PathBuf},
        time::{Duration, SystemTime},
    };

    /// A fresh directory for one test.
    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amity-fs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Sets the times of everything below `root`, and of `root` itself, `days` back: as
    /// if nothing there had been changed or read since.
    pub fn age(root: &Path, days: u64) {
        let then = SystemTime::now() - Duration::from_secs(days * 86_400);
        if root.is_dir() {
            for entry in fs::read_dir(root).unwrap().flatten() {
                age(&entry.path(), days);
            }
        }
        let times = fs::FileTimes::new().set_accessed(then).set_modified(then);
        fs::File::open(root).unwrap().set_times(times).unwrap();
    }

    /// Writes a file of `bytes` bytes, creating its directory.
    pub fn file(path: PathBuf, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_labelled_in_decimal_units() {
        assert_eq!(size_label(1_000_204_886_016), "1 TB");
        assert_eq!(size_label(2_500_000_000_000), "2.5 TB");
        assert_eq!(size_label(412_000_000_000), "412 GB");
        assert_eq!(size_label(46_300_000_000), "46 GB");
        assert_eq!(size_label(8_200_000_000), "8.2 GB");
        assert_eq!(size_label(999_000_000), "999 MB");
        // Rounding never says "1000" of a unit.
        assert_eq!(size_label(999_600_000), "1 GB");
        assert_eq!(size_label(999_960), "1 MB");
        assert_eq!(size_label(1_950_000_000), "2 GB");
        assert_eq!(size_label(9_940_000_000), "9.9 GB");
        assert_eq!(size_label(9_960_000_000), "10 GB");
        assert_eq!(size_label(999), "999 B");
        assert_eq!(size_label(1_500), "1.5 KB");
        assert_eq!(size_label(12), "12 B");
        assert_eq!(size_label(0), "0 B");
    }

    #[test]
    fn disk_usage_adds_up_a_tree_and_ignores_links() {
        let root = testing::scratch("usage");
        testing::file(root.join("a/one"), 100_000);
        testing::file(root.join("a/b/two"), 200_000);
        std::os::unix::fs::symlink(root.join("a"), root.join("link")).unwrap();
        let total = disk_usage(&root);
        // Allocated blocks: at least the content, and not twice through the link.
        assert!((300_000..600_000).contains(&total), "{total}");
        assert_eq!(disk_usage(&root.join("missing")), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
