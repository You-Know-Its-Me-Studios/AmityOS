//! Settings > Updates (design screenshot 37): the running version and when updates were
//! last looked for, a new version with its notes (download and install it, or have it
//! installed tonight), installing updates automatically, the channel, and what was
//! installed.
//!
//! Looking for and installing updates is systemd's update service (`crate::updates`);
//! what is chosen is kept in `updates.json`, where the shell finds a scheduled or
//! automatic install.

use std::time::{SystemTime, UNIX_EPOCH};

use amity_config::Settings as _;
use amity_ui::{
    controls::switch,
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, section, DropdownLook},
    surfaces::{card, panel, rows},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, space, stack, text::Wrapping, Column},
    Alignment, Background, Color, Element, Length, Padding, Task,
};

use super::on_worker;
use crate::updates::{self, Notes};

const CARD_FILL: Color = Color::from_rgb(0x1A as f32 / 255.0, 0x16 as f32 / 255.0, 0x40 as f32 / 255.0);
const CARD_BORDER: Color = Color::from_rgb(0x4A as f32 / 255.0, 0x3F as f32 / 255.0, 0x80 as f32 / 255.0);
const TILE: Color = Color::from_rgb(0x36 as f32 / 255.0, 0x27 as f32 / 255.0, 0x6E as f32 / 255.0);
const TAG: Color = Color::from_rgb(0x2B as f32 / 255.0, 0x28 as f32 / 255.0, 0x4F as f32 / 255.0);
const TAG_TEXT: Color = Color::from_rgb(0xE4 as f32 / 255.0, 0xE1 as f32 / 255.0, 0xF7 as f32 / 255.0);
const VIOLET: Color = Color::from_rgb(0x8B as f32 / 255.0, 0x5C as f32 / 255.0, 0xF6 as f32 / 255.0);
const OUTLINE: Color = Color::from_rgb(0x3E as f32 / 255.0, 0x3B as f32 / 255.0, 0x5E as f32 / 255.0);

/// A channel in the dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel(pub &'static str);

impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut letters = self.0.chars();
        match letters.next() {
            Some(first) => write!(f, "{}{}", first.to_uppercase(), letters.as_str()),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Default)]
pub struct Model {
    version: Option<String>,
    settings: amity_config::Updates,
    checking: bool,
    installing: bool,
    notes: Option<Result<Notes, String>>,
    problem: Option<String>,
    notice: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Check,
    Checked(Option<Result<Option<String>, String>>),
    NotesRead(String, Option<Result<Notes, String>>),
    Install,
    Installed(Option<Result<(), String>>),
    Schedule,
    Restart,
    SwitchAuto,
    ChooseChannel(Channel),
    FullNotes,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// The next 03:00 of the computer's clock, in seconds since 1970.
fn tonight(now: u64) -> u64 {
    // SAFETY: localtime_r and mktime only read and write the struct they are given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = now as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return now + 6 * 3600;
        }
        tm.tm_hour = 3;
        tm.tm_min = 0;
        tm.tm_sec = 0;
        let mut at = libc::mktime(&mut tm) as u64;
        if at <= now {
            at += 86400;
        }
        at
    }
}

/// "6 Nov"
fn day_words(time: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // SAFETY: localtime_r only writes into the struct it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = time as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return String::new();
        }
        format!("{} {}", tm.tm_mday, MONTHS[tm.tm_mon.clamp(0, 11) as usize])
    }
}

impl Model {
    pub fn load() -> Model {
        let os_release = std::fs::read_to_string(
            std::env::var_os("AMITY_OS_RELEASE").unwrap_or_else(|| "/etc/os-release".into()),
        )
        .unwrap_or_default();
        Model {
            version: updates::running_version(&os_release),
            settings: amity_config::Updates::load(),
            ..Model::default()
        }
    }

    pub fn shown(&mut self) -> Task<Message> {
        self.settings = amity_config::Updates::load();
        // Looked for again when the last look is an hour old.
        let stale = self
            .settings
            .checked
            .is_none_or(|checked| now().saturating_sub(checked) > 3600);
        let check = if stale {
            self.update(Message::Check)
        } else {
            Task::none()
        };
        Task::batch([check, self.read_notes()])
    }

