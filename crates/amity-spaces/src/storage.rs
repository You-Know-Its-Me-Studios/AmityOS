//! A Space's folder, its quota and its usage (decision 0011).
//!
//! On btrfs a Space's folder is a subvolume, which a user may create without privileges.
//! Its quota is a btrfs qgroup limit on that subvolume: the file system then refuses a
//! write that would pass it. Enabling quotas and setting a limit need `CAP_SYS_ADMIN`, so
//! in a session they are done by a privileged Spaces service, which is not built yet;
//! until then, and on file systems other than btrfs, a quota is kept and shown as not
//! enforced, with the reason. Usage is measured by walking the folder, which needs no
//! privileges; on btrfs with quotas the service can read it from the qgroup instead.

use std::{
    collections::HashSet,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use crate::{places::SpacePlaces, Tool};

/// Space kept free on the volume beyond what a Space may use (docs/specs/spaces.md §3).
pub const HEADROOM: u64 = 8 * MIB;
pub const MIB: u64 = 1 << 20;

/// The file system that holds a folder, and the space free on it for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Its kind as `stat` names it: `btrfs`, `ext2/ext3` (ext4 too), `xfs`, `tmpfs`, …
    pub kind: String,
    /// Bytes the user may still write.
    pub free: u64,
}

impl Volume {
    pub fn is_btrfs(&self) -> bool {
        self.kind == "btrfs"
    }
}

/// The volume of `folder`: `stat --file-system --format='%T %a %S'`.
pub fn volume(tool: &dyn Tool, folder: &Path) -> Result<Volume, String> {
    let path = folder.display().to_string();
    let said = tool.run("stat", &["--file-system", "--format=%T %a %S", &path])?;
    parse_volume(&said).ok_or_else(|| format!("stat said something unexpected about {path}: {}", said.trim()))
}

/// Reads `<kind> <free blocks> <block size>`.
pub fn parse_volume(said: &str) -> Option<Volume> {
    let mut words = said.split_whitespace();
    let kind = words.next()?.to_owned();
    let blocks: u64 = words.next()?.parse().ok()?;
    let size: u64 = words.next()?.parse().ok()?;
    Some(Volume {
        kind,
        free: blocks.saturating_mul(size),
    })
}

/// What a Space may still write: the smaller of what its quota leaves (no limit with a
/// quota of 0) and what the volume has beyond its headroom, each at least 0.
pub fn available(quota: u64, used: u64, free: u64) -> u64 {
    let volume = free.saturating_sub(HEADROOM);
    if quota == 0 {
        volume
    } else {
        volume.min(quota.saturating_sub(used))
    }
}

/// A quota typed in whole MiB, in bytes; 0 is no limit.
pub fn quota_from_mib(text: &str) -> Result<u64, &'static str> {
    const WRONG: &str = "Quota must be a whole number of MiB; zero means no Space limit.";
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WRONG);
    }
    text.parse::<u64>()
        .ok()
        .and_then(|mib| mib.checked_mul(MIB))
        .ok_or(WRONG)
}

/// Bytes as `<whole>.<two digits> MiB`, cut rather than rounded.
pub fn format_mib(bytes: u64) -> String {
    let hundredths = u128::from(bytes) * 100 / u128::from(MIB);
    format!("{}.{:02} MiB", hundredths / 100, hundredths % 100)
}

/// How a Space's folder was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Made {
    /// A btrfs subvolume, which can carry a quota.
    Subvolume,
    /// An ordinary folder: on another file system, or where btrfs refused (the reason).
    Folder(String),
    /// It was there already; missing folders inside it were made.
    Existing,
}

/// Makes the folders of a Space. Its own folder becomes a btrfs subvolume where the
/// Spaces' folder is on btrfs. Making it twice changes nothing.
pub fn make(tool: &dyn Tool, space: &SpacePlaces) -> Result<Made, String> {
    let made = if space.folder.is_dir() {
        Made::Existing
    } else {
        let parent = space.folder.parent().ok_or("a Space's folder has no parent")?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        let volume = volume(tool, parent)?;
        let path = space.folder.display().to_string();
        if !volume.is_btrfs() {
            make_folder(&space.folder)?;
            Made::Folder(format!("the folder is on {}, not btrfs", volume.kind))
        } else if space.confined {
            match tool.run("btrfs", &["subvolume", "create", &path]) {
                Ok(_) => Made::Subvolume,
                Err(why) => {
                    make_folder(&space.folder)?;
                    Made::Folder(why)
                }
            }
        } else {
            // Personal's files are the user's home; its folder holds only records.
            make_folder(&space.folder)?;
            Made::Folder("Personal is your own home folder".to_owned())
        }
    };
    for folder in space.folders() {
        fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    Ok(made)
}

/// Makes the links of a Space's shares: `Shared/<alias>` in its home, each to the folder
/// it shares. Links of shares that are gone are removed; nothing else there is touched.
pub fn link_shares<'a>(
    space: &SpacePlaces,
    shares: impl IntoIterator<Item = &'a crate::Share>,
) -> Result<(), String> {
    if !space.confined {
        return Ok(());
    }
    let folder = space.shared();
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let wanted: Vec<&crate::Share> = shares.into_iter().collect();
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_link = fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink());
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_link && !wanted.iter().any(|share| share.alias == name) {
                let _ = fs::remove_file(&path);
            }
        }
    }
    for share in wanted {
        let link = folder.join(&share.alias);
        if fs::read_link(&link).ok().as_deref() == Some(share.source.as_path()) {
            continue;
        }
        if fs::symlink_metadata(&link).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            let _ = fs::remove_file(&link);
        }
        std::os::unix::fs::symlink(&share.source, &link)
            .map_err(|error| format!("{}: {error}", link.display()))?;
    }
    Ok(())
}

