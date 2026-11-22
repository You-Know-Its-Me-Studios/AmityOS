//! Settings > Network & Wi-Fi (design screenshot 31): the network the computer is
//! connected to, the connection to Amity Cloud, the Wi-Fi networks NetworkManager keeps,
//! the cable, VPNs, the proxy and the firewall.
//!
//! Everything shown is read from the system, off the interface's thread, when the page
//! opens and every three seconds while it is shown: NetworkManager through `nmcli`
//! (`amity-net`), the proxy from the session's environment file and the firewall from
//! ufw's configuration (`crate::connection`). Amity Cloud is its stand-in, which the page
//! says.

use std::{path::PathBuf, time::Instant};

use amity_net::{
    connections::{self, Cable, Details, Kept},
    Nmcli, Wifi,
};
use amity_ui::{
    controls::{dot, switch},
    icon::{emblem, wifi_signal},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, field_style, section, DropdownLook},
    surfaces::{card, panel, rows},
    text::{font, label},
    theme,
    tokens::{radius, typography},
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, space, text_editor, text_input, Column},
    Alignment, Background, Color, Element, Length, Padding, Task,
};

use super::{on_worker, outlined, CloudState};
use crate::connection::{self, Firewall, Proxy};

/// Everything the page reads at once.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub wifi: Wifi,
    /// `None` when NetworkManager could not say: what was read before is shown then.
    pub kept: Option<Vec<Kept>>,
    pub cable: Cable,
    /// How the connected network agrees on its key ("sae", "wpa-psk"; empty for none).
    pub key_management: String,
    /// The details of the Wi-Fi device's connection, read while they are shown, or why
    /// they could not be.
    pub details: Option<Result<Details, String>>,
    pub firewall: Firewall,
    pub proxy: Proxy,
}

/// Reads what the page shows; the details of the connection only when they are shown.
fn read(home: Option<PathBuf>, details: bool) -> Reading {
    let wifi = amity_net::read(&Nmcli, false);
    // By the profile it was connected with, which need not be named like the network.
    let key_management = wifi
        .profile
        .as_ref()
        .map(|profile| connections::read_key_management(&Nmcli, profile))
        .unwrap_or_default();
    let details = match (&wifi.device, &wifi.connected, details) {
        (Some(device), Some(_), true) => Some(connections::read_details(&Nmcli, device)),
        _ => None,
    };
    Reading {
        kept: connections::read_kept(&Nmcli).ok(),
        cable: connections::read_cable(&Nmcli),
        key_management,
        details,
        firewall: connection::read_firewall(),
        proxy: home.as_deref().map(connection::read_proxy).unwrap_or_default(),
        wifi,
    }
}

/// The choices of the proxy's dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyChoice {
    None,
    Manual,
}

impl std::fmt::Display for ProxyChoice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            ProxyChoice::None => "None",
            ProxyChoice::Manual => "Manual",
        })
    }
}

pub struct Model {
    reading: Option<Reading>,
    /// The number of the latest reading, and whether it has come back.
    asked: u64,
    reading_out: bool,
    showing_details: bool,
    /// The number of the latest request and what is under way.
    task: u64,
    under_way: Option<String>,
    /// What the page says under its cards, and whether it says that something failed.
    notice: Option<(String, bool)>,
    cloud: CloudState,
    /// What the last test of the connection to Amity Cloud found.
    tested: Option<Result<u128, String>>,
    testing: Option<Instant>,
    /// The proxy server being typed, while "Manual" is chosen and not yet applied.
    proxy_typed: Option<String>,
    /// A VPN being added: its name and its WireGuard configuration.
    adding_vpn: Option<(String, text_editor::Content)>,
    /// The user's home folder, when the session names one that can be used: the proxy is
    /// kept below it.
    home: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Read(u64, Option<Box<Reading>>),
    Tick,
    SwitchWifi,
    Details,
    /// A kept network's auto-join, by its profile's UUID.
    AutoJoin(String),
    /// A VPN on or off, by its profile's UUID.
    SwitchVpn(String, bool),
    AddVpn,
    VpnName(String),
    /// Enter in the VPN's name: the keyboard goes on to its configuration.
    VpnNameDone,
    VpnText(text_editor::Action),
    SaveVpn,
    CancelVpn,
    Proxy(ProxyChoice),
    ProxyServer(String),
    ApplyProxy,
    Firewall,
    Test,
    Tested(Option<Result<u128, String>>),
    Done(u64, Option<String>),
}

const PROXY_FIELD: &str = "proxy-server";
const VPN_NAME_FIELD: &str = "vpn-name";
const VPN_TEXT_FIELD: &str = "vpn-configuration";

