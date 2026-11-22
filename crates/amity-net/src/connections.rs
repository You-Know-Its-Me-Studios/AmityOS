//! What Settings > Network & Wi-Fi shows besides the networks in reach (design screenshot
//! 31): the networks NetworkManager keeps and whether it joins them by itself, the
//! cable, the VPNs it keeps, and the details of a device's connection. All of it is
//! asked of NetworkManager through `nmcli`, as for the Wi-Fi picker.

use crate::{fields, Tool};

/// A connection NetworkManager keeps, from `nmcli -t -f NAME,UUID,TYPE,AUTOCONNECT,ACTIVE
/// connection show`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    /// What NetworkManager knows it by: names need not be unique, this is.
    pub uuid: String,
    /// NetworkManager's word for its kind: "802-11-wireless", "802-3-ethernet", "vpn",
    /// "wireguard", ...
    pub kind: String,
    /// Whether NetworkManager joins it by itself when it is in reach.
    pub auto_join: bool,
    /// Whether it is in use now.
    pub active: bool,
}

impl Kept {
    pub fn is_wifi(&self) -> bool {
        self.kind == "802-11-wireless"
    }

    pub fn is_vpn(&self) -> bool {
        self.kind == "vpn" || self.kind == "wireguard"
    }
}

/// The connections of `nmcli -t -f NAME,UUID,TYPE,AUTOCONNECT,ACTIVE connection show`, in
/// the order NetworkManager lists them (the ones in use first, then the ones used most
/// recently).
pub fn kept(shown: &str) -> Vec<Kept> {
    shown
        .lines()
        .take(2000)
        .filter_map(|line| {
            let fields = fields(line);
            match fields.as_slice() {
                [name, uuid, kind, auto_join, active] if !name.is_empty() && !uuid.is_empty() => Some(Kept {
                    name: name.clone(),
                    uuid: uuid.clone(),
                    kind: kind.clone(),
                    auto_join: auto_join == "yes",
                    active: active == "yes",
                }),
                _ => None,
            }
        })
        .collect()
}

/// The connections NetworkManager keeps.
pub fn read_kept(tool: &dyn Tool) -> Result<Vec<Kept>, String> {
    tool.run(&[
        "-t",
        "-f",
        "NAME,UUID,TYPE,AUTOCONNECT,ACTIVE",
        "connection",
        "show",
    ])
    .map(|shown| kept(&shown))
}

/// Has NetworkManager join a kept network by itself, or wait until it is asked.
pub fn set_auto_join(tool: &dyn Tool, uuid: &str, on: bool) -> Result<(), String> {
    tool.run(&[
        "connection",
        "modify",
        "uuid",
        uuid,
        "connection.autoconnect",
        if on { "yes" } else { "no" },
    ])
    .map(drop)
}

/// Starts or stops a kept VPN.
pub fn switch_vpn(tool: &dyn Tool, uuid: &str, on: bool) -> Result<(), String> {
    tool.run(&[
        "--wait",
        "30",
        "connection",
        if on { "up" } else { "down" },
        "uuid",
        uuid,
    ])
    .map(drop)
}

/// The computer's cable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Cable {
    /// The computer has no Ethernet port that NetworkManager knows (or NetworkManager
    /// could not be asked).
    #[default]
    None,
    /// No cable is plugged in.
    Unplugged,
    /// A cable is plugged in, and the computer is not connected through it (yet).
    Waiting,
    /// Connected through the cable, with this address.
    Connected(Option<String>),
    /// NetworkManager leaves the port to something else.
    Unmanaged,
}

/// The first Ethernet device of `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device
/// status` and its state; one that is connected before others.
pub fn ethernet(status: &str) -> Option<(String, String)> {
    let devices: Vec<(String, String)> = status
        .lines()
        .filter_map(|line| {
            let fields = fields(line);
            match fields.as_slice() {
                [device, kind, state, ..] if kind == "ethernet" && !device.is_empty() => {
                    Some((device.clone(), state.clone()))
                }
                _ => None,
            }
        })
        .collect();
    devices
        .iter()
        .find(|(_, state)| state.starts_with("connected"))
        .or(devices.first())
        .cloned()
}

