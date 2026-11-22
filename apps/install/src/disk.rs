//! The disks the installer offers and how it lays one out (decision 0010): the computer's
//! whole disks from `lsblk`, without the one AmityOS runs from and those too small or in
//! use; the image's partition definitions filled in; systemd-repart run on the disk.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

/// The smallest disk offered.
pub const SMALLEST: u64 = 32 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub size: u64,
    pub fstype: Option<String>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub path: String,
    pub size: u64,
    pub model: String,
    pub removable: bool,
    pub parts: Vec<Part>,
    /// Why it is not offered, if it is not.
    pub refused: Option<String>,
}

#[derive(Deserialize)]
struct Listing {
    blockdevices: Vec<Node>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
    model: Option<String>,
    ro: Option<bool>,
    rm: Option<bool>,
    fstype: Option<String>,
    label: Option<String>,
    partlabel: Option<String>,
    mountpoints: Vec<Option<String>>,
    children: Vec<Node>,
}

fn in_use(node: &Node) -> bool {
    node.mountpoints.iter().flatten().any(|point| !point.is_empty()) || node.children.iter().any(in_use)
}

/// The disks of an `lsblk -J -b -o PATH,TYPE,SIZE,MODEL,RO,RM,FSTYPE,LABEL,PARTLABEL,MOUNTPOINTS`
/// listing, each with why it is not offered.
pub fn parse(json: &str) -> Vec<Disk> {
    let Ok(listing) = serde_json::from_str::<Listing>(json) else {
        return Vec::new();
    };
    listing
        .blockdevices
        .into_iter()
        .filter(|node| {
            node.kind == "disk"
                && !node.path.starts_with("/dev/loop")
                && !node.path.starts_with("/dev/zram")
                && !node.path.starts_with("/dev/sr")
        })
        .map(|node| {
            let size = node.size.unwrap_or(0);
            let refused = if in_use(&node) {
                Some("AmityOS is running from it, or it is in use".to_owned())
            } else if node.ro.unwrap_or(false) {
                Some("it cannot be written".to_owned())
            } else if size < SMALLEST {
                Some("it is smaller than 32 GB".to_owned())
            } else {
                None
            };
            Disk {
                path: node.path.clone(),
                size,
                model: node
                    .model
                    .clone()
                    .map(|model| model.trim().to_owned())
                    .filter(|model| !model.is_empty())
                    .unwrap_or_else(|| "Disk".to_owned()),
                removable: node.rm.unwrap_or(false),
                parts: node
                    .children
                    .iter()
                    .filter(|child| child.kind == "part")
                    .map(|child| Part {
                        name: child.path.clone(),
                        size: child.size.unwrap_or(0),
                        fstype: child.fstype.clone(),
                        label: child.label.clone().or_else(|| child.partlabel.clone()),
                    })
                    .collect(),
                refused,
            }
        })
        .collect()
}

/// The computer's disks.
pub fn disks() -> Vec<Disk> {
    let output = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "PATH,TYPE,SIZE,MODEL,RO,RM,FSTYPE,LABEL,PARTLABEL,MOUNTPOINTS",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    output
        .map(|output| parse(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default()
}

/// "500 GB" (decimal, as disks are sold).
pub fn size_words(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1000.0 {
        format!("{:.1} TB", gb / 1000.0)
    } else {
        format!("{gb:.0} GB")
    }
}

/// What the user chose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub disk: String,
    pub locale: Option<String>,
    pub layout: Option<String>,
    /// "off", "key-file" (with a passphrase) or "tpm2".
    pub encrypt: String,
}

/// The image's definitions, or the ones a check names.
pub fn definitions_source() -> PathBuf {
    std::env::var_os("AMITY_INSTALL_DEFINITIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/lib/amityos/install.repart.d"))
}