fn make_folder(folder: &Path) -> Result<(), String> {
    fs::create_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))
}

/// Whether a quota holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enforcement {
    /// The file system refuses writes past it.
    Enforced,
    /// No limit was asked for.
    NoLimit,
    /// It is kept and shown, but nothing stops writes past it: why.
    NotEnforced(String),
}

/// The command that sets a subvolume's limit; `none` removes it. It needs `CAP_SYS_ADMIN`.
pub fn limit_command(folder: &Path, quota: u64) -> Vec<String> {
    let limit = if quota == 0 {
        "none".to_owned()
    } else {
        quota.to_string()
    };
    vec![
        "btrfs".into(),
        "qgroup".into(),
        "limit".into(),
        limit,
        folder.display().to_string(),
    ]
}

/// Sets the limit of a Space's subvolume. `made` says whether it is one. Run without the
/// privilege, btrfs refuses and the reason is returned.
pub fn enforce(tool: &dyn Tool, space: &SpacePlaces, quota: u64, subvolume: bool) -> Enforcement {
    if !space.confined {
        return if quota == 0 {
            Enforcement::NoLimit
        } else {
            Enforcement::NotEnforced("Personal is your own home folder, not a Space volume".to_owned())
        };
    }
    if !subvolume {
        return if quota == 0 {
            Enforcement::NoLimit
        } else {
            Enforcement::NotEnforced("the Space's folder is not a btrfs subvolume".to_owned())
        };
    }
    let command = limit_command(&space.folder, quota);
    let arguments: Vec<&str> = command[1..].iter().map(String::as_str).collect();
    match tool.run(&command[0], &arguments) {
        Ok(_) if quota == 0 => Enforcement::NoLimit,
        Ok(_) => Enforcement::Enforced,
        Err(why) if quota == 0 => {
            // Nothing to enforce; the old limit may still be set.
            Enforcement::NotEnforced(format!("the old limit could not be removed: {why}"))
        }
        Err(why) => Enforcement::NotEnforced(why),
    }
}

/// Whether `folder` is the top of a btrfs subvolume: its inode is 256 there.
pub fn is_subvolume(folder: &Path) -> bool {
    fs::metadata(folder).is_ok_and(|metadata| metadata.is_dir() && metadata.ino() == 256)
}

/// A subvolume's quota group as `btrfs qgroup show --raw -re -f <folder>` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qgroup {
    pub id: String,
    /// Bytes its files take, counting what it shares with snapshots.
    pub referenced: u64,
    /// Bytes only it holds.
    pub exclusive: u64,
    pub max_referenced: Option<u64>,
    pub max_exclusive: Option<u64>,
}

/// Reads the table of `btrfs qgroup show --raw -re`. Lines that are not a quota group
/// (the heading, the rule, notes) are passed over.
pub fn parse_qgroups(said: &str) -> Vec<Qgroup> {
    let limit = |word: &str| match word {
        "none" => Some(None),
        _ => word.parse().ok().map(Some),
    };
    said.lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [id, referenced, exclusive, max_referenced, max_exclusive, ..] = words[..] else {
                return None;
            };
            if !id.contains('/') || !id.split('/').all(|part| part.parse::<u64>().is_ok()) {
                return None;
            }
            Some(Qgroup {
                id: id.to_owned(),
                referenced: referenced.parse().ok()?,
                exclusive: exclusive.parse().ok()?,
                max_referenced: limit(max_referenced)?,
                max_exclusive: limit(max_exclusive)?,
            })
        })
        .collect()
}