/// What the computer's cable is doing.
pub fn read_cable(tool: &dyn Tool) -> Cable {
    let Ok(status) = tool.run(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"]) else {
        return Cable::None;
    };
    match ethernet(&status) {
        None => Cable::None,
        Some((device, state)) => match state.as_str() {
            "unavailable" => Cable::Unplugged,
            "unmanaged" => Cable::Unmanaged,
            state if state.starts_with("connected") && !state.contains("connecting") => {
                let address = tool
                    .run(&["-t", "-f", "IP4.ADDRESS", "device", "show", &device])
                    .ok()
                    .and_then(|shown| crate::address(&shown));
                Cable::Connected(address)
            }
            _ => Cable::Waiting,
        },
    }
}

/// The details of a device's connection, from `nmcli -t -f
/// GENERAL.HWADDR,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,IP6.ADDRESS device show DEVICE`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// The IPv4 address with the length of its network: "192.168.1.42/24".
    pub address: String,
    pub gateway: String,
    pub dns: Vec<String>,
    /// The first IPv6 address that is not a link's own, with its length.
    pub address6: String,
    /// The device's hardware address: "3C:22:FB:10:4A:91".
    pub hardware: String,
}

pub fn details(shown: &str) -> Details {
    let mut found = Details::default();
    let mut link_local = String::new();
    for line in shown.lines().take(500) {
        // A field's name and its value: the value keeps its own colons (IPv6, hardware).
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.replace("\\:", ":").replace("\\\\", "\\").trim().to_owned();
        if value.is_empty() || value == "--" {
            continue;
        }
        let name = name.split('[').next().unwrap_or(name);
        match name {
            "GENERAL.HWADDR" => found.hardware = value,
            "IP4.ADDRESS" if found.address.is_empty() => found.address = value,
            "IP4.GATEWAY" => found.gateway = value,
            "IP4.DNS" if found.dns.len() < 4 => found.dns.push(value),
            "IP6.ADDRESS" => {
                if value.to_ascii_lowercase().starts_with("fe80") {
                    if link_local.is_empty() {
                        link_local = value;
                    }
                } else if found.address6.is_empty() {
                    found.address6 = value;
                }
            }
            _ => {}
        }
    }
    if found.address6.is_empty() {
        found.address6 = link_local;
    }
    found
}

/// The details of a device's connection now.
pub fn read_details(tool: &dyn Tool, device: &str) -> Result<Details, String> {
    tool.run(&[
        "-t",
        "-f",
        "GENERAL.HWADDR,IP4.ADDRESS,IP4.GATEWAY,IP4.DNS,IP6.ADDRESS",
        "device",
        "show",
        device,
    ])
    .map(|shown| details(&shown))
}

/// How a kept Wi-Fi network agrees on its key, as NetworkManager says it
/// (`802-11-wireless-security.key-mgmt`: "sae", "wpa-psk", ...); empty when it has no
/// security.
pub fn read_key_management(tool: &dyn Tool, name: &str) -> String {
    tool.run(&[
        "-t",
        "-f",
        "802-11-wireless-security.key-mgmt",
        "connection",
        "show",
        "id",
        name,
    ])
    .ok()
    .and_then(|shown| {
        shown
            .lines()
            .find_map(|line| line.split_once(':').map(|(_, value)| value.trim().to_owned()))
    })
    .unwrap_or_default()
}

/// The word for what secures a connection, from its key management or, without one,
/// from what the network offers: "WPA3", "WPA2", "WPA3 Enterprise", "Enhanced Open",
/// "WEP", "Open".
pub fn security_word(key_management: &str, offered: &str) -> &'static str {
    match key_management {
        "sae" => "WPA3",
        "wpa-psk" => "WPA2",
        "wpa-eap-suite-b-192" => "WPA3 Enterprise",
        "wpa-eap" | "ieee8021x" => "WPA2 Enterprise",
        "owe" => "Enhanced Open",
        "none" => "WEP",
        _ => {
            let offers = |what: &str| offered.split_whitespace().any(|word| word == what);
            if offered.trim().is_empty() {
                "Open"
            } else if offered.contains("802.1X") {
                "WPA2 Enterprise"
            } else if offers("WPA3") && !offers("WPA2") {
                "WPA3"
            } else if offers("WPA2") || offers("WPA3") {
                "WPA2"
            } else if offers("WPA1") || offers("WPA") {
                "WPA"
            } else if offers("WEP") {
                "WEP"
            } else {
                "Secured"
            }
        }
    }
}

