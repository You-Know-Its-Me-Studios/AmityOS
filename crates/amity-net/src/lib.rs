//! The computer's networks, as NetworkManager has them (design screenshots 24 and 31).
//!
//! NetworkManager is asked through its own tool, `nmcli`, in its terse form (`-t`): a
//! record a line, its fields separated by colons, a colon or a backslash inside a field
//! written after a backslash. Nothing here is made up: without NetworkManager or without
//! a Wi-Fi device there is nothing to show, and what is read says so.
//!
//! A password never appears among a program's arguments, where every user of the
//! computer could read it: it is handed over in a file only its owner can read, in the
//! user's runtime directory, which is removed as soon as NetworkManager has it.

pub mod connections;

use std::{
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// How NetworkManager's tool is run. Tests bring their own.
pub trait Tool {
    /// Runs `nmcli` with these arguments. Returns what it printed, or what it said went
    /// wrong.
    fn run(&self, arguments: &[&str]) -> Result<String, String>;
}

/// The system's `nmcli`.
pub struct Nmcli;

/// How long NetworkManager's tool may take: what it is told to wait (`--wait N`) and
/// 15 seconds more, or 15 seconds. A tool that takes longer is stopped: a reading or a
/// request that never ends would keep everything after it waiting.
fn time_allowed(arguments: &[&str]) -> std::time::Duration {
    let told = arguments
        .windows(2)
        .find(|pair| pair[0] == "--wait")
        .and_then(|pair| pair[1].parse::<u64>().ok())
        .unwrap_or(0);
    std::time::Duration::from_secs(told + 15)
}

impl Tool for Nmcli {
    fn run(&self, arguments: &[&str]) -> Result<String, String> {
        let mut child = Command::new("nmcli")
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Its words are read here: they are asked for in one language.
            .env("LC_ALL", "C")
            .spawn()
            .map_err(|error| format!("NetworkManager's tool could not be run: {error}"))?;
        // Its output is read on threads of their own, so that a full pipe cannot stall it.
        let reader = |pipe: Option<Box<dyn std::io::Read + Send>>| {
            std::thread::spawn(move || {
                let mut text = Vec::new();
                if let Some(mut pipe) = pipe {
                    let _ = std::io::Read::read_to_end(&mut pipe, &mut text);
                }
                text
            })
        };
        let stdout = reader(
            child
                .stdout
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
        );
        let stderr = reader(
            child
                .stderr
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
        );
        let deadline = std::time::Instant::now() + time_allowed(arguments);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("NetworkManager did not answer in time.".to_owned());
                }
                Err(error) => return Err(format!("NetworkManager's tool could not be waited for: {error}")),
            }
        };
        let output = std::process::Output {
            status,
            stdout: stdout.join().unwrap_or_default(),
            stderr: stderr.join().unwrap_or_default(),
        };
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let said = String::from_utf8_lossy(&output.stderr);
            let line = said.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
            Err(match line.trim().strip_prefix("Error:").unwrap_or(line).trim() {
                "" => format!("NetworkManager's tool ended with {}", output.status),
                said => said.to_owned(),
            })
        }
    }
}

/// The fields of a terse line: split at colons, with `\:` and `\\` read as the
/// characters they stand for.
pub fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                if let Some(next) = characters.next() {
                    fields.last_mut().expect("never empty").push(next);
                }
            }
            ':' => fields.push(String::new()),
            other => fields.last_mut().expect("never empty").push(other),
        }
    }
    fields
}

/// A Wi-Fi network in reach.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// How strong it is, from 0 to 100.
    pub signal: u8,
    /// What secures it, as NetworkManager names it ("WPA2", "WPA1 WPA2", "WPA3"); empty
    /// for an open network.
    pub security: String,
    /// The megahertz of its channel; 0 when not said.
    pub frequency: u32,
    /// The megabits a second it carries at most; 0 when not said.
    pub rate: u32,
    /// Whether the computer is connected to it.
    pub in_use: bool,
    /// Whether it does not say its name: one the user named ("Join other network").
    pub hidden: bool,
}