/// The boot partition AmityOS started from: the one systemd-boot names
/// (`LoaderDevicePartUUID`).
pub fn boot_partition() -> Option<String> {
    let folder = Path::new("/sys/firmware/efi/efivars");
    let entry = std::fs::read_dir(folder).ok()?.flatten().find(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with("LoaderDevicePartUUID-")
    })?;
    let bytes = std::fs::read(entry.path()).ok()?;
    // Four bytes of attributes, then UTF-16.
    let words: Vec<u16> = bytes
        .get(4..)?
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|word| *word != 0)
        .collect();
    let uuid = String::from_utf16(&words).ok()?.to_lowercase();
    Some(format!("/dev/disk/by-partuuid/{uuid}"))
}

/// The partition type of an x86-64 /usr partition.
const USR_X86_64: &str = "8484680c-9521-48c6-9c11-b0720656f69e";

/// Whether AmityOS runs from its USB stick: the disk it started from has one /usr
/// partition (an installed disk has two, slots A and B).
pub fn running_live() -> bool {
    let Some(esp) = boot_partition().and_then(|path| std::fs::canonicalize(path).ok()) else {
        return false;
    };
    let parent = Command::new("lsblk")
        .args(["-no", "PKNAME"])
        .arg(&esp)
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .lines()
                .next()
                .unwrap_or("")
                .to_owned()
        });
    let Some(disk) = parent.filter(|disk| !disk.is_empty()) else {
        return false;
    };
    let types = Command::new("lsblk")
        .args(["-no", "PARTTYPE"])
        .arg(format!("/dev/{disk}"))
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).to_lowercase())
        .unwrap_or_default();
    types.lines().filter(|line| line.trim() == USR_X86_64).count() == 1
}

/// Copies the definitions to `into`, filled in for `choice`, with the settings folder
/// (`locale.conf`, `vconsole.conf`) made at `settings`.
pub fn prepare(
    source: &Path,
    into: &Path,
    settings: &Path,
    choice: &Choice,
    esp: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(settings).map_err(|error| error.to_string())?;
    let mut locale = String::new();
    if let Some(value) = &choice.locale {
        locale.push_str(&format!("LANG={value}\n"));
    }
    std::fs::write(settings.join("locale.conf"), locale).map_err(|error| error.to_string())?;
    let keyboard = choice
        .layout
        .as_ref()
        .map(|layout| format!("KEYMAP={layout}\nXKBLAYOUT={layout}\n"))
        .unwrap_or_default();
    std::fs::write(settings.join("vconsole.conf"), keyboard).map_err(|error| error.to_string())?;
    let encrypt = match choice.encrypt.as_str() {
        "key-file" | "tpm2" => choice.encrypt.as_str(),
        _ => "off",
    };
    let mut count = 0;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(source)
        .map_err(|error| format!("{}: {error}", source.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "conf"))
        .collect();
    entries.sort();
    for path in entries {
        let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let filled = text
            .replace("@ESP@", esp)
            .replace("@ENCRYPT@", encrypt)
            .replace("@SETTINGS@", &settings.display().to_string());
        std::fs::write(into.join(path.file_name().unwrap_or_default()), filled)
            .map_err(|error| error.to_string())?;
        count += 1;
    }
    if count == 0 {
        return Err(format!("{} has no partition definitions", source.display()));
    }
    Ok(())
}

/// The systemd-repart command that lays out `disk`.
pub fn repart_command(disk: &str, definitions: &Path, key_file: Option<&Path>, tpm2: bool) -> Vec<String> {
    let mut line = vec![
        "systemd-repart".to_owned(),
        "--empty=force".to_owned(),
        "--dry-run=no".to_owned(),
        format!("--definitions={}", definitions.display()),
    ];
    if let Some(key) = key_file {
        line.push(format!("--key-file={}", key.display()));
    }
    if tpm2 {
        line.push("--tpm2-device=auto".to_owned());
        line.push("--tpm2-pcrs=7".to_owned());
    }
    line.push(disk.to_owned());
    line
}