impl Model {
    pub fn load() -> Model {
        // As on the Developer page: a home folder that is a real place, or none.
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute() && home.parent().is_some());
        Model {
            reading: None,
            asked: 0,
            reading_out: false,
            showing_details: false,
            task: 0,
            under_way: None,
            notice: None,
            cloud: CloudState::of(&amityd::provider().status()),
            tested: None,
            testing: None,
            proxy_typed: None,
            adding_vpn: None,
            home,
        }
    }

    /// What the page does when it comes into view: it reads what it shows.
    pub fn shown(&mut self) -> Task<Message> {
        self.cloud = CloudState::of(&amityd::provider().status());
        self.read()
    }

    fn read(&mut self) -> Task<Message> {
        self.asked += 1;
        self.reading_out = true;
        let asked = self.asked;
        let (home, details) = (self.home.clone(), self.showing_details);
        on_worker(
            move || Some(Box::new(read(home, details))),
            move |reading| Message::Read(asked, reading),
        )
    }

    /// Asks the system for something that takes a while; one thing at a time.
    fn ask(
        &mut self,
        saying: &str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Task<Message> {
        if self.under_way.is_some() {
            return Task::none();
        }
        self.under_way = Some(saying.to_owned());
        self.notice = None;
        self.task += 1;
        let task = self.task;
        on_worker(
            move || Some(work().err()),
            move |done: Option<Option<String>>| {
                Message::Done(
                    task,
                    done.unwrap_or_else(|| Some("The request ended unexpectedly.".to_owned())),
                )
            },
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Read(asked, reading) => {
                if asked == self.asked {
                    self.reading_out = false;
                    if let Some(mut reading) = reading.map(|reading| *reading) {
                        // Kept networks that could not be read this time are the ones
                        // read before.
                        if reading.kept.is_none() {
                            reading.kept = self.reading.as_ref().and_then(|before| before.kept.clone());
                        }
                        self.reading = Some(reading);
                    }
                }
            }
            Message::Tick => {
                // A test that has not come back after 20 seconds is given up.
                if self
                    .testing
                    .is_some_and(|started| started.elapsed().as_secs() >= 20)
                {
                    self.testing = None;
                    self.tested = Some(Err("no answer in 20 seconds".to_owned()));
                }
                if !self.reading_out && self.under_way.is_none() {
                    return self.read();
                }
            }
            Message::SwitchWifi => {
                let Some(on) = self
                    .reading
                    .as_ref()
                    .filter(|reading| reading.wifi.device.is_some())
                    .map(|reading| !reading.wifi.enabled)
                else {
                    return Task::none();
                };
                return self.ask(
                    if on {
                        "Turning Wi-Fi on…"
                    } else {
                        "Turning Wi-Fi off…"
                    },
                    move || amity_net::switch(&Nmcli, on),
                );
            }
            Message::Details => {
                self.showing_details = !self.showing_details;
                if self.showing_details {
                    return self.read();
                }
            }
            Message::AutoJoin(uuid) => {
                let Some(on) = self
                    .kept()
                    .iter()
                    .find(|kept| kept.is_wifi() && kept.uuid == uuid)
                    .map(|kept| !kept.auto_join)
                else {
                    return Task::none();
                };
                return self.ask("Changing how the network is joined…", move || {
                    connections::set_auto_join(&Nmcli, &uuid, on)
                });
            }
            Message::SwitchVpn(uuid, on) => {
                let saying = if on {
                    "Connecting the VPN…"
                } else {
                    "Disconnecting the VPN…"
                };
                return self.ask(saying, move || connections::switch_vpn(&Nmcli, &uuid, on));
            }
            Message::AddVpn => {
                if self.adding_vpn.is_none() {
                    self.adding_vpn = Some((String::new(), text_editor::Content::new()));
                    self.notice = None;
                    return iced::widget::operation::focus(VPN_NAME_FIELD);
                }
            }
            Message::VpnName(name) => {
                if let Some((typed, _)) = &mut self.adding_vpn {
                    *typed = name.chars().take(15).collect();
                }
            }
            Message::VpnNameDone => return iced::widget::operation::focus(VPN_TEXT_FIELD),
            Message::VpnText(action) => {
                if let Some((_, content)) = &mut self.adding_vpn {
                    content.perform(action);
                }
            }
            Message::CancelVpn => self.adding_vpn = None,
            Message::SaveVpn => {
                let Some((name, content)) = &self.adding_vpn else {
                    return Task::none();
                };
                let (name, text) = (name.trim().to_owned(), content.text());
                // NetworkManager names it so: a name another profile has would make two.
                let taken = self.kept().iter().any(|kept| kept.name == name);
                if let Some(problem) = connection::vpn_name_problem(&name)
                    .or_else(|| {
                        taken.then_some("A connection of that name is kept already: choose another name.")
                    })
                    .or_else(|| connection::wireguard_problem(&text))
                {
                    self.notice = Some((problem.to_owned(), true));
                    return Task::none();
                }
                let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .filter(|folder| folder.is_absolute())
                else {
                    self.notice = Some((
                        "The session has no place to hand the configuration over.".to_owned(),
                        true,
                    ));
                    return Task::none();
                };
                return self.ask("Adding the VPN…", move || {
                    connection::add_wireguard(&Nmcli, &name, &text, &runtime)
                });
            }
            Message::Proxy(choice) => {
                let current = self
                    .reading
                    .as_ref()
                    .map(|reading| reading.proxy.clone())
                    .unwrap_or_default();
                match choice {
                    ProxyChoice::None => {
                        self.proxy_typed = None;
                        if current != Proxy::None {
                            return self.save_proxy(Proxy::None);
                        }
                    }
                    ProxyChoice::Manual if self.home.is_none() => {
                        self.notice = Some((
                            "A proxy cannot be kept: the session names no home folder.".to_owned(),
                            true,
                        ));
                    }
                    ProxyChoice::Manual => {
                        let server = match current {
                            Proxy::Manual(server) => server,
                            Proxy::None => String::new(),
                        };
                        self.proxy_typed = Some(server);
                        return iced::widget::operation::focus(PROXY_FIELD);
                    }
                }
            }
            Message::ProxyServer(server) => {
                if self.proxy_typed.is_some() {
                    self.proxy_typed = Some(server.chars().take(260).collect());
                }
            }
            Message::ApplyProxy => {
                let Some(server) = self.proxy_typed.clone() else {
                    return Task::none();
                };
                if let Some(problem) = connection::proxy_problem(&server) {
                    self.notice = Some((problem.to_owned(), true));
                    return Task::none();
                }
                self.proxy_typed = None;
                return self.save_proxy(Proxy::Manual(server.trim().to_owned()));
            }
            Message::Firewall => {
                let Some(firewall) = self.reading.as_ref().map(|reading| reading.firewall) else {
                    return Task::none();
                };
                if !firewall.installed {
                    return Task::none();
                }
                let on = !firewall.enabled;
                return self.ask(
                    if on {
                        "Turning the firewall on…"
                    } else {
                        "Turning the firewall off…"
                    },
                    move || connection::switch_firewall(on),
                );
            }
            Message::Test => {
                if self.testing.is_some() {
                    return Task::none();
                }
                self.testing = Some(Instant::now());
                return on_worker(
                    || {
                        let provider = amityd::provider();
                        let started = Instant::now();
                        Some(
                            provider
                                .ask(&amityd::Request::new("Test"))
                                .map(|_| started.elapsed().as_millis())
                                .map_err(|error| error.to_string()),
                        )
                    },
                    Message::Tested,
                );
            }
            Message::Tested(found) => {
                // An answer after the test was given up is too late to say anything.
                if self.testing.take().is_none() {
                    return Task::none();
                }
                self.cloud = CloudState::of(&amityd::provider().status());
                self.tested = Some(found.unwrap_or_else(|| Err("The test ended unexpectedly.".to_owned())));
            }
            Message::Done(task, problem) => {
                if task != self.task {
                    return Task::none();
                }
                let added_vpn = self.under_way.as_deref() == Some("Adding the VPN…");
                self.under_way = None;
                match problem {
                    Some(problem) => self.notice = Some((problem, true)),
                    None if added_vpn => self.adding_vpn = None,
                    None => {}
                }
                return self.read();
            }
        }
        Task::none()
    }

    /// The networks NetworkManager keeps, as last read.
    fn kept(&self) -> &[Kept] {
        self.reading
            .as_ref()
            .and_then(|reading| reading.kept.as_deref())
            .unwrap_or_default()
    }

    fn save_proxy(&mut self, proxy: Proxy) -> Task<Message> {
        let Some(home) = self.home.clone() else {
            return Task::none();
        };
        // A reading under way read the file before: what it says of the proxy is old.
        self.asked += 1;
        self.reading_out = false;
        match connection::save_proxy(&home, &proxy) {
            Ok(()) => {
                self.notice = Some((
                    match proxy {
                        Proxy::None => "No proxy from the next sign-in on.".to_owned(),
                        Proxy::Manual(_) => {
                            "Programs started after the next sign-in go through the proxy.".to_owned()
                        }
                    },
                    false,
                ));
                if let Some(reading) = &mut self.reading {
                    reading.proxy = proxy;
                }
            }
            Err(error) => self.notice = Some((format!("The proxy could not be kept: {error}"), true)),
        }
        Task::none()
    }

    /// For the tests that press at Settings: what the page shows.
    pub fn state(&self) -> serde_json::Value {
        let reading = self.reading.as_ref();
        serde_json::json!({
            "read": reading.is_some(),
            "enabled": reading.is_some_and(|reading| reading.wifi.enabled),
            "connected": reading.and_then(|reading| reading.wifi.connected.as_ref()).map(|network| network.ssid.clone()),
            "unreachable": reading.is_some_and(|reading| reading.wifi.problem.is_some()),
            "line": reading.map(connected_line),
            "kept": reading.map(|_| self.kept().iter().filter(|kept| kept.is_wifi())
                .map(|kept| format!("{} | {}", kept.name, if kept.auto_join { "Auto-join" } else { "Ask first" }))
                .collect::<Vec<_>>()).unwrap_or_default(),
            "vpns": reading.map(|_| self.kept().iter().filter(|kept| kept.is_vpn())
                .map(|kept| format!("{} | {}", kept.name, if kept.active { "on" } else { "off" }))
                .collect::<Vec<_>>()).unwrap_or_default(),
            "cable": reading.map(|reading| cable_line(&reading.cable)),
            "proxy": reading.map(|reading| proxy_line(&reading.proxy)),
            "firewall": reading.map(|reading| firewall_line(reading.firewall)),
            "details": reading.and_then(|reading| reading.details.as_ref()).map(|details| match details {
                Ok(details) => details.address.clone(),
                Err(problem) => problem.clone(),
            }),
            "cloud": cloud_line(self),
            "busy": self.under_way,
            "notice": self.notice.as_ref().map(|(text, _)| text.clone()),
            "adding_vpn": self.adding_vpn.is_some(),
            "proxy_typed": self.proxy_typed,
        })
    }
}