/// What the files in `folder` take on disk, in bytes: the blocks of every file, folder
/// and link, each file once however many hard links it has. Links are not followed (a
/// shared folder counts against the Space it belongs to), and `except` (the Spaces' own
/// folder, inside Personal's home) is left out. Files that vanish or cannot be read
/// while it walks are passed over and counted in `unreadable`.
pub fn measure(folder: &Path, except: Option<&Path>) -> io::Result<Usage> {
    let top = fs::symlink_metadata(folder)?;
    let mut usage = Usage {
        bytes: top.blocks() * 512,
        files: 0,
        unreadable: 0,
    };
    let mut seen = HashSet::new();
    let mut pending: Vec<PathBuf> = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            usage.unreadable += 1;
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                usage.unreadable += 1;
                continue;
            };
            let path = entry.path();
            if except.is_some_and(|except| path == except) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                usage.unreadable += 1;
                continue;
            };
            if metadata.nlink() > 1 && !metadata.is_dir() && !seen.insert((metadata.dev(), metadata.ino())) {
                continue;
            }
            usage.bytes = usage.bytes.saturating_add(metadata.blocks() * 512);
            usage.files += 1;
            // Another file system mounted inside (a removable disk) is not the Space's.
            if metadata.is_dir() && metadata.dev() == top.dev() {
                pending.push(path);
            }
        }
    }
    Ok(usage)
}

