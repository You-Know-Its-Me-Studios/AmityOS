//! What the control centre says of the computer (design screenshot 09): how busy its
//! processor is, how much of its memory is in use, how long its battery lasts, and how
//! bright its screen is. All of it is read from the kernel; the brightness is changed
//! through the login manager, which lets the user of the session change it.

use std::{fs, path::Path, process::Command};

/// The processor's time since it started, from the first line of `/proc/stat`: how much
/// of it was spent working, and all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// The processor's times in `/proc/stat`'s text.
pub fn cpu_times(stat: &str) -> Option<CpuTimes> {
    let line = stat.lines().find(|line| line.starts_with("cpu "))?;
    let numbers: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|word| word.parse().ok())
        .collect();
    if numbers.len() < 4 {
        return None;
    }
    // user nice system idle iowait irq softirq steal (guest times are within user).
    let idle = numbers[3] + numbers.get(4).copied().unwrap_or(0);
    let total: u64 = numbers.iter().take(8).sum();
    Some(CpuTimes {
        busy: total.saturating_sub(idle),
        total,
    })
}

/// How busy the processor was between two readings, from 0 to 1.
pub fn cpu_load(before: CpuTimes, now: CpuTimes) -> Option<f32> {
    let total = now.total.checked_sub(before.total)?;
    let busy = now.busy.checked_sub(before.busy)?;
    (total > 0).then(|| (busy as f32 / total as f32).clamp(0.0, 1.0))
}

/// How much of the memory is in use, from 0 to 1, from `/proc/meminfo`'s text: what is
/// not available to programs.
pub fn memory_load(meminfo: &str) -> Option<f32> {
    let field = |name: &str| -> Option<f64> {
        meminfo
            .lines()
            .find(|line| line.starts_with(name))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let total = field("MemTotal:")?;
    let available = field("MemAvailable:")?;
    (total > 0.0).then(|| ((total - available) / total).clamp(0.0, 1.0) as f32)
}

/// A battery as the kernel has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    /// From 0 to 1.
    pub charge: f32,
    pub charging: bool,
    /// Minutes until it is empty (or full, while charging), when the kernel says how
    /// fast it is drawn.
    pub minutes: Option<u32>,
}

fn number(path: &Path) -> Option<f64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The computer's own battery in the kernel's list of power supplies at `power`: the
/// first one whose scope is not a device's (a mouse's battery is not the computer's).
pub fn battery(power: &Path) -> Option<Battery> {
    for entry in fs::read_dir(power).ok()?.flatten().take(64) {
        let supply = entry.path();
        let text = |name: &str| {
            fs::read_to_string(supply.join(name))
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        if text("type") != "Battery" || text("scope") == "Device" {
            continue;
        }
        let Some(capacity) = number(&supply.join("capacity")) else {
            continue;
        };
        let charging = text("status") == "Charging";
        // Energy in µWh and power in µW, or charge in µAh and current in µA.
        let (now, full, rate) = match (
            number(&supply.join("energy_now")),
            number(&supply.join("energy_full")),
            number(&supply.join("power_now")),
        ) {
            (Some(now), Some(full), Some(rate)) => (now, full, rate),
            _ => (
                number(&supply.join("charge_now")).unwrap_or(0.0),
                number(&supply.join("charge_full")).unwrap_or(0.0),
                number(&supply.join("current_now")).unwrap_or(0.0),
            ),
        };
        let hours = if rate <= 0.0 {
            None
        } else if charging {
            Some((full - now).max(0.0) / rate)
        } else {
            Some(now / rate)
        };
        return Some(Battery {
            charge: (capacity / 100.0).clamp(0.0, 1.0) as f32,
            charging,
            minutes: hours
                .filter(|hours| hours.is_finite() && *hours < 100.0)
                .map(|hours| (hours * 60.0).round() as u32),
        });
    }
    None
}

/// What the control centre says of the battery: "86% · 5h 10m left", "40% · charging,
/// full in 1h 5m", "100%".
pub fn battery_line(battery: &Battery) -> String {
    let percent = (battery.charge * 100.0).round() as u32;
    let duration = battery.minutes.map(|minutes| match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    });
    match (battery.charging, duration) {
        (true, Some(duration)) => format!("{percent}% · charging, full in {duration}"),
        (true, None) => format!("{percent}% · charging"),
        (false, Some(duration)) if percent < 100 => format!("{percent}% · {duration} left"),
        _ => format!("{percent}%"),
    }
}