/// The line under the connected network's name: "192.168.1.42 · WPA3 · 5 GHz".
fn connected_line(reading: &Reading) -> String {
    let Some(network) = &reading.wifi.connected else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(address) = &reading.wifi.address {
        parts.push(address.clone());
    }
    parts.push(connections::security_word(&reading.key_management, &network.security).to_owned());
    if !network.band().is_empty() {
        parts.push(network.band().to_owned());
    }
    parts.join(" · ")
}

fn cable_line(cable: &Cable) -> String {
    match cable {
        Cable::None => "No Ethernet port".to_owned(),
        Cable::Unplugged => "Cable not connected".to_owned(),
        Cable::Waiting => "Cable connected, not in use".to_owned(),
        Cable::Connected(Some(address)) => format!("Connected · {address}"),
        Cable::Connected(None) => "Connected".to_owned(),
        Cable::Unmanaged => "Not managed by NetworkManager".to_owned(),
    }
}

fn proxy_line(proxy: &Proxy) -> String {
    match proxy {
        Proxy::None => "Off".to_owned(),
        Proxy::Manual(server) => server.clone(),
    }
}

fn firewall_line(firewall: Firewall) -> String {
    match (firewall.installed, firewall.enabled) {
        (false, _) => "No firewall is installed".to_owned(),
        (true, true) => "Blocks incoming connections".to_owned(),
        (true, false) => "Off: incoming connections are not blocked".to_owned(),
    }
}