impl Network {
    pub fn secured(&self) -> bool {
        !self.security.is_empty()
    }

    /// Whether it asks for a sign-in with a name (802.1X), which the picker cannot give.
    pub fn enterprise(&self) -> bool {
        self.security.contains("802.1X")
    }

    /// The band of its channel: "2.4 GHz", "5 GHz", "6 GHz"; empty when not known.
    pub fn band(&self) -> &'static str {
        match self.frequency {
            2400..=2500 => "2.4 GHz",
            4900..=5925 => "5 GHz",
            5926..=7125 => "6 GHz",
            _ => "",
        }
    }

    /// Its speed as the picker writes it: "866 Mbps", "1.2 Gbps"; empty when not known.
    pub fn speed(&self) -> String {
        match self.rate {
            0 => String::new(),
            rate if rate >= 1000 => {
                let tenths = (rate + 50) / 100;
                if tenths % 10 == 0 {
                    format!("{} Gbps", tenths / 10)
                } else {
                    format!("{}.{} Gbps", tenths / 10, tenths % 10)
                }
            }
            rate => format!("{rate} Mbps"),
        }
    }

    /// How many of the symbol's three arcs are lit: 1 for a weak network, 3 for a
    /// strong one.
    pub fn arcs(&self) -> u8 {
        match self.signal {
            67..=u8::MAX => 3,
            34..=66 => 2,
            _ => 1,
        }
    }

    /// How NetworkManager is to agree on a key with it: with the newer way (SAE) where
    /// the network offers that alone.
    fn key_management(&self) -> &'static str {
        let offers = |what: &str| self.security.split_whitespace().any(|word| word == what);
        if offers("WPA3") && !offers("WPA2") && !offers("WPA1") && !offers("WPA") {
            "sae"
        } else {
            "wpa-psk"
        }
    }
}

/// The number a field begins with: "5180 MHz" is 5180.
fn number(field: &str) -> u32 {
    field
        .trim()
        .split(|character: char| !character.is_ascii_digit())
        .next()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// The networks of `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY,FREQ,RATE device wifi
/// list`: each name once (its strongest access point; the one in use before any
/// other), the one in use first and then the strongest first. Networks that hide
/// their name are left out.
pub fn networks(listing: &str) -> Vec<Network> {
    let mut found: Vec<Network> = Vec::new();
    for line in listing.lines().take(2000) {
        let fields = fields(line);
        let [in_use, ssid, signal, security, frequency, rate] = fields.as_slice() else {
            continue;
        };
        if ssid.is_empty() {
            continue;
        }
        let security = security.trim();
        let network = Network {
            ssid: ssid.clone(),
            signal: number(signal).min(100) as u8,
            security: if security == "--" {
                String::new()
            } else {
                security.to_owned()
            },
            frequency: number(frequency),
            rate: number(rate),
            in_use: in_use.trim() == "*",
            hidden: false,
        };
        match found.iter_mut().find(|known| known.ssid == network.ssid) {
            Some(known) => {
                if (network.in_use, network.signal) > (known.in_use, known.signal) {
                    *known = network;
                }
            }
            None => found.push(network),
        }
    }
    found.sort_by(|a, b| {
        b.in_use
            .cmp(&a.in_use)
            .then(b.signal.cmp(&a.signal))
            .then(a.ssid.cmp(&b.ssid))
    });
    found
}

/// The computer's Wi-Fi device in `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device
/// status`: its name and its state ("connected", "disconnected", "unavailable").
pub fn wifi_device(status: &str) -> Option<(String, String)> {
    status.lines().find_map(|line| {
        let fields = fields(line);
        match fields.as_slice() {
            [device, kind, state, ..] if kind == "wifi" && !device.is_empty() => {
                Some((device.clone(), state.clone()))
            }
            _ => None,
        }
    })
}

/// The profile a device is connected with, in `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION
/// device status`.
pub fn active_profile(status: &str, device: &str) -> Option<String> {
    status.lines().find_map(|line| {
        let fields = fields(line);
        match fields.as_slice() {
            [name, _, _, profile, ..] if name == device && !profile.is_empty() && profile != "--" => {
                Some(profile.clone())
            }
            _ => None,
        }
    })
}

/// The first address of `nmcli -t -f IP4.ADDRESS device show DEVICE`, without the
/// length of its network: "192.168.1.24".
pub fn address(shown: &str) -> Option<String> {
    shown.lines().find_map(|line| {
        let fields = fields(line);
        let [name, value] = fields.as_slice() else {
            return None;
        };
        let address = value.split('/').next()?.trim();
        (name.starts_with("IP4.ADDRESS") && address.parse::<std::net::Ipv4Addr>().is_ok())
            .then(|| address.to_owned())
    })
}

/// The names of the Wi-Fi networks NetworkManager has kept, from `nmcli -t -f NAME,TYPE
/// connection show`.
pub fn kept(shown: &str) -> Vec<String> {
    shown
        .lines()
        .filter_map(|line| {
            let fields = fields(line);
            match fields.as_slice() {
                [name, kind] if kind == "802-11-wireless" && !name.is_empty() => Some(name.clone()),
                _ => None,
            }
        })
        .collect()
}

/// The computer's Wi-Fi as it is now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wifi {
    /// The Wi-Fi device; `None` when the computer has none that NetworkManager knows.
    pub device: Option<String>,
    /// Whether Wi-Fi is switched on.
    pub enabled: bool,
    /// The network the computer is connected to, and its address there.
    pub connected: Option<Network>,
    pub address: Option<String>,
    /// The name of the profile NetworkManager connected it with (not always the
    /// network's name).
    pub profile: Option<String>,
    /// The other networks in reach, the strongest first.
    pub others: Vec<Network>,
    /// The names of the networks NetworkManager has kept: these need no password again.
    pub kept: Vec<String>,
    /// Why nothing could be read, when NetworkManager could not be asked.
    pub problem: Option<String>,
}