/// What [`measure`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    pub files: u64,
    pub unreadable: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        testing::{scratch, Fake},
        Places,
    };

    #[test]
    fn what_a_space_may_still_write() {
        // Q8: quota 1 MiB, 3,584 bytes used; the volume has 20 MiB, then 8.5 MiB, then 7 MiB.
        assert_eq!(available(MIB, 3584, 20 * MIB), 1_044_992);
        assert_eq!(available(MIB, 3584, 8 * MIB + MIB / 2), 524_288);
        assert_eq!(available(MIB, 3584, 7 * MIB), 0);
        // No quota: only the volume counts. Past the quota: nothing.
        assert_eq!(available(0, 5 * MIB, 20 * MIB), 12 * MIB);
        assert_eq!(available(MIB, 2 * MIB, 20 * MIB), 0);
        assert_eq!(available(u64::MAX, 0, u64::MAX), u64::MAX - HEADROOM);
    }

    #[test]
    fn quotas_are_typed_in_whole_mib() {
        assert_eq!(quota_from_mib("0"), Ok(0));
        assert_eq!(quota_from_mib(" 512 "), Ok(512 * MIB));
        for wrong in ["", "-1", "1.5", "1e3", "ten", "+4", &u64::MAX.to_string()] {
            assert!(quota_from_mib(wrong).is_err(), "{wrong:?}");
        }
        assert_eq!(format_mib(0), "0.00 MiB");
        assert_eq!(format_mib(MIB + MIB / 2), "1.50 MiB");
        // Cut, not rounded.
        assert_eq!(format_mib(2 * MIB - 1), "1.99 MiB");
    }

    #[test]
    fn the_volume_is_read_from_stat() {
        assert_eq!(
            parse_volume("btrfs 2621440 4096\n"),
            Some(Volume {
                kind: "btrfs".into(),
                free: 2_621_440 * 4096
            })
        );
        assert_eq!(parse_volume("ext2/ext3 10 1024").unwrap().kind, "ext2/ext3");
        assert_eq!(parse_volume("btrfs many 4096"), None);
        let fake = Fake::new(&[("stat", Ok("xfs 5 4096\n"))]);
        assert_eq!(volume(&fake, Path::new("/srv")).unwrap().free, 20480);
        assert_eq!(fake.asked(), ["stat --file-system --format=%T %a %S /srv"]);
    }

    #[test]
    fn a_space_on_btrfs_is_a_subvolume() {
        let home = scratch("storage-btrfs");
        let places = Places::new(home.clone(), home.join("spaces"));
        let work = places.space(2);
        // The fake makes the folder as btrfs would.
        struct Btrfs(Fake);
        impl Tool for Btrfs {
            fn run(&self, program: &str, arguments: &[&str]) -> Result<String, String> {
                if program == "btrfs" {
                    fs::create_dir(arguments[2]).unwrap();
                }
                self.0.run(program, arguments)
            }
        }
        let tool = Btrfs(Fake::new(&[("stat", Ok("btrfs 100 4096"))]));
        assert_eq!(make(&tool, &work), Ok(Made::Subvolume));
        assert_eq!(
            tool.0.asked()[1],
            format!("btrfs subvolume create {}", work.folder.display())
        );
        for folder in work.folders() {
            assert!(folder.is_dir(), "{}", folder.display());
        }
        // Again: nothing more is asked.
        assert_eq!(make(&tool, &work), Ok(Made::Existing));
        assert_eq!(tool.0.asked().len(), 2);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_space_elsewhere_is_a_folder_and_says_why() {
        let home = scratch("storage-ext4");
        let places = Places::new(home.clone(), home.join("spaces"));
        let fake = Fake::new(&[("stat", Ok("ext2/ext3 100 4096"))]);
        assert_eq!(
            make(&fake, &places.space(3)),
            Ok(Made::Folder("the folder is on ext2/ext3, not btrfs".into()))
        );
        assert!(places.space(3).home.is_dir());
        // btrfs that refuses (an old kernel, a read-only snapshot): an ordinary folder.
        let refusing = Fake::new(&[
            ("stat", Ok("btrfs 100 4096")),
            ("btrfs", Err("Permission denied")),
        ]);
        assert_eq!(
            make(&refusing, &places.space(4)),
            Ok(Made::Folder("Permission denied".into()))
        );
        // Personal's files stay in the home.
        let btrfs = Fake::new(&[("stat", Ok("btrfs 100 4096"))]);
        assert!(matches!(make(&btrfs, &places.space(1)), Ok(Made::Folder(_))));
        assert!(places.space(1).records.is_dir());
        assert!(!btrfs.asked().iter().any(|asked| asked.starts_with("btrfs")));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_quota_is_a_qgroup_limit_and_says_when_it_does_not_hold() {
        let places = Places::new("/home/ada".into(), "/home/ada/.local/share/amityos/spaces".into());
        let work = places.space(2);
        assert_eq!(
            limit_command(&work.folder, 5 * MIB),
            [
                "btrfs",
                "qgroup",
                "limit",
                "5242880",
                "/home/ada/.local/share/amityos/spaces/2"
            ]
        );
        assert_eq!(limit_command(&work.folder, 0)[3], "none");
        let allowed = Fake::new(&[]);
        assert_eq!(enforce(&allowed, &work, MIB, true), Enforcement::Enforced);
        assert_eq!(enforce(&allowed, &work, 0, true), Enforcement::NoLimit);
        let refused = Fake::new(&[(
            "qgroup limit",
            Err("ERROR: unable to limit requested quota group: Operation not permitted"),
        )]);
        assert_eq!(
            enforce(&refused, &work, MIB, true),
            Enforcement::NotEnforced(
                "ERROR: unable to limit requested quota group: Operation not permitted".into()
            )
        );
        let unasked = Fake::new(&[]);
        assert!(matches!(
            enforce(&unasked, &work, MIB, false),
            Enforcement::NotEnforced(_)
        ));
        assert!(matches!(
            enforce(&unasked, &places.space(1), MIB, true),
            Enforcement::NotEnforced(_)
        ));
        assert_eq!(enforce(&unasked, &places.space(1), 0, true), Enforcement::NoLimit);
        assert!(unasked.asked().is_empty());
    }

    #[test]
    fn quota_groups_are_read_from_btrfs() {
        let said = "\
qgroupid         rfer         excl     max_rfer     max_excl
--------         ----         ----     --------     --------
0/5          16384        16384         none         none
0/257      1069056      1069056      5242880         none
1/100            0            0         none         none
WARNING: qgroup data inconsistent, rescan recommended
";
        let groups = parse_qgroups(said);
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups[1],
            Qgroup {
                id: "0/257".into(),
                referenced: 1_069_056,
                exclusive: 1_069_056,
                max_referenced: Some(5_242_880),
                max_exclusive: None,
            }
        );
        assert!(parse_qgroups("").is_empty());
    }

    #[test]
    fn usage_counts_each_file_once_and_follows_no_link() {
        let folder = scratch("measure");
        let empty = measure(&folder, None).unwrap();
        fs::write(folder.join("a"), vec![7u8; 100_000]).unwrap();
        fs::hard_link(folder.join("a"), folder.join("b")).unwrap();
        fs::create_dir_all(folder.join("deep/er")).unwrap();
        fs::write(folder.join("deep/er/c"), vec![7u8; 50_000]).unwrap();
        let outside = scratch("measure-outside");
        fs::write(outside.join("big"), vec![7u8; 1_000_000]).unwrap();
        std::os::unix::fs::symlink(&outside, folder.join("Shared")).unwrap();
        let usage = measure(&folder, None).unwrap();
        // a (once), deep, deep/er, deep/er/c, the link.
        assert_eq!(usage.files, 5);
        assert!(usage.bytes >= empty.bytes + 150_000, "{usage:?}");
        assert!(usage.bytes < empty.bytes + 1_000_000, "{usage:?}");
        // A folder left out is not counted.
        let without = measure(&folder, Some(&folder.join("deep"))).unwrap();
        assert_eq!(without.files, 2);
        assert!(measure(&folder.join("missing"), None).is_err());
        let _ = fs::remove_dir_all(&folder);
        let _ = fs::remove_dir_all(&outside);
    }
}