/// The line under "Amity Cloud connection": its state, and what the last test found.
fn cloud_line(model: &Model) -> String {
    let state = match model.cloud {
        CloudState::Connected => "Reachable",
        other => other.label(),
    };
    match &model.tested {
        _ if model.testing.is_some() => format!("{state} · testing…"),
        Some(Ok(milliseconds)) if *milliseconds < 1 => format!("{state} · answered in less than 1 ms"),
        Some(Ok(milliseconds)) => format!("{state} · answered in {milliseconds} ms"),
        Some(Err(problem)) => format!("{state} · {problem}"),
        None => state.to_owned(),
    }
}

/// A caption with its value under it: "Signal", "Excellent".
fn figure<'a>(caption: &'static str, value: String) -> Element<'a, Message> {
    column![
        label(caption, typography::SMALL.size(12.0, 16.0)).color(theme::muted()),
        space().height(2),
        label(value, typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::text()),
    ]
    .into()
}

/// The card of the network the computer is connected to, or what stands in its place.
fn connected_card<'a>(model: &'a Model) -> Element<'a, Message> {
    let reading = model.reading.as_ref();
    let wifi = reading.map(|reading| &reading.wifi);
    let tile = container(wifi_signal(
        wifi.and_then(|wifi| wifi.connected.as_ref())
            .map_or(3, |network| network.arcs()),
        true,
        24.0,
        theme::accent_soft(),
    ))
    .width(48)
    .height(48)
    .center_x(48)
    .center_y(48)
    .style(|_| {
        panel(
            theme::tinted(theme::accent().color(), 22),
            Color::TRANSPARENT,
            12.0,
        )
    });
    let mut content = row![tile, space().width(20)].align_y(Alignment::Center);
    match wifi.and_then(|wifi| wifi.connected.as_ref()) {
        Some(network) => {
            let reading = reading.expect("a connected network comes from a reading");
            let name = row![
                label(network.ssid.clone(), typography::LABEL_STRONG.size(17.0, 24.0))
                    .color(theme::text())
                    .nudge(-1.5),
                space().width(10),
                container(dot(theme::success(), 7.0)).padding(Padding {
                    bottom: 3.0,
                    ..Padding::ZERO
                }),
                space().width(7),
                label("Connected", typography::LABEL.size(12.0, 16.0))
                    .color(theme::success_text())
                    .nudge(-1.5),
            ]
            .align_y(Alignment::Center);
            content = content
                .push(
                    column![
                        name,
                        label(connected_line(reading), typography::CODE.size(13.0, 18.0))
                            .color(theme::muted()),
                    ]
                    .width(Length::Fill),
                )
                // The figures begin at fixed places before Details, whatever their words.
                .push(
                    container(figure(
                        "Signal",
                        connections::signal_word(network.signal).to_owned(),
                    ))
                    .width(94),
                )
                .push(container(figure("Link speed", network.speed())).width(81.5))
                .push(outlined("Details", 36.0).on_press(Message::Details));
        }
        None => {
            let (title, line) = match wifi {
                None => ("Reading…", String::new()),
                Some(wifi) if wifi.problem.is_some() => {
                    ("Not connected", "NetworkManager cannot be asked".to_owned())
                }
                Some(wifi) if wifi.device.is_none() => {
                    ("No Wi-Fi", "This computer has no Wi-Fi device".to_owned())
                }
                Some(wifi) if !wifi.enabled => ("Wi-Fi is off", String::new()),
                Some(wifi) => (
                    "Not connected",
                    match wifi.others.len() {
                        0 => "No network is in reach".to_owned(),
                        1 => "1 network in reach: choose it with the Wi-Fi symbol on the taskbar".to_owned(),
                        count => format!(
                            "{count} networks in reach: choose one with the Wi-Fi symbol on the taskbar"
                        ),
                    },
                ),
            };
            content = content.push(
                column![
                    label(title, typography::LABEL_STRONG.size(17.0, 24.0)).color(theme::text()),
                    label(line, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
                ]
                .width(Length::Fill),
            );
        }
    }
    // Its corners are rounder than other cards' (screenshot 31).
    container(
        container(content.push(space().width(20)))
            .width(Length::Fill)
            .height(84)
            .padding(Padding {
                left: 20.0,
                ..Padding::ZERO
            })
            .align_y(Vertical::Center),
    )
    .padding(1)
    .width(Length::Fill)
    .style(|_| panel(theme::raised(), theme::hairline(), 16.0))
    .into()
}

