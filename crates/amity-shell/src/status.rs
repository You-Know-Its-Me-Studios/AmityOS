//! What the status symbols at the right of the taskbar say (design screenshot 01): the
//! Wi-Fi, the sound and the battery, as the system has them.
//!
//! Everything here is read from the running system and nothing is made up: a computer
//! without a Wi-Fi device, without a battery or without a sound server has no symbol
//! for it. The kernel says what there is of Wi-Fi and batteries (`/sys`); the sound
//! server is asked through its own tool (`wpctl` of WirePlumber).

use std::{fs, path::Path};

use crate::model::Status;

/// Where the kernel lists the network devices and the power supplies.
const NET: &str = "/sys/class/net";
const POWER: &str = "/sys/class/power_supply";

/// A file's text without the space around it; nothing when it cannot be read.
fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Whether the computer is connected through Wi-Fi, from the kernel's list of network
/// devices at `net`: `None` when there is no Wi-Fi device at all.
pub fn wifi(net: &Path) -> Option<bool> {
    let mut found = None;
    for entry in fs::read_dir(net).into_iter().flatten().flatten().take(256) {
        let device = entry.path();
        // A device is a Wi-Fi device when the kernel gives it a wireless side.
        if !device.join("wireless").exists() && !device.join("phy80211").exists() {
            continue;
        }
        // Connected: the link is up, with a carrier where the kernel says so.
        let up = read(&device.join("operstate")) == "up";
        let carrier = read(&device.join("carrier"));
        let connected = up && (carrier.is_empty() || carrier == "1");
        found = Some(found.unwrap_or(false) || connected);
    }
    found
}

/// The charge of the computer's own batteries from 0 to 1 and whether they are being
/// charged, from the kernel's list of power supplies at `power`: `None` when it has no
/// battery. The battery of a mouse or a keyboard is not the computer's.
pub fn battery(power: &Path) -> Option<(f32, bool)> {
    let (mut charge, mut count, mut charging) = (0.0_f32, 0u32, false);
    for entry in fs::read_dir(power).into_iter().flatten().flatten().take(64) {
        let supply = entry.path();
        if read(&supply.join("type")) != "Battery" || read(&supply.join("scope")) == "Device" {
            continue;
        }
        let Ok(percent) = read(&supply.join("capacity")).parse::<f32>() else {
            continue;
        };
        charge += percent.clamp(0.0, 100.0) / 100.0;
        count += 1;
        charging |= read(&supply.join("status")) == "Charging";
    }
    (count > 0).then(|| (charge / count as f32, charging))
}

/// The output volume from 0 to 1 as `wpctl get-volume` says it ("Volume: 0.62", with
/// "[MUTED]" when it is muted, which is 0). `None` for anything else.
pub fn volume_of(said: &str) -> Option<f32> {
    let rest = said.trim().strip_prefix("Volume:")?.trim();
    let mut words = rest.split_whitespace();
    let volume: f32 = words.next()?.parse().ok()?;
    if !volume.is_finite() || volume < 0.0 {
        return None;
    }
    let muted = words.any(|word| word == "[MUTED]");
    Some(if muted { 0.0 } else { volume.min(1.0) })
}

/// The output volume of the sound server's default output; `None` when there is no
/// sound server, no output, or no `wpctl` to ask.
fn volume() -> Option<f32> {
    let asked = std::process::Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !asked.status.success() {
        return None;
    }
    volume_of(&String::from_utf8_lossy(&asked.stdout))
}

/// Runs the sound server's tool; what went wrong, in the control centre's words.
fn wpctl(arguments: &[&str]) -> Result<(), String> {
    let done = std::process::Command::new("wpctl")
        .args(arguments)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| format!("The sound could not be changed: {error}"))?;
    if done.success() {
        Ok(())
    } else {
        Err("The sound could not be changed: the sound server refused.".to_owned())
    }
}