/// The word for a network's strength from 0 to 100.
pub fn signal_word(signal: u8) -> &'static str {
    match signal {
        75..=u8::MAX => "Excellent",
        50..=74 => "Good",
        25..=49 => "Fair",
        _ => "Weak",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_connections_and_what_they_are() {
        let shown = "Studio 5G:u1:802-11-wireless:yes:yes\n\
                     Wired connection 1:u2:802-3-ethernet:yes:no\n\
                     Cafe\\: Guest:u3:802-11-wireless:no:no\n\
                     office:u4:wireguard:no:no\n\
                     work:u5:vpn:yes:no\n\
                     lo:u6:loopback:no:yes\n\
                     no uuid::802-11-wireless:no:no\n\
                     \n";
        let all = kept(shown);
        assert_eq!(all.len(), 6);
        let wifi: Vec<_> = all.iter().filter(|kept| kept.is_wifi()).collect();
        assert_eq!(wifi.len(), 2);
        assert_eq!(wifi[0].name, "Studio 5G");
        assert!(wifi[0].auto_join && wifi[0].active);
        assert_eq!(
            (wifi[1].name.as_str(), wifi[1].uuid.as_str()),
            ("Cafe: Guest", "u3")
        );
        assert!(!wifi[1].auto_join && !wifi[1].active);
        let vpns: Vec<_> = all
            .iter()
            .filter(|kept| kept.is_vpn())
            .map(|kept| kept.name.as_str())
            .collect();
        assert_eq!(vpns, ["office", "work"]);
    }

    #[test]
    fn the_cable() {
        assert_eq!(
            ethernet("wlan0:wifi:connected:Home\nlo:loopback:unmanaged:\n"),
            None
        );
        assert_eq!(
            ethernet("enp3s0:ethernet:unavailable:\nenp4s0:ethernet:connected:Wired 1\n"),
            Some(("enp4s0".to_owned(), "connected".to_owned()))
        );
        assert_eq!(
            ethernet("enp3s0:ethernet:unavailable:\n"),
            Some(("enp3s0".to_owned(), "unavailable".to_owned()))
        );
    }

    #[test]
    fn details_of_a_connection() {
        let shown = "GENERAL.HWADDR:3C\\:22\\:FB\\:10\\:4A\\:91\n\
                     IP4.ADDRESS[1]:192.168.1.42/24\n\
                     IP4.GATEWAY:192.168.1.1\n\
                     IP4.DNS[1]:192.168.1.1\n\
                     IP4.DNS[2]:9.9.9.9\n\
                     IP6.ADDRESS[1]:fe80\\:\\:1/64\n\
                     IP6.ADDRESS[2]:2001\\:db8\\:\\:42/64\n";
        let found = details(shown);
        assert_eq!(found.hardware, "3C:22:FB:10:4A:91");
        assert_eq!(found.address, "192.168.1.42/24");
        assert_eq!(found.gateway, "192.168.1.1");
        assert_eq!(found.dns, ["192.168.1.1", "9.9.9.9"]);
        assert_eq!(found.address6, "2001:db8::42/64");
        // Only a link's own address: that one.
        assert_eq!(
            details("IP6.ADDRESS[1]:fe80\\:\\:1/64\nIP4.GATEWAY:--\n").address6,
            "fe80::1/64"
        );
        assert_eq!(details("IP4.GATEWAY:--\n").gateway, "");
    }

    #[test]
    fn words_for_security_and_strength() {
        assert_eq!(security_word("sae", "WPA2 WPA3"), "WPA3");
        assert_eq!(security_word("wpa-psk", "WPA2 WPA3"), "WPA2");
        assert_eq!(security_word("", ""), "Open");
        assert_eq!(security_word("", "WPA3"), "WPA3");
        assert_eq!(security_word("", "WPA1 WPA2"), "WPA2");
        assert_eq!(security_word("", "WPA2 802.1X"), "WPA2 Enterprise");
        assert_eq!(security_word("owe", ""), "Enhanced Open");
        assert_eq!(signal_word(90), "Excellent");
        assert_eq!(signal_word(60), "Good");
        assert_eq!(signal_word(30), "Fair");
        assert_eq!(signal_word(5), "Weak");
    }
}