    fn store(&mut self) {
        // The shell writes the history too: what it wrote is kept.
        let mut stored = amity_config::Updates::load();
        stored.auto_install = self.settings.auto_install;
        stored.checked = self.settings.checked;
        stored.available = self.settings.available.clone();
        stored.scheduled = self.settings.scheduled;
        if self.settings.history.len() > stored.history.len() || self.settings.pending_restart.is_some() {
            stored.history = self.settings.history.clone();
            stored.pending_restart = self.settings.pending_restart.clone();
        }
        match stored.save() {
            Ok(()) => self.settings = stored,
            Err(error) => self.notice = Some(format!("The update settings were not stored: {error}")),
        }
    }

    fn read_notes(&mut self) -> Task<Message> {
        let Some(version) = self.settings.available.clone() else {
            return Task::none();
        };
        let Some(url) = updates::update_url(&updates::definitions()) else {
            self.notes = Some(Err("no update address is set".to_owned()));
            return Task::none();
        };
        let wanted = version.clone();
        on_worker(
            move || Some(updates::notes(&url, &version)),
            move |notes: Option<Result<Notes, String>>| Message::NotesRead(wanted.clone(), notes),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Check => {
                if self.checking || self.installing {
                    return Task::none();
                }
                self.checking = true;
                self.problem = None;
                return on_worker(|| Some(updates::check()), Message::Checked);
            }
            Message::Checked(result) => {
                self.checking = false;
                match result.unwrap_or_else(|| Err("the update service was not asked".to_owned())) {
                    Ok(found) => {
                        self.settings.checked = Some(now());
                        // A version that is installed and waits for a restart is not new.
                        let found =
                            found.filter(|version| self.settings.pending_restart.as_ref() != Some(version));
                        let changed = found != self.settings.available;
                        self.settings.available = found;
                        if changed {
                            self.notes = None;
                        }
                        self.store();
                        return self.read_notes();
                    }
                    Err(problem) => self.problem = Some(problem),
                }
            }
            Message::NotesRead(version, notes) => {
                if self.settings.available.as_ref() == Some(&version) {
                    self.notes = notes;
                }
            }
            Message::Install => {
                if self.installing || self.settings.available.is_none() {
                    return Task::none();
                }
                self.installing = true;
                self.problem = None;
                return on_worker(|| Some(updates::install()), Message::Installed);
            }
            Message::Installed(result) => {
                self.installing = false;
                let version = self.settings.available.clone().unwrap_or_default();
                match result.unwrap_or_else(|| Err("the update service was not asked".to_owned())) {
                    Ok(()) => {
                        self.settings.record(&version, now(), true);
                        self.settings.scheduled = None;
                    }
                    Err(problem) => {
                        self.settings.record(&version, now(), false);
                        self.problem = Some(problem);
                    }
                }
                self.store();
            }
            Message::Schedule => {
                self.settings.scheduled = match self.settings.scheduled {
                    Some(_) => None,
                    None => Some(tonight(now())),
                };
                self.store();
            }
            Message::Restart => {
                let started = std::process::Command::new("systemctl")
                    .arg("reboot")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                if let Err(error) = started {
                    self.notice = Some(format!("The computer could not be restarted: {error}"));
                }
            }
            Message::SwitchAuto => {
                self.settings.auto_install = !self.settings.auto_install;
                self.store();
            }
            Message::ChooseChannel(Channel(channel)) => {
                if channel != self.settings.channel {
                    // The channel is the address in the system's update definitions:
                    // changing it needs an administrator, whom the system cannot ask yet.
                    self.notice = Some(format!(
                        "Changing to {} needs an administrator, which cannot be asked for yet.",
                        Channel(channel)
                    ));
                }
            }
            Message::FullNotes => {
                if let Some(Ok(Notes { url: Some(url), .. })) = &self.notes {
                    let opened = std::process::Command::new("xdg-open")
                        .arg(url)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    if let Err(error) = opened {
                        self.notice = Some(format!("The release notes could not be opened: {error}"));
                    }
                }
            }
        }
        Task::none()
    }