/// The screen's backlight: its name in the kernel's list, its level and its highest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Backlight {
    pub name: String,
    pub level: u32,
    pub highest: u32,
}

impl Backlight {
    /// The level from 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.highest == 0 {
            0.0
        } else {
            (self.level as f32 / self.highest as f32).clamp(0.0, 1.0)
        }
    }
}

/// The screen's backlight in the kernel's list at `lights`: a firmware or platform one
/// before a raw one, as the kernel's documentation advises.
pub fn backlight(lights: &Path) -> Option<Backlight> {
    let mut found: Vec<(u8, Backlight)> = Vec::new();
    for entry in fs::read_dir(lights).ok()?.flatten().take(32) {
        let light = entry.path();
        let (Some(level), Some(highest)) = (
            number(&light.join("brightness")),
            number(&light.join("max_brightness")),
        ) else {
            continue;
        };
        if highest <= 0.0 {
            continue;
        }
        let rank = match fs::read_to_string(light.join("type")).unwrap_or_default().trim() {
            "firmware" => 0,
            "platform" => 1,
            _ => 2,
        };
        found.push((
            rank,
            Backlight {
                name: entry.file_name().to_string_lossy().into_owned(),
                level: level as u32,
                highest: highest as u32,
            },
        ));
    }
    found.sort_by_key(|(rank, light)| (*rank, light.name.clone()));
    found.into_iter().next().map(|(_, light)| light)
}

/// Whether the computer's Bluetooth is on, from what `rfkill --json` prints: `None` when
/// it lists no Bluetooth device. On when one is blocked neither by a switch nor softly.
pub fn bluetooth_of(printed: &str) -> Option<bool> {
    let listed: serde_json::Value = serde_json::from_str(printed).ok()?;
    let devices = listed.as_object()?.values().next()?.as_array()?;
    let mut found = None;
    for device in devices.iter().filter(|device| device["type"] == "bluetooth") {
        let on = device["soft"] == "unblocked" && device["hard"] == "unblocked";
        found = Some(found.unwrap_or(false) || on);
    }
    found
}

/// Whether the computer's Bluetooth is on; `None` when it has none (or `rfkill` cannot
/// say).
pub fn bluetooth() -> Option<bool> {
    let printed = Command::new("rfkill")
        .arg("--json")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    bluetooth_of(&String::from_utf8_lossy(&printed.stdout))
}

/// Turns Bluetooth on or off. The session's user may: the login manager gives it the
/// radio switches' device.
pub fn set_bluetooth(on: bool) -> Result<(), String> {
    let done = Command::new("rfkill")
        .args([if on { "unblock" } else { "block" }, "bluetooth"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Bluetooth could not be changed: {error}"))?;
    if done.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&done.stderr);
        Err(format!(
            "Bluetooth could not be changed: {}",
            said.lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("the radio switch refused")
                .trim()
        ))
    }
}

/// What the control centre reads at once, off the interface's thread.
#[derive(Clone, Debug, Default)]
pub struct ControlReading {
    pub wifi: amity_net::Wifi,
    pub bluetooth: Option<bool>,
    pub backlight: Option<Backlight>,
    pub cpu: Option<CpuTimes>,
    pub memory: Option<f32>,
    pub battery: Option<Battery>,
}

impl ControlReading {
    pub fn read() -> ControlReading {
        ControlReading {
            wifi: amity_net::read(&amity_net::Nmcli, false),
            bluetooth: bluetooth(),
            backlight: backlight(Path::new(LIGHTS)),
            cpu: fs::read_to_string(STAT).ok().and_then(|stat| cpu_times(&stat)),
            memory: fs::read_to_string(MEMINFO)
                .ok()
                .and_then(|meminfo| memory_load(&meminfo)),
            battery: battery(Path::new(POWER)),
        }
    }
}

/// Where the kernel lists backlights, processors' times, memory and power supplies.
pub const LIGHTS: &str = "/sys/class/backlight";
pub const STAT: &str = "/proc/stat";
pub const MEMINFO: &str = "/proc/meminfo";
pub const POWER: &str = "/sys/class/power_supply";