/// Reads the computer's Wi-Fi. With `scan`, NetworkManager may look for networks
/// before it answers (when its list is old); without, it answers with what it found
/// last, at once.
pub fn read(tool: &dyn Tool, scan: bool) -> Wifi {
    let status = match tool.run(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"]) {
        Ok(status) => status,
        Err(problem) => {
            return Wifi {
                problem: Some(problem),
                ..Wifi::default()
            }
        }
    };
    let Some((device, state)) = wifi_device(&status) else {
        return Wifi::default();
    };
    let profile = state
        .starts_with("connected")
        .then(|| active_profile(&status, &device))
        .flatten();
    let enabled = tool
        .run(&["-t", "-f", "WIFI", "radio"])
        .is_ok_and(|said| said.trim() == "enabled");
    let mut wifi = Wifi {
        device: Some(device.clone()),
        enabled,
        profile,
        ..Wifi::default()
    };
    if !enabled {
        return wifi;
    }
    let listing = match tool.run(&[
        "-t",
        "-f",
        "IN-USE,SSID,SIGNAL,SECURITY,FREQ,RATE",
        "device",
        "wifi",
        "list",
        "--rescan",
        if scan { "auto" } else { "no" },
        "ifname",
        &device,
    ]) {
        Ok(listing) => listing,
        // A list that could not be read is not a list without networks.
        Err(problem) => {
            wifi.problem = Some(problem);
            return wifi;
        }
    };
    let mut all = networks(&listing);
    if all.first().is_some_and(|network| network.in_use) {
        wifi.connected = Some(all.remove(0));
        wifi.address = tool
            .run(&["-t", "-f", "IP4.ADDRESS", "device", "show", &device])
            .ok()
            .and_then(|shown| address(&shown));
    }
    wifi.others = all;
    wifi.kept = tool
        .run(&["-t", "-f", "NAME,TYPE", "connection", "show"])
        .map(|shown| kept(&shown))
        .unwrap_or_default();
    wifi
}

/// Switches Wi-Fi on or off.
pub fn switch(tool: &dyn Tool, on: bool) -> Result<(), String> {
    tool.run(&["radio", "wifi", if on { "on" } else { "off" }])
        .map(drop)
}