/// The details of the connection, under its card while they are shown.
fn details_card<'a>(details: Option<&'a Result<Details, String>>) -> Element<'a, Message> {
    let item = |caption: &'static str, value: String| -> Element<'a, Message> {
        row![
            label(caption, typography::SMALL.size(13.0, 18.0))
                .color(theme::muted())
                .width(160),
            label(
                if value.is_empty() { "–".to_owned() } else { value },
                typography::CODE.size(13.0, 18.0)
            )
            .color(theme::text()),
        ]
        .align_y(Alignment::Center)
        .height(32)
        .into()
    };
    let content: Column<'a, Message> = match details {
        Some(Err(problem)) => column![item("Details", problem.clone())],
        Some(Ok(details)) => column![
            item("IPv4 address", details.address.clone()),
            item("Router", details.gateway.clone()),
            item("DNS servers", details.dns.join(", ")),
            item("IPv6 address", details.address6.clone()),
            item("Hardware address", details.hardware.clone()),
        ],
        None => column![item("Details", "Reading…".to_owned())],
    };
    card(
        container(content)
            .width(Length::Fill)
            .padding(Padding::from([8.0, 20.0])),
    )
    .width(Length::Fill)
    .into()
}

/// The card of the connection to Amity Cloud.
fn cloud_card<'a>(model: &'a Model) -> Element<'a, Message> {
    let (dot_colour, text_colour) = match model.cloud {
        CloudState::Connected => (theme::success(), theme::success_text()),
        other => other.colors(),
    };
    // The card through which Amity reports something (design system 8.3, 8.5).
    container(
        container(
            row![
                emblem(26.0),
                space().width(17),
                column![
                    label("Amity Cloud connection", typography::LABEL.size(14.0, 20.0)).color(theme::text()),
                    row![
                        dot(dot_colour, 6.0),
                        space().width(8),
                        label(cloud_line(model), typography::LABEL.weight(400).size(13.0, 18.0))
                            .color(text_colour),
                    ]
                    .align_y(Alignment::Center),
                ]
                .width(Length::Fill),
                outlined("Test", 32.0).on_press_maybe(model.testing.is_none().then_some(Message::Test)),
                space().width(19),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(63)
        .padding(Padding {
            left: 19.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center),
    )
    .padding(1)
    .width(Length::Fill)
    // Fainter than the accent card of 23 and 38: the accent at 7%, `violet_mid` at 30%.
    .style(|_| {
        let edge = Color {
            a: 0.30,
            ..theme::accent_mid()
        };
        panel(theme::tinted(theme::accent().color(), 7), edge, radius::CARD)
    })
    .into()
}

/// The Wi-Fi networks NetworkManager keeps, and whether it joins each by itself.
fn kept_card<'a>(model: &'a Model) -> Element<'a, Message> {
    let reading = model.reading.as_ref();
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    for kept in model.kept().iter().filter(|kept| kept.is_wifi()) {
        let way = pressable(
            label(
                if kept.auto_join { "Auto-join" } else { "Ask first" },
                typography::SMALL.size(12.0, 16.0),
            )
            .color(theme::muted()),
        )
        .padding(Padding::from([4.0, 6.0]))
        .on_press_maybe(
            model
                .under_way
                .is_none()
                .then(|| Message::AutoJoin(kept.uuid.clone())),
        )
        .style(|status| {
            if status.hovered || status.pressed {
                Appearance::filled(theme::hover_fill(), radius::SMALL)
            } else {
                Appearance::clear(radius::SMALL)
            }
        });
        items.push(
            container(
                row![
                    label(kept.name.clone(), typography::LABEL.weight(400).size(14.0, 20.0))
                        .color(theme::text()),
                    space().width(Length::Fill),
                    way,
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(41)
            .padding(Padding {
                left: 16.0,
                right: 9.5,
                ..Padding::ZERO
            })
            .align_y(Vertical::Center)
            .into(),
        );
    }
    if items.is_empty() {
        let words = if reading.is_some() {
            "NetworkManager keeps no Wi-Fi network yet."
        } else {
            "Reading…"
        };
        items.push(
            container(label(words, typography::SMALL.size(13.0, 18.0)).color(theme::muted()))
                .height(41)
                .padding(Padding {
                    left: 16.0,
                    ..Padding::ZERO
                })
                .align_y(Vertical::Center)
                .into(),
        );
    }
    card(rows(items)).width(Length::Fill).into()
}

/// A row of the connections card: a title, a line under it, a control at the right.
fn setting_row<'a>(
    title: &str,
    line: &str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        row![
            column![
                label(title, typography::LABEL.weight(400).size(14.0, 19.0)).color(theme::text()),
                label(line, typography::SMALL.size(12.0, 17.0)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            control.into(),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(54)
    .padding(Padding::from([0.0, 15.5]))
    .align_y(Vertical::Center)
    .into()
}

/// The cable, VPNs, the proxy and the firewall.
fn connections_card<'a>(model: &'a Model) -> Element<'a, Message> {
    let reading = model.reading.as_ref();
    let free = model.under_way.is_none();
    let vpns: Vec<&Kept> = model.kept().iter().filter(|kept| kept.is_vpn()).collect();
    let vpn_line = match vpns.len() {
        0 => "None set up".to_owned(),
        _ => match vpns.iter().find(|vpn| vpn.active) {
            Some(active) => format!("{} connected", active.name),
            None => format!("{} set up", vpns.len()),
        },
    };
    let proxy = reading.map(|reading| reading.proxy.clone()).unwrap_or_default();
    let choice = if model.proxy_typed.is_some() || matches!(proxy, Proxy::Manual(_)) {
        ProxyChoice::Manual
    } else {
        ProxyChoice::None
    };
    let firewall = reading.map(|reading| reading.firewall).unwrap_or_default();
    let look = DropdownLook {
        height: 30.0,
        ..DropdownLook::default()
    };
    let mut items: Vec<Element<'a, Message>> = vec![
        setting_row(
            "Ethernet",
            &reading
                .map(|reading| cable_line(&reading.cable))
                .unwrap_or_default(),
            space(),
        ),
        setting_row(
            "VPN",
            &vpn_line,
            outlined("Add VPN", 32.0)
                .on_press_maybe((free && model.adding_vpn.is_none()).then_some(Message::AddVpn)),
        ),
    ];
    for vpn in vpns {
        items.push(setting_row(
            &vpn.name,
            if vpn.kind == "wireguard" {
                "WireGuard"
            } else {
                "VPN"
            },
            switch(vpn.active)
                .on_press_maybe(free.then(|| Message::SwitchVpn(vpn.uuid.clone(), !vpn.active))),
        ));
    }
    items.push(setting_row(
        "Proxy",
        &proxy_line(&proxy),
        dropdown_with(
            look,
            &[ProxyChoice::None, ProxyChoice::Manual],
            Some(choice),
            Message::Proxy,
        ),
    ));
    if let Some(server) = &model.proxy_typed {
        items.push(
            container(
                row![
                    text_input("proxy.example.org:3128", server)
                        .id(PROXY_FIELD)
                        .on_input(Message::ProxyServer)
                        .on_submit(Message::ApplyProxy)
                        .font(font(typography::CODE.size(13.0, 18.0)))
                        .size(13)
                        .padding(Padding::from([6.0, 10.0]))
                        .style(|_, status| field_style(status)),
                    space().width(10),
                    outlined("Apply", 32.0).on_press(Message::ApplyProxy),
                ]
                .align_y(Alignment::Center),
            )
            .height(54)
            .padding(Padding::from([0.0, 18.0]))
            .align_y(Vertical::Center)
            .into(),
        );
    }
    items.push(setting_row(
        "Firewall",
        &firewall_line(firewall),
        switch(firewall.enabled).on_press_maybe((firewall.installed && free).then_some(Message::Firewall)),
    ));
    card(rows(items)).width(Length::Fill).into()
}

/// The card for a VPN being added: a name and a pasted WireGuard configuration.
fn vpn_card<'a>(name: &'a str, content: &'a text_editor::Content, free: bool) -> Element<'a, Message> {
    card(
        column![
            label("Add a WireGuard VPN", typography::LABEL.size(14.0, 20.0)).color(theme::text()),
            label(
                "Paste the configuration your VPN's provider gave you. Ctrl+Enter adds it.",
                typography::SMALL.size(13.0, 18.0)
            )
            .color(theme::muted()),
            space().height(10),
            text_input("Name, as office or home-vpn", name)
                .id(VPN_NAME_FIELD)
                .on_input(Message::VpnName)
                .on_submit(Message::VpnNameDone)
                .size(13)
                .padding(Padding::from([7.0, 10.0]))
                .style(|_, status| field_style(status)),
            space().height(8),
            text_editor(content)
                .id(VPN_TEXT_FIELD)
                .placeholder("[Interface]\nPrivateKey = …\n\n[Peer]\n…")
                .on_action(Message::VpnText)
                // Ctrl+Enter adds the VPN, as "Add" does.
                .key_binding(|press| {
                    let enter = matches!(
                        press.key,
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                    );
                    if enter && press.modifiers.command() {
                        Some(text_editor::Binding::Custom(Message::SaveVpn))
                    } else {
                        text_editor::Binding::from_key_press(press)
                    }
                })
                .font(font(typography::CODE.size(12.0, 17.0)))
                .size(12)
                .height(150)
                .padding(10)
                .style(|_, _| text_editor::Style {
                    background: Background::Color(theme::sunken()),
                    border: iced::Border {
                        color: theme::control_border(),
                        width: 1.0,
                        radius: radius::SMALL.into(),
                    },
                    placeholder: theme::muted(),
                    value: theme::text(),
                    selection: theme::selection_strong(),
                }),
            space().height(10),
            row![
                space().width(Length::Fill),
                outlined("Cancel", 32.0).on_press(Message::CancelVpn),
                space().width(8),
                outlined("Add", 32.0).on_press_maybe(free.then_some(Message::SaveVpn)),
            ],
        ]
        .padding(16),
    )
    .width(Length::Fill)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let enabled = model.reading.as_ref().is_some_and(|reading| reading.wifi.enabled);
    let has_device = model
        .reading
        .as_ref()
        .is_some_and(|reading| reading.wifi.device.is_some());
    let header = row![
        container(crate::page_title("Network & Wi-Fi")).width(Length::Fill),
        row![
            label("Wi-Fi", typography::LABEL.weight(400).size(14.0, 20.0)).color(theme::body()),
            switch(enabled)
                .on_press_maybe((has_device && model.under_way.is_none()).then_some(Message::SwitchWifi)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    ]
    .align_y(Alignment::Center)
    .height(36);

    let mut page = column![header, space().height(20), connected_card(model)];
    if model.showing_details
        && model
            .reading
            .as_ref()
            .is_some_and(|reading| reading.wifi.connected.is_some())
    {
        page = page.push(space().height(12)).push(details_card(
            model
                .reading
                .as_ref()
                .and_then(|reading| reading.details.as_ref()),
        ));
    }
    page = page.push(space().height(20)).push(cloud_card(model));

    let left = column![
        container(section("Known networks")).height(16),
        space().height(10),
        kept_card(model),
    ]
    .width(Length::FillPortion(1));
    let mut right = column![
        container(section("Connections & security")).height(16),
        space().height(10),
        connections_card(model),
    ]
    .width(Length::FillPortion(1));
    if let Some((name, content)) = &model.adding_vpn {
        right = right
            .push(space().height(12))
            .push(vpn_card(name, content, model.under_way.is_none()));
    }
    page = page
        .push(space().height(20))
        .push(row![left, space().width(20), right]);

    let note = match (&model.under_way, &model.notice) {
        (Some(busy), _) => Some((busy.clone(), false)),
        (None, Some((text, failed))) => Some((text.clone(), *failed)),
        (None, None) => None,
    };
    if let Some((text, failed)) = note {
        page = page.push(space().height(14)).push(
            label(text, typography::SMALL.size(13.0, 18.0)).color(if failed {
                theme::warning()
            } else {
                theme::body()
            }),
        );
    }
    page.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, security: &str, signal: u8) -> amity_net::Network {
        amity_net::Network {
            ssid: name.to_owned(),
            security: security.to_owned(),
            signal,
            frequency: 5180,
            rate: 1201,
            in_use: true,
            hidden: false,
        }
    }

    #[test]
    fn the_lines_say_what_the_system_says() {
        let reading = Reading {
            wifi: Wifi {
                device: Some("wlan0".to_owned()),
                enabled: true,
                connected: Some(network("Studio", "WPA2 WPA3", 90)),
                address: Some("192.168.1.42".to_owned()),
                ..Wifi::default()
            },
            key_management: "sae".to_owned(),
            ..Reading::default()
        };
        assert_eq!(connected_line(&reading), "192.168.1.42 · WPA3 · 5 GHz");
        assert_eq!(cable_line(&Cable::Unplugged), "Cable not connected");
        assert_eq!(
            cable_line(&Cable::Connected(Some("10.0.0.2".to_owned()))),
            "Connected · 10.0.0.2"
        );
        assert_eq!(cable_line(&Cable::None), "No Ethernet port");
        assert_eq!(proxy_line(&Proxy::None), "Off");
        assert_eq!(
            firewall_line(Firewall {
                installed: true,
                enabled: true
            }),
            "Blocks incoming connections"
        );
        assert_eq!(firewall_line(Firewall::default()), "No firewall is installed");
    }

    #[test]
    fn the_cloud_is_named_for_what_answers() {
        let mut model = Model::load();
        model.cloud = CloudState::StandIn;
        assert_eq!(cloud_line(&model), "Stand-in");
        model.tested = Some(Ok(0));
        assert_eq!(cloud_line(&model), "Stand-in · answered in less than 1 ms");
        model.cloud = CloudState::Connected;
        model.tested = Some(Ok(118));
        assert_eq!(cloud_line(&model), "Reachable · answered in 118 ms");
        model.cloud = CloudState::Offline;
        model.tested = Some(Err("Amity Cloud cannot be reached.".to_owned()));
        assert_eq!(cloud_line(&model), "Offline · Amity Cloud cannot be reached.");
    }

    #[test]
    fn one_request_at_a_time_and_late_answers_are_not_taken() {
        let mut model = Model::load();
        model.reading = Some(Reading {
            wifi: Wifi {
                device: Some("wlan0".to_owned()),
                enabled: true,
                ..Wifi::default()
            },
            ..Reading::default()
        });
        let _ = model.update(Message::SwitchWifi);
        assert_eq!(model.under_way.as_deref(), Some("Turning Wi-Fi off…"));
        let first = model.task;
        // While it is under way nothing else is asked.
        let _ = model.update(Message::Firewall);
        assert_eq!(model.task, first);
        // An answer of another request is not taken; this one's is.
        let _ = model.update(Message::Done(first + 7, Some("no".to_owned())));
        assert!(model.under_way.is_some());
        let _ = model.update(Message::Done(
            first,
            Some("Wi-Fi could not be switched.".to_owned()),
        ));
        assert!(model.under_way.is_none());
        assert_eq!(
            model.notice,
            Some(("Wi-Fi could not be switched.".to_owned(), true))
        );
        // A reading that comes back late is not taken either.
        let asked = model.asked;
        let _ = model.update(Message::Read(asked.wrapping_sub(1), Some(Box::default())));
        assert!(model.reading.as_ref().unwrap().wifi.enabled);
    }

    #[test]
    fn a_proxy_server_is_checked_before_it_is_kept() {
        let mut model = Model::load();
        model.home = Some(std::env::temp_dir().join(format!("amity-network-page-{}", std::process::id())));
        let _ = model.update(Message::Proxy(ProxyChoice::Manual));
        assert_eq!(model.proxy_typed.as_deref(), Some(""));
        let _ = model.update(Message::ProxyServer("not a server".to_owned()));
        let _ = model.update(Message::ApplyProxy);
        assert!(model.notice.as_ref().is_some_and(|(_, failed)| *failed));
        assert!(model.proxy_typed.is_some());
        let _ = std::fs::remove_dir_all(model.home.as_ref().unwrap());
        // Without a home folder nothing can be kept, and that is said.
        model.home = None;
        model.proxy_typed = None;
        let _ = model.update(Message::Proxy(ProxyChoice::Manual));
        assert!(
            model.proxy_typed.is_none()
                && model
                    .notice
                    .as_ref()
                    .is_some_and(|(text, _)| text.contains("home"))
        );
    }
}