/// Sets the screen's brightness to `fraction` of its highest level, through the login
/// manager's session object (`SetBrightness`), which lets the session's user do so. It
/// is asked with systemd's `busctl`, which every system that has the login manager has.
pub fn set_brightness(light: &Backlight, fraction: f32) -> Result<(), String> {
    // Never quite dark: a screen at 0 cannot be seen to be turned up again.
    let level = ((light.highest as f32 * fraction.clamp(0.0, 1.0)).round() as u32)
        .max(1)
        .min(light.highest);
    let output = Command::new("busctl")
        .args([
            "call",
            "--system",
            "org.freedesktop.login1",
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "SetBrightness",
            "ssu",
            "backlight",
            &light.name,
            &level.to_string(),
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("The brightness could not be changed: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "The brightness could not be changed: {}",
            said.lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("the login manager refused")
                .trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("amity-machine-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_processor_and_the_memory() {
        let before = cpu_times("cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3 4\n").unwrap();
        let now = cpu_times("cpu  150 0 150 750 150 0 0 0 0 0\n").unwrap();
        assert_eq!(
            before,
            CpuTimes {
                busy: 200,
                total: 1000
            }
        );
        // 100 of 200 were work.
        assert_eq!(cpu_load(before, now), Some(0.5));
        assert_eq!(cpu_load(now, now), None);
        assert_eq!(cpu_times("nothing"), None);
        let meminfo =
            "MemTotal:       16000000 kB\nMemFree:         1000000 kB\nMemAvailable:    6240000 kB\n";
        assert!((memory_load(meminfo).unwrap() - 0.61).abs() < 1e-6);
        assert_eq!(memory_load("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), None);
    }

    #[test]
    fn the_battery_and_how_long_it_lasts() {
        let power = tree(
            "battery",
            &[
                ("hidpp/type", "Battery"),
                ("hidpp/scope", "Device"),
                ("hidpp/capacity", "10"),
                ("BAT0/type", "Battery"),
                ("BAT0/capacity", "86"),
                ("BAT0/status", "Discharging"),
                ("BAT0/energy_now", "43000000"),
                ("BAT0/energy_full", "50000000"),
                ("BAT0/power_now", "8322580"),
                ("AC/type", "Mains"),
            ],
        );
        let found = battery(&power).unwrap();
        assert!((found.charge - 0.86).abs() < 1e-6 && !found.charging);
        assert_eq!(found.minutes, Some(310));
        assert_eq!(battery_line(&found), "86% · 5h 10m left");
        let charging = Battery {
            charge: 0.4,
            charging: true,
            minutes: Some(65),
        };
        assert_eq!(battery_line(&charging), "40% · charging, full in 1h 5m");
        assert_eq!(
            battery_line(&Battery {
                charge: 1.0,
                ..Battery::default()
            }),
            "100%"
        );
        // Without a rate there is no time left to say.
        let still = tree(
            "still",
            &[
                ("BAT1/type", "Battery"),
                ("BAT1/capacity", "50"),
                ("BAT1/power_now", "0"),
            ],
        );
        assert_eq!(battery(&still).unwrap().minutes, None);
        assert_eq!(battery(&tree("none", &[("AC/type", "Mains")])), None);
    }

    #[test]
    fn bluetooth_as_rfkill_says() {
        let listed = |soft: &str, hard: &str| {
            format!("{{\"\": [{{\"id\": 0, \"type\": \"wlan\", \"soft\": \"blocked\", \"hard\": \"unblocked\"}}, {{\"id\": 1, \"type\": \"bluetooth\", \"soft\": \"{soft}\", \"hard\": \"{hard}\"}}]}}")
        };
        assert_eq!(bluetooth_of(&listed("unblocked", "unblocked")), Some(true));
        assert_eq!(bluetooth_of(&listed("blocked", "unblocked")), Some(false));
        assert_eq!(bluetooth_of(&listed("unblocked", "blocked")), Some(false));
        assert_eq!(bluetooth_of("{\"\": []}"), None);
        assert_eq!(bluetooth_of("not json"), None);
    }

    #[test]
    fn the_backlight() {
        let lights = tree(
            "lights",
            &[
                ("acpi_video0/brightness", "5"),
                ("acpi_video0/max_brightness", "10"),
                ("acpi_video0/type", "firmware"),
                ("intel_backlight/brightness", "960"),
                ("intel_backlight/max_brightness", "1200"),
                ("intel_backlight/type", "raw"),
            ],
        );
        let found = backlight(&lights).unwrap();
        assert_eq!(found.name, "acpi_video0");
        assert_eq!(found.fraction(), 0.5);
        assert_eq!(backlight(&tree("dark", &[])), None);
    }
}