/// Leaves the network the device is connected to.
pub fn disconnect(tool: &dyn Tool, device: &str) -> Result<(), String> {
    tool.run(&["--wait", "10", "device", "disconnect", device])
        .map(drop)
}

/// What NetworkManager's words for a failed connection mean to the user.
fn plainly(problem: &str) -> String {
    let lower = problem.to_ascii_lowercase();
    if lower.contains("secrets were required") || lower.contains("psk") || lower.contains("password") {
        "The password was not accepted.".to_owned()
    } else if lower.contains("no network with ssid") || lower.contains("not found") {
        "The network is no longer in reach.".to_owned()
    } else if lower.contains("timeout") || lower.contains("timed out") {
        "The network did not answer in time.".to_owned()
    } else {
        problem.to_owned()
    }
}

/// A file with a password for NetworkManager, removed again when this is dropped.
struct Secret(PathBuf);

impl Secret {
    /// Writes the password where only the user can read it: a new file in `folder`, the
    /// user's runtime directory.
    fn write(folder: &Path, password: &str) -> Result<Secret, String> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let path = folder.join(format!("amity-net-{}-{stamp}", std::process::id()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|error| format!("The password could not be handed over: {error}"))?;
        let secret = Secret(path);
        writeln!(file, "802-11-wireless-security.psk:{password}")
            .and_then(|()| file.flush())
            .map_err(|error| format!("The password could not be handed over: {error}"))?;
        Ok(secret)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Why a password cannot be the network's, before NetworkManager is asked.
pub fn password_problem(network: &Network, password: &str) -> Option<&'static str> {
    let length = password.chars().count();
    if password.contains(['\n', '\r']) {
        Some("A password is one line.")
    } else if network.key_management() == "wpa-psk" && !(8..=64).contains(&length) {
        Some("The password has 8 to 63 characters.")
    } else if length == 0 || length > 128 {
        Some("The password is missing.")
    } else {
        None
    }
}

/// Connects the device to a network. `kept` are the names NetworkManager already
/// keeps (they need no password); `runtime` is the user's runtime directory, where a
/// new network's password is handed over.
///
/// A network that is new to NetworkManager is first kept, then connected to; when that
/// fails it is forgotten again, so that a mistyped password does not stay behind.
pub fn connect(
    tool: &dyn Tool,
    device: &str,
    network: &Network,
    password: Option<&str>,
    kept: &[String],
    runtime: &Path,
) -> Result<(), String> {
    if network.enterprise() {
        return Err(
            "This network asks for a name and a password, which cannot be given here yet.".to_owned(),
        );
    }
    let ssid = network.ssid.as_str();
    let up = |secret: Option<&Secret>| {
        let file = secret.map(|secret| secret.0.to_string_lossy().into_owned());
        let mut arguments = vec!["--wait", "30", "connection", "up", "id", ssid, "ifname", device];
        if let Some(file) = &file {
            arguments.extend(["passwd-file", file.as_str()]);
        }
        tool.run(&arguments)
            .map(drop)
            .map_err(|problem| plainly(&problem))
    };
    // A network NetworkManager keeps is connected to with what it keeps, or with the
    // password that was typed, for this once. What it keeps is never removed here: it
    // may have been set up with more than this picker knows of.
    if kept.iter().any(|name| name == ssid) {
        let secret = match password {
            Some(password) => {
                if let Some(problem) = password_problem(network, password) {
                    return Err(problem.to_owned());
                }
                Some(Secret::write(runtime, password)?)
            }
            None => None,
        };
        return up(secret.as_ref());
    }
    let secret = match (network.secured(), password) {
        (true, None) => return Err("The network asks for a password.".to_owned()),
        (true, Some(password)) => {
            if let Some(problem) = password_problem(network, password) {
                return Err(problem.to_owned());
            }
            Some(Secret::write(runtime, password)?)
        }
        (false, _) => None,
    };
    let mut add = vec![
        "connection",
        "add",
        "type",
        "wifi",
        "con-name",
        ssid,
        "ifname",
        device,
        "ssid",
        ssid,
    ];
    if network.secured() {
        add.extend(["wifi-sec.key-mgmt", network.key_management()]);
    }
    if network.hidden {
        add.extend(["802-11-wireless.hidden", "yes"]);
    }
    let added = tool.run(&add).map_err(|problem| plainly(&problem))?;
    let result = up(secret.as_ref());
    if result.is_err() {
        // What was added here is removed again, and nothing else: by its UUID where
        // NetworkManager said it.
        let _ = match added_uuid(&added) {
            Some(uuid) => tool.run(&["connection", "delete", "uuid", &uuid]),
            None => tool.run(&["connection", "delete", "id", ssid]),
        };
    }
    result
}

/// The UUID in what `nmcli connection add` says: "Connection 'Office' (UUID)
/// successfully added."
fn added_uuid(said: &str) -> Option<String> {
    let (_, rest) = said.rsplit_once('(')?;
    let (uuid, _) = rest.split_once(')')?;
    let well_formed = uuid.len() == 36
        && uuid.chars().enumerate().all(|(at, character)| {
            if [8, 13, 18, 23].contains(&at) {
                character == '-'
            } else {
                character.is_ascii_hexdigit()
            }
        });
    well_formed.then(|| uuid.to_owned())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A stand-in for NetworkManager's tool: it answers what a test tells it to, by the
    /// words a request contains, and keeps what it was asked.
    struct Fake {
        answers: Vec<(&'static str, Result<&'static str, &'static str>)>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(answers: &[(&'static str, Result<&'static str, &'static str>)]) -> Fake {
            Fake {
                answers: answers.to_vec(),
                asked: RefCell::new(Vec::new()),
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
    }

    impl Tool for Fake {
        fn run(&self, arguments: &[&str]) -> Result<String, String> {
            let request = arguments.join(" ");
            self.asked.borrow_mut().push(request.clone());
            self.answers
                .iter()
                .find(|(words, _)| request.contains(words))
                .map_or(Ok(String::new()), |(_, answer)| {
                    answer.map(str::to_owned).map_err(str::to_owned)
                })
        }
    }

    const STATUS: &str =
        "wlan0:wifi:connected:Studio 5G\nenp3s0:ethernet:unavailable:\nlo:loopback:unmanaged:\n";
    const LISTING: &str = "\
*:Studio 5G:82:WPA2:5180 MHz:866 Mbit/s\n\
 :Studio 5G:40:WPA2:5180 MHz:866 Mbit/s\n\
 :Cafe Free WiFi:90::2437 MHz:130 Mbit/s\n\
 :Kerr Family:20:WPA1 WPA2:2412 MHz:54 Mbit/s\n\
 :Office\\: Guest:55:WPA3:5955 MHz:1201 Mbit/s\n\
 ::70:WPA2:5180 MHz:540 Mbit/s\n\
 :Cafe Free WiFi:35:--:5200 MHz:270 Mbit/s\n";

    #[test]
    fn terse_lines_are_split_at_colons_that_are_not_part_of_a_field() {
        assert_eq!(fields("a:b:c"), ["a", "b", "c"]);
        assert_eq!(
            fields("wlan0:wifi:connected:Home\\: 5G"),
            ["wlan0", "wifi", "connected", "Home: 5G"]
        );
        assert_eq!(fields("back\\\\slash:x"), ["back\\slash", "x"]);
        assert_eq!(fields(""), [""]);
        assert_eq!(fields("::"), ["", "", ""]);
        // A backslash at the very end stands for nothing.
        assert_eq!(fields("a\\"), ["a"]);
    }

    #[test]
    fn networks_are_listed_once_each_the_one_in_use_first() {
        let found = networks(LISTING);
        let names: Vec<(&str, u8, bool)> = found
            .iter()
            .map(|network| (network.ssid.as_str(), network.signal, network.in_use))
            .collect();
        assert_eq!(
            names,
            [
                ("Studio 5G", 82, true),
                ("Cafe Free WiFi", 90, false),
                ("Office: Guest", 55, false),
                ("Kerr Family", 20, false),
            ]
        );
        let studio = &found[0];
        assert!(studio.secured() && !studio.enterprise());
        assert_eq!(
            (studio.band(), studio.speed().as_str(), studio.arcs()),
            ("5 GHz", "866 Mbps", 3)
        );
        let cafe = &found[1];
        assert!(!cafe.secured());
        assert_eq!((cafe.band(), cafe.speed().as_str()), ("2.4 GHz", "130 Mbps"));
        let office = &found[2];
        assert_eq!(
            (office.band(), office.speed().as_str(), office.arcs()),
            ("6 GHz", "1.2 Gbps", 2)
        );
        assert_eq!(office.key_management(), "sae");
        assert_eq!((found[3].arcs(), found[3].key_management()), (1, "wpa-psk"));
        // What is no listing is no networks.
        assert!(networks("").is_empty());
        assert!(networks("Error: NetworkManager is not running.\n").is_empty());
        assert_eq!(
            Network {
                rate: 2000,
                ..Network::default()
            }
            .speed(),
            "2 Gbps"
        );
    }

    #[test]
    fn nmcli_is_given_the_time_it_is_told_to_wait_and_more() {
        assert_eq!(time_allowed(&["-t", "radio"]).as_secs(), 15);
        assert_eq!(time_allowed(&["--wait", "30", "connection", "up"]).as_secs(), 45);
        assert_eq!(
            active_profile(
                "wlan0:wifi:connected:Harbour 5G 1\nenp3s0:ethernet:unavailable:\n",
                "wlan0"
            )
            .as_deref(),
            Some("Harbour 5G 1")
        );
        assert_eq!(active_profile("wlan0:wifi:disconnected:--\n", "wlan0"), None);
    }

    #[test]
    fn the_device_the_address_and_the_kept_networks_are_found() {
        assert_eq!(
            wifi_device(STATUS),
            Some(("wlan0".to_owned(), "connected".to_owned()))
        );
        assert_eq!(wifi_device("enp3s0:ethernet:connected:Wired\n"), None);
        assert_eq!(wifi_device(""), None);
        assert_eq!(
            address("IP4.ADDRESS[1]:192.168.1.24/24\nIP4.ADDRESS[2]:10.0.0.2/8\n").as_deref(),
            Some("192.168.1.24")
        );
        assert_eq!(address("IP4.ADDRESS[1]:not an address\n"), None);
        assert_eq!(address(""), None);
        assert_eq!(
            kept("Studio 5G:802-11-wireless\nWired:802-3-ethernet\nHome\\: 5G:802-11-wireless\n"),
            ["Studio 5G", "Home: 5G"]
        );
    }

    #[test]
    fn the_wifi_is_read_as_networkmanager_has_it() {
        let tool = Fake::new(&[
            ("device status", Ok(STATUS)),
            ("WIFI radio", Ok("enabled\n")),
            ("device wifi list", Ok(LISTING)),
            ("device show", Ok("IP4.ADDRESS[1]:192.168.1.24/24\n")),
            ("connection show", Ok("Studio 5G:802-11-wireless\n")),
        ]);
        let wifi = read(&tool, true);
        assert_eq!(wifi.device.as_deref(), Some("wlan0"));
        assert!(wifi.enabled && wifi.problem.is_none());
        assert_eq!(
            wifi.connected.as_ref().map(|network| network.ssid.as_str()),
            Some("Studio 5G")
        );
        assert_eq!(wifi.address.as_deref(), Some("192.168.1.24"));
        let others: Vec<&str> = wifi.others.iter().map(|network| network.ssid.as_str()).collect();
        assert_eq!(others, ["Cafe Free WiFi", "Office: Guest", "Kerr Family"]);
        assert_eq!(wifi.kept, ["Studio 5G"]);

        // Switched off: the device is there, and nothing is listed or asked for.
        let off = Fake::new(&[("device status", Ok(STATUS)), ("WIFI radio", Ok("disabled\n"))]);
        let wifi = read(&off, true);
        assert!(wifi.device.is_some() && !wifi.enabled && wifi.others.is_empty());
        assert_eq!(off.asked().len(), 2);

        // No Wi-Fi device; and no NetworkManager.
        let wired = Fake::new(&[("device status", Ok("enp3s0:ethernet:connected:Wired\n"))]);
        assert_eq!(read(&wired, true), Wifi::default());
        let none = Fake::new(&[("device status", Err("NetworkManager is not running."))]);
        let wifi = read(&none, true);
        assert_eq!(wifi.problem.as_deref(), Some("NetworkManager is not running."));
        assert!(wifi.device.is_none());

        // A list that cannot be read is said to be so; asked without a scan.
        let failing = Fake::new(&[
            ("device status", Ok(STATUS)),
            ("WIFI radio", Ok("enabled\n")),
            ("device wifi list", Err("Scanning not allowed")),
        ]);
        let wifi = read(&failing, false);
        assert_eq!(wifi.problem.as_deref(), Some("Scanning not allowed"));
        assert!(wifi.enabled && wifi.device.is_some());
        assert!(failing.asked()[2].contains("list --rescan no ifname wlan0"));
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("amity-net-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_new_network_is_kept_and_connected_to_and_forgotten_when_that_fails() {
        let runtime = scratch("new");
        let office = Network {
            ssid: "Office Guest".to_owned(),
            security: "WPA2".to_owned(),
            ..Network::default()
        };
        let tool = Fake::new(&[]);
        assert_eq!(
            connect(&tool, "wlan0", &office, Some("correct horse"), &[], &runtime),
            Ok(())
        );
        let asked = tool.asked();
        assert_eq!(
            asked[0],
            "connection add type wifi con-name Office Guest ifname wlan0 ssid Office Guest wifi-sec.key-mgmt wpa-psk"
        );
        assert!(asked[1].starts_with("--wait 30 connection up id Office Guest ifname wlan0 passwd-file "));
        // The password is in no argument, and its file is gone.
        assert!(asked.iter().all(|request| !request.contains("correct horse")));
        assert_eq!(std::fs::read_dir(&runtime).unwrap().count(), 0);

        // A password that is not accepted: said plainly, and what was added is removed
        // by the UUID NetworkManager gave it.
        let refusing = Fake::new(&[
            (
                "connection up",
                Err("Connection activation failed: (7) Secrets were required, but not provided."),
            ),
            (
                "connection add",
                Ok("Connection 'Office Guest' (6f1c1a52-3f4e-4d7b-9a51-2b0c5d3e8f10) successfully added.\n"),
            ),
        ]);
        assert_eq!(
            connect(&refusing, "wlan0", &office, Some("wrong password"), &[], &runtime),
            Err("The password was not accepted.".to_owned())
        );
        assert_eq!(
            refusing.asked().last().unwrap(),
            "connection delete uuid 6f1c1a52-3f4e-4d7b-9a51-2b0c5d3e8f10"
        );
        // Without a UUID in its answer, by the name it was added under.
        let refusing = Fake::new(&[("connection up", Err("Secrets were required"))]);
        assert!(connect(&refusing, "wlan0", &office, Some("wrong password"), &[], &runtime).is_err());
        assert_eq!(
            refusing.asked().last().unwrap(),
            "connection delete id Office Guest"
        );
        assert_eq!(std::fs::read_dir(&runtime).unwrap().count(), 0);

        // What cannot be a password is not sent at all.
        let untouched = Fake::new(&[]);
        assert_eq!(
            connect(&untouched, "wlan0", &office, Some("short"), &[], &runtime),
            Err("The password has 8 to 63 characters.".to_owned())
        );
        assert_eq!(
            connect(&untouched, "wlan0", &office, None, &[], &runtime),
            Err("The network asks for a password.".to_owned())
        );
        assert!(untouched.asked().is_empty());
        let _ = std::fs::remove_dir_all(&runtime);
    }

    #[test]
    fn open_kept_and_sign_in_networks() {
        let runtime = scratch("kinds");
        let cafe = Network {
            ssid: "Cafe Free WiFi".to_owned(),
            ..Network::default()
        };
        let tool = Fake::new(&[]);
        assert_eq!(connect(&tool, "wlan0", &cafe, None, &[], &runtime), Ok(()));
        assert_eq!(
            tool.asked(),
            [
                "connection add type wifi con-name Cafe Free WiFi ifname wlan0 ssid Cafe Free WiFi",
                "--wait 30 connection up id Cafe Free WiFi ifname wlan0",
            ]
        );

        // A network NetworkManager keeps needs no password; a password typed for it is
        // handed over for this once, and what it keeps is neither replaced nor removed,
        // also when connecting fails.
        let studio = Network {
            ssid: "Studio 5G".to_owned(),
            security: "WPA3".to_owned(),
            ..Network::default()
        };
        let kept = ["Studio 5G".to_owned()];
        let tool = Fake::new(&[]);
        assert_eq!(connect(&tool, "wlan0", &studio, None, &kept, &runtime), Ok(()));
        assert_eq!(
            tool.asked(),
            ["--wait 30 connection up id Studio 5G ifname wlan0"]
        );
        let tool = Fake::new(&[]);
        assert_eq!(
            connect(&tool, "wlan0", &studio, Some("new secret"), &kept, &runtime),
            Ok(())
        );
        let asked = tool.asked();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("--wait 30 connection up id Studio 5G ifname wlan0 passwd-file "));
        let refusing = Fake::new(&[("connection up", Err("Secrets were required"))]);
        assert!(connect(&refusing, "wlan0", &studio, Some("old secret"), &kept, &runtime).is_err());
        assert!(refusing.asked().iter().all(|request| !request.contains("delete")));
        assert_eq!(std::fs::read_dir(&runtime).unwrap().count(), 0);

        // A network that asks for a name too.
        let campus = Network {
            ssid: "eduroam".to_owned(),
            security: "WPA2 802.1X".to_owned(),
            ..Network::default()
        };
        let tool = Fake::new(&[]);
        assert!(connect(&tool, "wlan0", &campus, Some("whatever1"), &[], &runtime)
            .unwrap_err()
            .contains("cannot be given here yet"));
        assert!(tool.asked().is_empty());

        // A network the user named because it does not say its name.
        let named = Network {
            ssid: "Back room".to_owned(),
            security: "WPA2".to_owned(),
            hidden: true,
            ..Network::default()
        };
        let tool = Fake::new(&[]);
        assert_eq!(
            connect(&tool, "wlan0", &named, Some("quiet please"), &[], &runtime),
            Ok(())
        );
        assert!(tool.asked()[0].ends_with("wifi-sec.key-mgmt wpa-psk 802-11-wireless.hidden yes"));

        // Switching and leaving.
        let tool = Fake::new(&[]);
        assert_eq!(switch(&tool, false), Ok(()));
        assert_eq!(disconnect(&tool, "wlan0"), Ok(()));
        assert_eq!(
            tool.asked(),
            ["radio wifi off", "--wait 10 device disconnect wlan0"]
        );
        let _ = std::fs::remove_dir_all(&runtime);
    }

    #[test]
    fn a_password_is_handed_over_in_a_file_only_its_owner_reads() {
        use std::os::unix::fs::PermissionsExt;
        let runtime = scratch("secret");
        let secret = Secret::write(&runtime, "correct horse").unwrap();
        let details = std::fs::metadata(&secret.0).unwrap();
        assert_eq!(details.permissions().mode() & 0o777, 0o600);
        assert_eq!(
            std::fs::read_to_string(&secret.0).unwrap(),
            "802-11-wireless-security.psk:correct horse\n"
        );
        let path = secret.0.clone();
        drop(secret);
        assert!(!path.exists());
        // Where nothing can be written, it says so and nothing is left.
        assert!(Secret::write(&runtime.join("nothing"), "x").is_err());
        let _ = std::fs::remove_dir_all(&runtime);
    }
}