/// Sets the default output's volume, from 0 to 1.
pub fn set_volume(fraction: f32) -> Result<(), String> {
    // A volume that is set is meant to be heard: a muted output is unmuted.
    wpctl(&["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])?;
    wpctl(&[
        "set-volume",
        "@DEFAULT_AUDIO_SINK@",
        &format!("{:.2}", fraction.clamp(0.0, 1.0)),
    ])
}

/// Mutes the default output, or no longer.
pub fn toggle_mute() -> Result<(), String> {
    wpctl(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
}

/// What the status symbols say now. It asks the sound server through a program, so it
/// is not for the interface's thread.
pub fn read_status() -> Status {
    Status {
        wifi: wifi(Path::new(NET)),
        volume: volume(),
        battery: battery(Path::new(POWER)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, with files as the kernel would have them.
    fn tree(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("amity-status-{}-{name}", std::process::id()));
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
    fn wifi_is_connected_not_connected_or_not_there() {
        // A computer with a cable only has no Wi-Fi to speak of.
        let wired = tree(
            "wired",
            &[("lo/operstate", "unknown\n"), ("enp3s0/operstate", "up\n")],
        );
        assert_eq!(wifi(&wired), None);
        // A Wi-Fi device that is down, then up without and with a carrier.
        let down = tree(
            "down",
            &[
                ("wlan0/operstate", "down\n"),
                ("wlan0/wireless/.keep", ""),
                ("enp3s0/operstate", "up\n"),
            ],
        );
        assert_eq!(wifi(&down), Some(false));
        let dormant = tree(
            "dormant",
            &[
                ("wlan0/operstate", "up\n"),
                ("wlan0/carrier", "0\n"),
                ("wlan0/phy80211/.keep", ""),
            ],
        );
        assert_eq!(wifi(&dormant), Some(false));
        let up = tree(
            "up",
            &[
                ("wlan0/operstate", "down\n"),
                ("wlan0/wireless/.keep", ""),
                ("wlp2s0/operstate", "up\n"),
                ("wlp2s0/carrier", "1\n"),
                ("wlp2s0/wireless/.keep", ""),
            ],
        );
        assert_eq!(wifi(&up), Some(true));
        // No list at all (not Linux, or no rights): nothing is claimed.
        assert_eq!(wifi(&wired.join("nothing")), None);
        for root in [wired, down, dormant, up] {
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn the_battery_is_the_computers_own() {
        let desktop = tree("desktop", &[("AC/type", "Mains\n"), ("AC/online", "1\n")]);
        assert_eq!(battery(&desktop), None);
        // A laptop on its battery, with a mouse whose battery is not the computer's.
        let laptop = tree(
            "laptop",
            &[
                ("AC/type", "Mains\n"),
                ("BAT0/type", "Battery\n"),
                ("BAT0/capacity", "62\n"),
                ("BAT0/status", "Discharging\n"),
                ("hidpp_battery_0/type", "Battery\n"),
                ("hidpp_battery_0/scope", "Device\n"),
                ("hidpp_battery_0/capacity", "5\n"),
            ],
        );
        assert_eq!(battery(&laptop), Some((0.62, false)));
        // Two batteries, one of them charging: their mean, and charging.
        let two = tree(
            "two",
            &[
                ("BAT0/type", "Battery\n"),
                ("BAT0/capacity", "100\n"),
                ("BAT0/status", "Full\n"),
                ("BAT1/type", "Battery\n"),
                ("BAT1/capacity", "40\n"),
                ("BAT1/status", "Charging\n"),
            ],
        );
        assert_eq!(battery(&two), Some((0.7, true)));
        // A battery that does not say its charge is not counted, and numbers out of
        // range are brought into it.
        let odd = tree(
            "odd",
            &[
                ("BAT0/type", "Battery\n"),
                ("BAT0/capacity", "many\n"),
                ("BAT1/type", "Battery\n"),
                ("BAT1/capacity", "250\n"),
            ],
        );
        assert_eq!(battery(&odd), Some((1.0, false)));
        for root in [desktop, laptop, two, odd] {
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn the_volume_is_what_the_sound_server_says() {
        assert_eq!(volume_of("Volume: 0.62\n"), Some(0.62));
        assert_eq!(volume_of("Volume: 0.62 [MUTED]\n"), Some(0.0));
        assert_eq!(volume_of("Volume: 0.00"), Some(0.0));
        // Louder than full is full; what is no volume is nothing.
        assert_eq!(volume_of("Volume: 1.50"), Some(1.0));
        assert_eq!(volume_of("Volume: loud"), None);
        assert_eq!(volume_of("Volume: -1"), None);
        assert_eq!(volume_of("Volume: NaN"), None);
        assert_eq!(volume_of(""), None);
        assert_eq!(volume_of("Could not connect to PipeWire"), None);
    }
}
