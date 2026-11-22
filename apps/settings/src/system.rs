//! Facts about this computer, read from the kernel and the system's files.
//!
//! The parsing is separate from the reading, so that it can be tested.

use std::{collections::BTreeSet, fs, path::Path};

/// What Settings > About shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub os_version: String,
    /// The kind of release the system says it is ("Development"); `None` when it does
    /// not say.
    pub channel: Option<String>,
    pub device_name: String,
    pub processor: String,
    pub cores: usize,
    pub memory_bytes: u64,
    pub storage_bytes: u64,
    pub storage_free_bytes: u64,
    pub graphics: String,
    pub kernel: String,
}

/// `VERSION_ID` (or `VERSION`) of an os-release file.
pub fn os_version(os_release: &str) -> Option<String> {
    let value = |key: &str| {
        os_release.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
        })
    };
    value("VERSION_ID")
        .or_else(|| value("VERSION"))
        .filter(|version| !version.is_empty())
}

/// The kind of release a system says it is in its os-release file (`RELEASE_TYPE`), as
/// About names the channel: "Stable", "Development". `None` when the file does not say,
/// or says something else than the kinds os-release knows.
pub fn channel(os_release: &str) -> Option<String> {
    let kind = os_release.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == "RELEASE_TYPE").then(|| value.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
    })?;
    let named = match kind.as_str() {
        "stable" => "Stable",
        "lts" => "Long-term support",
        "development" => "Development",
        "experimental" => "Experimental",
        _ => return None,
    };
    Some(named.to_owned())
}

/// The processor's model name and its number of cores, from `/proc/cpuinfo`. Cores are
/// counted as distinct (package, core) pairs; without that information, as processors.
pub fn processor(cpuinfo: &str) -> (String, usize) {
    let field = |line: &str, key: &str| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == key).then(|| value.trim().to_owned())
    };
    let mut model = None;
    let mut cores = BTreeSet::new();
    let (mut package, mut logical) = (String::new(), 0usize);
    for line in cpuinfo.lines() {
        if let Some(name) = field(line, "model name") {
            model.get_or_insert(name);
        } else if field(line, "processor").is_some() {
            logical += 1;
        } else if let Some(id) = field(line, "physical id") {
            package = id;
        } else if let Some(core) = field(line, "core id") {
            cores.insert((package.clone(), core));
        }
    }
    let count = if cores.is_empty() { logical } else { cores.len() };
    (
        model.unwrap_or_else(|| "Unknown processor".to_owned()),
        count.max(1),
    )
}

/// A processor's model name as people say it: without trademark signs, the words
/// "CPU" and "Processor", the core count and the clock speed.
pub fn short_processor_name(model: &str) -> String {
    let cleaned = model.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    let cleaned = cleaned.split('@').next().unwrap_or("");
    let words: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|word| {
            let lower = word.to_lowercase();
            !(lower == "cpu" || lower == "processor" || lower.ends_with("-core"))
        })
        .collect();
    if words.is_empty() {
        model.trim().to_owned()
    } else {
        words.join(" ")
    }
}

/// A kernel release without the distribution's suffix: "6.6.87.2-microsoft-standard" is
/// "6.6.87.2".
pub fn short_kernel_release(release: &str) -> &str {
    release.trim().split('-').next().unwrap_or("").trim()
}

/// `MemTotal` of `/proc/meminfo` in bytes.
pub fn memory_bytes(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kilobytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kilobytes * 1024)
}

/// The name of a PCI device from a `pci.ids` database: "Vendor Device".
pub fn pci_name(database: &str, vendor: u16, device: u16) -> Option<String> {
    let (vendor_key, device_key) = (format!("{vendor:04x}"), format!("{device:04x}"));
    let mut vendor_name = None;
    for line in database.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            // A new vendor: stop when ours is over.
            if vendor_name.is_some() {
                break;
            }
            if let Some(name) = line.strip_prefix(&vendor_key) {
                vendor_name = Some(name.trim().to_owned());
            }
        } else if let (Some(vendor_name), false) = (&vendor_name, line.starts_with("\t\t")) {
            if let Some(name) = line.trim_start().strip_prefix(&device_key) {
                return Some(format!("{vendor_name} {}", name.trim()));
            }
        }
    }
    vendor_name
}