    /// What the page shows, for the checks.
    pub fn state(&self) -> serde_json::Value {
        serde_json::json!({
            "version": self.version,
            "checked": self.settings.checked.map(|checked| updates::ago(now().saturating_sub(checked))),
            "available": self.settings.available,
            "notes": self.notes.as_ref().and_then(|notes| notes.as_ref().ok()).map(|notes| notes.notes.clone()),
            "size": self.notes.as_ref().and_then(|notes| notes.as_ref().ok()).map(|notes| updates::size_words(notes.size)),
            "checking": self.checking,
            "installing": self.installing,
            "scheduled": self.settings.scheduled.map(day_and_time),
            "pending_restart": self.settings.pending_restart,
            "auto": self.settings.auto_install,
            "channel": self.settings.channel,
            "history": self.settings.history.iter().map(|installed| format!(
                "{} {}", installed.version, if installed.ok { "installed" } else { "failed" }
            )).collect::<Vec<_>>(),
            "problem": self.problem,
            "notice": self.notice,
        })
    }
}

/// "03:00"
fn day_and_time(time: u64) -> String {
    // SAFETY: localtime_r only writes into the struct it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = time as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return String::new();
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

fn primary<'a>(words: &'a str, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(label(words, typography::BUTTON.weight(600).size(14.0, 18.0)).color(Color::WHITE))
        .height(40)
        .padding(Padding::from([0.0, 19.0]))
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let fill = if !enabled {
                Color { a: 0.45, ..VIOLET }
            } else if status.pressed {
                Color { a: 0.8, ..VIOLET }
            } else {
                VIOLET
            };
            Appearance::filled(fill, 9.0)
        })
        .into()
}

fn outlined<'a>(words: String, press: Option<Message>) -> Element<'a, Message> {
    pressable(label(words, typography::BUTTON.weight(400).size(14.0, 18.0)).color(theme::text()))
        .height(40)
        .padding(Padding::from([0.0, 20.0]))
        .center()
        .on_press_maybe(press)
        .style(|status| {
            let look = Appearance::clear(10.0).border(OUTLINE, 1.0);
            if status.hovered || status.pressed {
                Appearance {
                    background: Some(Background::Color(theme::hover_fill())),
                    ..look
                }
            } else {
                look
            }
        })
        .into()
}

fn tag<'a>(words: String) -> Element<'a, Message> {
    container(label(words, typography::CODE.size(12.0, 16.0)).color(TAG_TEXT))
        .height(22)
        .padding(Padding::from([0.0, 9.5]))
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(TAG)),
            border: iced::border::rounded(6.0),
            ..container::Style::default()
        })
        .into()
}

fn link<'a>(words: &'a str, press: Message) -> Element<'a, Message> {
    pressable(stack![
        label(words, typography::BODY.size(14.0, 20.0)).color(theme::accent_soft()),
        container(
            container(space())
                .width(Length::Fill)
                .height(1)
                .style(|_| container::Style {
                    background: Some(Background::Color(theme::accent_soft())),
                    ..container::Style::default()
                })
        )
        .height(Length::Fill)
        .align_y(Vertical::Bottom)
        .padding(Padding {
            bottom: 2.0,
            ..Padding::ZERO
        }),
    ])
    .on_press(press)
    .style(|_| Appearance::clear(0.0))
    .into()
}