/// Whether `disk` may be laid out now: one of the offered disks.
pub fn check_disk(disk: &str, all: &[Disk]) -> Result<(), String> {
    match all.iter().find(|known| known.path == disk) {
        None => Err(format!("{disk} is not one of this computer's disks")),
        Some(Disk {
            refused: Some(why), ..
        }) => Err(format!("{disk} cannot be used: {why}")),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"{"blockdevices": [
        {"path": "/dev/vda", "type": "disk", "size": 68719476736, "model": "QEMU disk", "ro": false, "rm": false, "mountpoints": [null],
         "children": [{"path": "/dev/vda1", "type": "part", "size": 1073741824, "fstype": "vfat", "label": "ESP", "mountpoints": ["/efi"]}]},
        {"path": "/dev/vdb", "type": "disk", "size": 107374182400, "model": null, "ro": false, "rm": false, "mountpoints": [null],
         "children": [{"path": "/dev/vdb1", "type": "part", "size": 107373133824, "fstype": "ntfs", "label": "Windows", "mountpoints": [null]}]},
        {"path": "/dev/sdc", "type": "disk", "size": 16000000000, "model": "Stick ", "ro": false, "rm": true, "mountpoints": [null]},
        {"path": "/dev/loop0", "type": "disk", "size": 100, "mountpoints": [null]}
    ]}"#;

    #[test]
    fn disks_are_offered_unless_in_use_small_or_read_only() {
        let disks = parse(LISTING);
        assert_eq!(
            disks.iter().map(|disk| disk.path.as_str()).collect::<Vec<_>>(),
            ["/dev/vda", "/dev/vdb", "/dev/sdc"]
        );
        assert!(disks[0].refused.as_deref().unwrap().contains("running from it"));
        assert_eq!(disks[1].refused, None);
        assert_eq!(
            (disks[1].model.as_str(), disks[1].parts[0].label.as_deref()),
            ("Disk", Some("Windows"))
        );
        assert!(disks[2].refused.as_deref().unwrap().contains("32 GB"));
        assert!(check_disk("/dev/vdb", &disks).is_ok());
        assert!(check_disk("/dev/vda", &disks).is_err());
        assert!(check_disk("/dev/nvme9n1", &disks).is_err());
        assert_eq!(size_words(107374182400), "107 GB");
    }

    #[test]
    fn definitions_are_filled_in() {
        let base = std::env::temp_dir().join(format!("amity-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("source")).unwrap();
        std::fs::write(base.join("source/00-esp.conf"), "[Partition]\nCopyBlocks=@ESP@\n").unwrap();
        std::fs::write(
            base.join("source/40-root.conf"),
            "[Partition]\nEncrypt=@ENCRYPT@\nCopyFiles=@SETTINGS@:/var/lib/amityos/etc/upper\n",
        )
        .unwrap();
        let choice = Choice {
            disk: "/dev/vdb".into(),
            locale: Some("de_DE.UTF-8".into()),
            layout: Some("de".into()),
            encrypt: "key-file".into(),
        };
        prepare(
            &base.join("source"),
            &base.join("into"),
            &base.join("settings"),
            &choice,
            "/dev/disk/by-partuuid/abc",
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(base.join("into/00-esp.conf")).unwrap(),
            "[Partition]\nCopyBlocks=/dev/disk/by-partuuid/abc\n"
        );
        assert!(std::fs::read_to_string(base.join("into/40-root.conf"))
            .unwrap()
            .contains("Encrypt=key-file\nCopyFiles="));
        assert_eq!(
            std::fs::read_to_string(base.join("settings/vconsole.conf")).unwrap(),
            "KEYMAP=de\nXKBLAYOUT=de\n"
        );
        let line = repart_command("/dev/vdb", &base.join("into"), Some(Path::new("/run/key")), false);
        assert_eq!(line.last().unwrap(), "/dev/vdb");
        assert!(
            line.contains(&"--key-file=/run/key".to_owned()) && line.contains(&"--empty=force".to_owned())
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