/// Memory as people name it: binary gigabytes, rounded ("32 GB").
pub fn memory_label(bytes: u64) -> String {
    let gigabytes = bytes as f64 / (1u64 << 30) as f64;
    if gigabytes >= 10.0 {
        format!("{} GB", gigabytes.round() as u64)
    } else {
        format!("{:.1} GB", gigabytes)
    }
}

/// Storage as drives are sold: decimal units ("1 TB", "412 GB").
pub fn storage_label(bytes: u64) -> String {
    const GB: f64 = 1e9;
    let gigabytes = bytes as f64 / GB;
    if gigabytes >= 1000.0 {
        let terabytes = gigabytes / 1000.0;
        if (terabytes - terabytes.round()).abs() < 0.05 {
            format!("{} TB", terabytes.round() as u64)
        } else {
            format!("{terabytes:.1} TB")
        }
    } else if gigabytes >= 10.0 {
        format!("{} GB", gigabytes.round() as u64)
    } else {
        format!("{gigabytes:.1} GB")
    }
}

/// A host name the system accepts: letters, digits and hyphens, not starting or ending
/// with a hyphen, at most 63 characters.
pub fn valid_host_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// The first graphics card the kernel knows, by name; its driver when the device
/// database has no name for it.
fn graphics() -> String {
    let hex = |text: String| u16::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return "Unknown".to_owned();
    };
    let mut cards: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("card") && !name.contains('-'))
        })
        .collect();
    cards.sort();
    for card in cards {
        let device = card.join("device");
        if let (Some(vendor), Some(id)) = (hex(read(device.join("vendor"))), hex(read(device.join("device"))))
        {
            for database in ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"] {
                if let Some(name) = pci_name(&read(database), vendor, id) {
                    return name;
                }
            }
        }
        if let Some(driver) = read(device.join("uevent"))
            .lines()
            .find_map(|line| line.strip_prefix("DRIVER=").map(str::to_owned))
        {
            return driver;
        }
    }
    "Unknown".to_owned()
}

/// Reads the facts of this computer.
pub fn facts() -> Facts {
    let (processor, cores) = processor(&read("/proc/cpuinfo"));
    let (storage_bytes, storage_free_bytes) = rustix::fs::statvfs("/")
        .map(|stat| (stat.f_blocks * stat.f_frsize, stat.f_bavail * stat.f_frsize))
        .unwrap_or((0, 0));
    let os_release = read("/etc/os-release");
    let device_name = read("/proc/sys/kernel/hostname").trim().to_owned();
    Facts {
        os_version: os_version(&os_release).unwrap_or_else(|| "unknown".to_owned()),
        channel: channel(&os_release),
        device_name: if device_name.is_empty() {
            "localhost".to_owned()
        } else {
            device_name
        },
        processor: short_processor_name(&processor),
        cores,
        memory_bytes: memory_bytes(&read("/proc/meminfo")).unwrap_or(0),
        storage_bytes,
        storage_free_bytes,
        graphics: graphics(),
        kernel: format!(
            "Linux {}",
            short_kernel_release(&read("/proc/sys/kernel/osrelease"))
        ),
    }
}