/// The card at the top: a new version, one that waits for a restart, or that AmityOS is
/// up to date.
fn update_card(model: &Model) -> Element<'_, Message> {
    let tile = container(icon(Icon::ArrowDownToLine, 20.0, theme::accent_soft()))
        .width(48)
        .height(48)
        .center(48)
        .style(|_| container::Style {
            background: Some(Background::Color(TILE)),
            border: iced::border::rounded(14.0),
            ..container::Style::default()
        });
    let muted = |words: String| label(words, typography::SMALL.size(13.0, 18.0)).color(theme::muted());
    let title =
        |words: &'static str| label(words, typography::LABEL_STRONG.size(18.0, 24.0)).color(theme::text());
    let mut text: Column<'_, Message> = column![];
    if let Some(version) = &model.settings.pending_restart {
        text = text
            .push(
                row![
                    title("Restart to finish updating"),
                    space().width(11.5),
                    tag(version.clone())
                ]
                .align_y(Alignment::Center),
            )
            .push(space().height(12))
            .push(
                label(
                    "The new version is installed beside the running one and starts with the next restart.",
                    typography::BODY.size(14.0, 20.0),
                )
                .color(theme::body()),
            )
            .push(space().height(18))
            .push(row![primary("Restart now", Some(Message::Restart))]);
    } else if let Some(version) = &model.settings.available {
        let notes = model.notes.as_ref().and_then(|notes| notes.as_ref().ok());
        let mut facts = String::new();
        if let Some(notes) = notes.filter(|notes| notes.size > 0) {
            facts.push_str(&updates::size_words(notes.size));
            facts.push_str(" · ");
        }
        facts.push_str("restart required");
        text = text
            .push(
                row![
                    title("Update available"),
                    space().width(11.5),
                    tag(version.clone()),
                    space().width(11.5),
                    muted(facts),
                ]
                .align_y(Alignment::Center),
            )
            .push(space().height(5.5));
        match &model.notes {
            Some(Ok(notes)) => {
                for note in &notes.notes {
                    text = text.push(
                        row![
                            container(container(space()).width(5).height(5).style(|_| container::Style {
                                background: Some(Background::Color(theme::body())),
                                border: iced::border::rounded(2.5),
                                ..container::Style::default()
                            }))
                            .padding(Padding {
                                top: 2.0,
                                left: 2.0,
                                ..Padding::ZERO
                            }),
                            space().width(11.5),
                            label(note.clone(), typography::BODY.size(14.0, 20.0))
                                .color(theme::body())
                                .wrapping(Wrapping::None),
                        ]
                        .height(25)
                        .align_y(Alignment::Center),
                    );
                }
            }
            Some(Err(problem)) => {
                text = text.push(muted(format!("The release notes cannot be read: {problem}.")));
            }
            None => text = text.push(muted("Reading the release notes…".to_owned())),
        }
        let schedule = match model.settings.scheduled {
            Some(at) => format!("Scheduled for {}", day_and_time(at)),
            None => "Schedule for tonight".to_owned(),
        };
        let mut buttons = row![
            primary(
                if model.installing {
                    "Installing…"
                } else {
                    "Download & install"
                },
                (!model.installing).then_some(Message::Install)
            ),
            space().width(10),
            outlined(schedule, (!model.installing).then_some(Message::Schedule)),
        ]
        .align_y(Alignment::Center);
        if model
            .notes
            .as_ref()
            .and_then(|notes| notes.as_ref().ok())
            .is_some_and(|notes| notes.url.is_some())
        {
            buttons = buttons
                .push(space().width(17.5))
                .push(link("Full release notes", Message::FullNotes));
        }
        text = text.push(space().height(14.5)).push(buttons);
    } else {
        let line = if model.checking {
            "Looking for updates…".to_owned()
        } else {
            match &model.problem {
                Some(problem) => format!("Updates cannot be looked for: {problem}."),
                None => "There is no newer version.".to_owned(),
            }
        };
        text = text
            .push(title("AmityOS is up to date"))
            .push(space().height(8))
            .push(muted(line))
            .push(space().height(18))
            .push(row![outlined(
                if model.checking {
                    "Looking…".to_owned()
                } else {
                    "Check now".to_owned()
                },
                (!model.checking).then_some(Message::Check)
            )]);
    }
    container(row![tile, space().width(20), text.width(Length::Fill)])
        .width(Length::Fill)
        .padding(Padding {
            top: 23.0,
            right: 23.0,
            bottom: 23.0,
            left: 23.0,
        })
        .style(|_| panel(CARD_FILL, CARD_BORDER, 16.0))
        .into()
}

fn setting_row<'a>(title: &str, line: &str, control: Element<'a, Message>) -> Element<'a, Message> {
    container(
        row![
            column![
                label(title, typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text()),
                space().height(1),
                label(line, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            control,
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(63)
    .padding(Padding {
        left: 19.5,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

fn settings_card(model: &Model) -> Element<'_, Message> {
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 7.5,
        left: 14.0,
        right: 12.0,
    };
    let channels: Vec<Channel> = amity_config::Updates::CHANNELS
        .iter()
        .map(|channel| Channel(channel))
        .collect();
    let chosen = channels
        .iter()
        .copied()
        .find(|channel| channel.0 == model.settings.channel);
    card(rows([
        setting_row(
            "Install updates automatically",
            "Installs while you're away and never closes unsaved work",
            switch(model.settings.auto_install)
                .on_press(Message::SwitchAuto)
                .into(),
        ),
        setting_row(
            "Update channel",
            "Stable, Beta or Nightly",
            dropdown_with(look, &channels, chosen, Message::ChooseChannel),
        ),
    ]))
    .width(Length::Fill)
    .into()
}

fn history_card(model: &Model) -> Element<'_, Message> {
    let items: Vec<Element<'_, Message>> = if model.settings.history.is_empty() {
        vec![container(
            label("No updates installed yet", typography::BODY.size(14.0, 20.0)).color(theme::muted()),
        )
        .height(41)
        .padding(Padding::from([0.0, 20.0]))
        .align_y(Vertical::Center)
        .into()]
    } else {
        model
            .settings
            .history
            .iter()
            .map(|installed| {
                let (symbol, color, when) = if installed.ok {
                    (
                        Icon::Check,
                        theme::success(),
                        format!("Installed {}", day_words(installed.time)),
                    )
                } else {
                    (
                        Icon::X,
                        theme::danger(),
                        format!("Failed {}", day_words(installed.time)),
                    )
                };
                container(
                    row![
                        icon(symbol, 16.0, color),
                        space().width(12.5),
                        label("AmityOS ", typography::BODY.size(14.0, 20.0)).color(theme::text()),
                        label(installed.version.clone(), typography::CODE.size(14.0, 20.0))
                            .color(theme::text()),
                        space().width(Length::Fill),
                        label(when, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
                    ]
                    .align_y(Alignment::Center),
                )
                .height(41)
                .padding(Padding {
                    left: 20.0,
                    right: 19.0,
                    ..Padding::ZERO
                })
                .align_y(Vertical::Center)
                .into()
            })
            .collect()
    };
    card(rows(items)).width(Length::Fill).into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let mut status =
        row![label("You're on AmityOS ", typography::SMALL.size(13.0, 18.0)).color(theme::muted())];
    if let Some(version) = &model.version {
        status = status.push(label(version.clone(), typography::CODE.size(13.0, 18.0)).color(theme::body()));
    }
    if let Some(checked) = model.settings.checked {
        status = status.push(
            label(
                format!(" · checked {}", updates::ago(now().saturating_sub(checked))),
                typography::SMALL.size(13.0, 18.0),
            )
            .color(theme::muted()),
        );
    }
    let header = row![
        container(crate::page_title("Updates")).width(Length::Fill),
        container(status).padding(Padding {
            top: 8.0,
            ..Padding::ZERO
        }),
    ]
    .align_y(Alignment::Center)
    .height(36);
    let mut page: Column<'_, Message> = column![
        header,
        space().height(22),
        update_card(model),
        space().height(22),
        settings_card(model),
        space().height(22),
        container(section("Update history")).height(16),
        space().height(10),
        history_card(model),
    ];
    if let Some(notice) = &model.notice {
        page = page
            .push(space().height(14))
            .push(label(notice.clone(), typography::SMALL.size(13.0, 18.0)).color(theme::warning()));
    }
    page.into()
}