/// Changes the computer's name through systemd's hostname service. Returns what the
/// service said when it refused.
pub fn set_device_name(name: &str) -> Result<(), String> {
    if !valid_host_name(name) {
        return Err("Use letters, digits and hyphens, at most 63 characters.".to_owned());
    }
    let output = std::process::Command::new("hostnamectl")
        .args(["hostname", name])
        .output()
        .map_err(|error| format!("hostnamectl could not be started: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if message.is_empty() {
            "The name was not accepted.".to_owned()
        } else {
            message
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_versions() {
        let text = "NAME=\"AmityOS\"\nVERSION_ID=\"26.04\"\nVERSION=\"26.04 (Resolute)\"\n";
        assert_eq!(os_version(text).as_deref(), Some("26.04"));
        assert_eq!(os_version("VERSION=\"1.2\"\n").as_deref(), Some("1.2"));
        assert_eq!(os_version("NAME=x\n"), None);
        // The channel is what the system says of itself, and nothing when it says nothing.
        assert_eq!(channel(text), None);
        assert_eq!(
            channel("NAME=\"AmityOS\"\nRELEASE_TYPE=development\n").as_deref(),
            Some("Development")
        );
        assert_eq!(channel("RELEASE_TYPE=\"Stable\"\n").as_deref(), Some("Stable"));
        assert_eq!(
            channel("RELEASE_TYPE='lts'\n").as_deref(),
            Some("Long-term support")
        );
        assert_eq!(channel("RELEASE_TYPE=whatever\n"), None);
    }

    #[test]
    fn processors_are_counted_by_core() {
        // Two cores with two threads each.
        let mut text = String::new();
        for (processor, core) in [(0, 0), (1, 0), (2, 1), (3, 1)] {
            text.push_str(&format!(
                "processor\t: {processor}\nmodel name\t: Example CPU 9000\nphysical id\t: 0\ncore id\t\t: {core}\n\n"
            ));
        }
        assert_eq!(processor(&text), ("Example CPU 9000".to_owned(), 2));
        // Without core ids (some virtual machines): one per processor.
        assert_eq!(
            processor("processor : 0\nprocessor : 1\n"),
            ("Unknown processor".to_owned(), 2)
        );
        assert_eq!(processor("").1, 1);
    }

    #[test]
    fn names_are_shortened_for_display() {
        assert_eq!(
            short_processor_name("AMD Ryzen 9 9900X 12-Core Processor"),
            "AMD Ryzen 9 9900X"
        );
        assert_eq!(
            short_processor_name("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"),
            "Intel Core i7-9700K"
        );
        assert_eq!(short_processor_name("Processor"), "Processor");
        assert_eq!(
            short_kernel_release("6.6.87.2-microsoft-standard-WSL2\n"),
            "6.6.87.2"
        );
        assert_eq!(short_kernel_release("7.0.0-44-generic"), "7.0.0");
        assert_eq!(short_kernel_release(""), "");
    }

    #[test]
    fn memory_and_storage_labels() {
        assert_eq!(
            memory_bytes("MemTotal:       32758420 kB\nMemFree: 1 kB\n"),
            Some(32758420 * 1024)
        );
        assert_eq!(memory_label(32758420 * 1024), "31 GB");
        assert_eq!(memory_label(34_359_738_368), "32 GB");
        assert_eq!(memory_label(4 * (1 << 30) - (1 << 28)), "3.8 GB");
        assert_eq!(storage_label(1_000_204_886_016), "1 TB");
        assert_eq!(storage_label(412_000_000_000), "412 GB");
        assert_eq!(storage_label(2_500_000_000_000), "2.5 TB");
        assert_eq!(storage_label(8_200_000_000), "8.2 GB");
    }

    #[test]
    fn pci_names_come_from_the_database() {
        let database = "# comment\n1af4  Red Hat, Inc.\n\t1050  Virtio 1.0 GPU\n\t\t1af4 1100  QEMU\n8086  Intel Corporation\n\t1050  Other\n";
        assert_eq!(
            pci_name(database, 0x1af4, 0x1050).as_deref(),
            Some("Red Hat, Inc. Virtio 1.0 GPU")
        );
        assert_eq!(
            pci_name(database, 0x8086, 0x1050).as_deref(),
            Some("Intel Corporation Other")
        );
        // A known vendor with an unknown device gives the vendor.
        assert_eq!(
            pci_name(database, 0x1af4, 0xffff).as_deref(),
            Some("Red Hat, Inc.")
        );
        assert_eq!(pci_name(database, 0x1234, 0x0001), None);
    }

    #[test]
    fn host_names() {
        assert!(valid_host_name("amity-studio"));
        assert!(valid_host_name("a"));
        assert!(!valid_host_name(""));
        assert!(!valid_host_name("-studio"));
        assert!(!valid_host_name("studio-"));
        assert!(!valid_host_name("my studio"));
        assert!(!valid_host_name(&"x".repeat(64)));
    }
}
