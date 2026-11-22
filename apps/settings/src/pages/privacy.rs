//! Settings > Privacy & permissions (design screenshot 34): which applications may reach
//! the user's files, the camera, the microphone, the screen and the location, and taking
//! that back; what Amity sends to Amity Cloud and what it keeps.
//!
//! The sandboxed applications' permissions are Flatpak's (`crate::privacy`), read when
//! the page opens and after every change, off the interface's thread; Amity's are its
//! settings (`amity_config::Amity`).

use std::time::Instant;

use amity_config::{Allowance, Settings as _};
use amity_ui::{
    controls::switch,
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, section, DropdownLook},
    surfaces::{card, panel, rows},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, row, space, text::Wrapping, Column},
    Alignment, Background, Color, Element, Length, Padding, Task,
};

use super::on_worker;
use crate::privacy::{self, Entry, Holder, Kind, Reading};

const ACCENT_FILL: Color = Color::from_rgb(0x1A as f32 / 255.0, 0x14 as f32 / 255.0, 0x37 as f32 / 255.0);
const ACCENT_BORDER: Color = Color::from_rgb(0x43 as f32 / 255.0, 0x38 as f32 / 255.0, 0x71 as f32 / 255.0);
const DANGER_BORDER: Color = Color::from_rgb(0x7A as f32 / 255.0, 0x3C as f32 / 255.0, 0x4D as f32 / 255.0);
/// The small switches' track (violet, as drawn).
const VIOLET: Color = Color::from_rgb(0x8B as f32 / 255.0, 0x5C as f32 / 255.0, 0xF6 as f32 / 255.0);
const DANGER_TEXT: Color = Color::from_rgb(0xFC as f32 / 255.0, 0xA5 as f32 / 255.0, 0xA5 as f32 / 255.0);

/// Amity, among the holders of a permission (its own settings, not Flatpak's).
const AMITY: &str = "amity";

/// How long Amity Cloud keeps conversations, in the dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History(pub u32);

impl std::fmt::Display for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            0 => f.write_str("Until deleted"),
            365 => f.write_str("1 year"),
            days => write!(f, "{days} days"),
        }
    }
}

#[derive(Debug, Default)]
pub struct Model {
    reading: Option<Result<Reading, String>>,
    reading_now: bool,
    amity: amity_config::Amity,
    /// The permissions whose applications are listed under them.
    open: Vec<Kind>,
    /// A change under way, and what the page says.
    busy: bool,
    notice: Option<(String, bool)>,
    /// The first press on "Delete history", waiting for the second.
    deleting: Option<Instant>,
    diagnostics: amity_config::Diagnostics,
}

#[derive(Clone, Debug)]
pub enum Message {
    Read(Option<Result<Reading, String>>),
    Toggle(Kind),
    Revoke(Kind, String, Entry),
    Revoked(Option<String>),
    History(History),
    SwitchImprove,
    SwitchCrashReports,
    Delete,
    ActivityLog,
}

impl Model {
    pub fn load() -> Model {
        Model {
            amity: amity_config::Amity::load(),
            diagnostics: amity_config::Diagnostics::load(),
            open: vec![Kind::Files],
            ..Model::default()
        }
    }

    pub fn shown(&mut self) -> Task<Message> {
        self.amity = amity_config::Amity::load();
        self.diagnostics = amity_config::Diagnostics::load();
        self.read()
    }

    fn read(&mut self) -> Task<Message> {
        if self.reading_now {
            return Task::none();
        }
        self.reading_now = true;
        on_worker(|| Some(privacy::read()), Message::Read)
    }

    fn store(&mut self) {
        // What another page changed meanwhile is kept: only these fields are this page's.
        let mut stored = amity_config::Amity::load();
        stored.files = self.amity.files;
        stored.clipboard_and_screen = self.amity.clipboard_and_screen;
        stored.history_days = self.amity.history_days;
        stored.improve_amity = self.amity.improve_amity;
        match stored.save() {
            Ok(()) => self.amity = stored,
            Err(error) => self.notice = Some((format!("The setting was not stored: {error}"), true)),
        }
    }

    /// Who holds `kind`: Amity, when its settings let it, and the sandboxed applications.
    fn holders(&self, kind: Kind) -> Vec<Holder> {
        let mut holders = Vec::new();
        let amity = |scope: &str| Holder {
            app: AMITY.to_owned(),
            name: "Amity".to_owned(),
            scope: scope.to_owned(),
            entry: Entry::Store(String::new(), String::new()),
        };
        match kind {
            Kind::Files if self.amity.files != Allowance::Never => {
                holders.push(amity("active workspace only"))
            }
            Kind::Screen if self.amity.clipboard_and_screen => holders.push(amity("when you share it")),
            _ => {}
        }
        if let Some(Ok(reading)) = &self.reading {
            holders.extend(privacy::holders(kind, &reading.apps, &reading.answers));
        }
        holders
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Read(reading) => {
                self.reading_now = false;
                self.reading = Some(reading.unwrap_or_else(|| Err("Flatpak was not asked".to_owned())));
            }
            Message::Toggle(kind) => {
                if let Some(at) = self.open.iter().position(|open| *open == kind) {
                    self.open.remove(at);
                } else {
                    self.open.push(kind);
                }
            }
            Message::Revoke(kind, app, entry) => {
                if app == AMITY {
                    match kind {
                        Kind::Files => self.amity.files = Allowance::Never,
                        Kind::Screen => self.amity.clipboard_and_screen = false,
                        _ => {}
                    }
                    self.store();
                    return Task::none();
                }
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                return on_worker(
                    move || Some(privacy::revoke(&app, &entry).err()),
                    |problem: Option<Option<String>>| Message::Revoked(problem.flatten()),
                );
            }
            Message::Revoked(problem) => {
                self.busy = false;
                self.notice =
                    problem.map(|problem| (format!("The permission was not taken back: {problem}"), true));
                return self.read();
            }
            Message::History(History(days)) => {
                self.amity.history_days = days;
                self.store();
            }
            Message::SwitchImprove => {
                self.amity.improve_amity = !self.amity.improve_amity;
                self.store();
            }
            Message::SwitchCrashReports => {
                self.diagnostics.crash_reports = !self.diagnostics.crash_reports;
                if let Err(error) = self.diagnostics.save() {
                    self.notice = Some((format!("The setting was not stored: {error}"), true));
                }
            }
            Message::Delete => {
                // A second press within six seconds deletes.
                let confirmed = self.deleting.is_some_and(|first| first.elapsed().as_secs() < 6);
                if !confirmed {
                    self.deleting = Some(Instant::now());
                    return Task::none();
                }
                self.deleting = None;
                let queue = amityd::Queue::load().clear();
                let log = amityd::ActivityLog::clear();
                self.notice = Some(match queue.and(log) {
                    Ok(()) => ("Amity's history on this computer was deleted. Amity Cloud keeps none: its stand-in answers.".to_owned(), false),
                    Err(error) => (format!("Amity's history was not deleted: {error}"), true),
                });
            }
            Message::ActivityLog => match amityd::ActivityLog::path().filter(|path| path.is_file()) {
                Some(path) => {
                    let opened = std::process::Command::new("xdg-open")
                        .arg(&path)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    if let Err(error) = opened {
                        self.notice = Some((format!("The activity log could not be opened: {error}"), true));
                    }
                }
                None => self.notice = Some(("Nothing has been sent to Amity yet.".to_owned(), false)),
            },
        }
        Task::none()
    }

    /// What the page shows, for the checks.
    pub fn state(&self) -> serde_json::Value {
        let permission = |kind: Kind| {
            let holders = self.holders(kind);
            serde_json::json!({
                "value": value_of(self, kind, &holders.iter().map(|holder| holder.name.clone()).collect::<Vec<_>>()),
                "holders": holders.iter().map(|holder| if holder.scope.is_empty() {
                    holder.name.clone()
                } else {
                    format!("{} · {}", holder.name, holder.scope)
                }).collect::<Vec<_>>(),
                "open": self.open.contains(&kind),
            })
        };
        serde_json::json!({
            "read": matches!(self.reading, Some(Ok(_))),
            "problem": self.reading.as_ref().and_then(|reading| reading.as_ref().err()),
            "files": permission(Kind::Files),
            "camera": permission(Kind::Camera),
            "microphone": permission(Kind::Microphone),
            "screen": permission(Kind::Screen),
            "location": permission(Kind::Location),
            "history": History(self.amity.history_days).to_string(),
            "improve": self.amity.improve_amity,
            "crash_reports": self.diagnostics.crash_reports,
            "deleting": self.deleting.is_some(),
            "notice": self.notice.as_ref().map(|(text, _)| text.clone()),
        })
    }
}

fn kind_symbol(kind: Kind) -> Element<'static, Message> {
    let color = theme::accent_soft();
    match kind {
        Kind::Files => icon(Icon::Folder, 18.0, color).into(),
        Kind::Camera => icon(Icon::Camera, 18.0, color).into(),
        Kind::Microphone => icon(Icon::Mic, 18.0, color).into(),
        Kind::Location => icon(Icon::MapPin, 18.0, color).into(),
        // A screen with a recording dot.
        Kind::Screen => iced::widget::stack![
            icon(Icon::ScreenFrame, 18.0, color),
            container(container(space()).width(5).height(5).style(|_| container::Style {
                background: Some(Background::Color(theme::danger())),
                border: iced::border::rounded(2.5),
                ..container::Style::default()
            }))
            .width(18)
            .height(18)
            .center(18),
        ]
        .into(),
    }
}

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Files => "Files & folders",
        Kind::Camera => "Camera",
        Kind::Microphone => "Microphone",
        Kind::Screen => "Screen recording",
        Kind::Location => "Location",
    }
}

/// What a permission's row says at its right: who holds it, "Off" for a location nobody
/// has, "Unknown" when Flatpak could not be read.
fn value_of(model: &Model, kind: Kind, names: &[String]) -> String {
    match (&model.reading, kind) {
        (Some(Err(_)), Kind::Camera | Kind::Location | Kind::Microphone) if names.is_empty() => {
            "Unknown".to_owned()
        }
        _ if names.is_empty() && kind == Kind::Location => "Off".to_owned(),
        _ => privacy::value_words(names),
    }
}

fn permission_row(model: &Model, kind: Kind, holders: &[Holder]) -> Element<'static, Message> {
    let names: Vec<String> = holders.iter().map(|holder| holder.name.clone()).collect();
    let mut words =
        column![label(title(kind), typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text())];
    let two_lines = kind == Kind::Files && !holders.is_empty();
    if two_lines {
        let mut distinct: Vec<String> = Vec::new();
        for name in &names {
            if !distinct.contains(name) {
                distinct.push(name.clone());
            }
        }
        words = words.push(
            label(distinct.join(", "), typography::SMALL.size(13.0, 19.0))
                .color(theme::muted())
                .wrapping(Wrapping::None),
        );
    }
    let value = value_of(model, kind, &names);
    pressable(
        row![
            container(kind_symbol(kind)).width(18).height(18),
            space().width(15.5),
            words,
            space().width(Length::Fill),
            label(value, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
            space().width(14.5),
            icon(Icon::ChevronRight, 16.0, theme::muted()),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(if two_lines { 62.0 } else { 48.0 })
    .padding(Padding {
        left: 19.5,
        right: 18.0,
        ..Padding::ZERO
    })
    .on_press(Message::Toggle(kind))
    .style(|status| {
        if status.hovered || status.pressed {
            Appearance::filled(theme::hover_fill(), 0.0)
        } else {
            Appearance::clear(0.0)
        }
    })
    .into()
}

fn small_switch<'a>(on: bool, press: Message) -> Element<'a, Message> {
    let knob = container(space())
        .width(18)
        .height(18)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: iced::border::rounded(9.0),
            ..container::Style::default()
        });
    pressable(container(knob).width(Length::Fill).align_x(if on {
        Horizontal::Right
    } else {
        Horizontal::Left
    }))
    .width(40)
    .height(24)
    .padding(3)
    .on_press(press)
    .style(move |_| {
        Appearance::filled(
            if on {
                VIOLET
            } else {
                theme::color(amity_ui::tokens::line::SWITCH_OFF)
            },
            12.0,
        )
    })
    .into()
}

fn holder_row(kind: Kind, holder: &Holder) -> Element<'static, Message> {
    let picture: Element<'static, Message> = if holder.app == AMITY {
        emblem(16.0).into()
    } else {
        container(icon(Icon::Box, 12.0, theme::accent_mid()))
            .width(16)
            .height(16)
            .center(16)
            .style(|_| panel(Color::from_rgb8(0x1E, 0x1B, 0x4B), Color::TRANSPARENT, 3.5))
            .into()
    };
    let words = if holder.scope.is_empty() {
        holder.name.clone()
    } else {
        format!("{} · {}", holder.name, holder.scope)
    };
    container(
        row![
            picture,
            space().width(13),
            label(words, typography::SMALL.size(13.0, 18.0))
                .color(theme::text())
                .wrapping(Wrapping::None),
            space().width(Length::Fill),
            small_switch(
                true,
                Message::Revoke(kind, holder.app.clone(), holder.entry.clone())
            ),
        ]
        .align_y(Alignment::Center),
    )
    .height(42)
    .padding(Padding {
        left: 54.0,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

fn permissions_card(model: &Model) -> Element<'_, Message> {
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    for kind in Kind::ALL {
        let holders = model.holders(kind);
        items.push(permission_row(model, kind, &holders));
        if model.open.contains(&kind) && !holders.is_empty() {
            let mut list = column![];
            for holder in &holders {
                list = list.push(holder_row(kind, holder));
            }
            items.push(
                container(list)
                    .padding(Padding {
                        top: 6.0,
                        bottom: 10.0,
                        ..Padding::ZERO
                    })
                    .into(),
            );
        }
    }
    card(rows(items)).width(Length::Fill).into()
}

fn sends_card() -> Element<'static, Message> {
    // The words with a line 1 px under them, as wide as they are.
    let link = pressable(iced::widget::stack![
        label("View Amity activity log", typography::SMALL.size(13.0, 18.0)).color(theme::accent_soft()),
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
            bottom: 1.5,
            ..Padding::ZERO
        }),
    ])
    .on_press(Message::ActivityLog)
    .style(|_| Appearance::clear(0.0));
    container(
        column![
            row![
                emblem(18.0),
                space().width(9.5),
                label("What Amity sends to Amity Cloud", typography::LABEL_STRONG.size(14.0, 20.0)).color(theme::text()),
            ]
            .align_y(Alignment::Center),
            space().height(7),
            label(
                "Your messages, and only the files, terminal output or screen content Amity needs for a task you \
                 started. Everything is encrypted in transit. Amity never reads files outside the folders you allow.",
                typography::SMALL.size(13.0, 20.0),
            )
            .color(theme::body())
            .wrapping(Wrapping::Word),
            space().height(8),
            link,
        ]
        .padding(Padding {
            top: 18.0,
            right: 19.0,
            bottom: 16.0,
            left: 19.5,
        }),
    )
    .width(Length::Fill)
    .style(|_| panel(ACCENT_FILL, ACCENT_BORDER, 14.0))
    .into()
}

fn data_row<'a>(title: &str, line: &str, control: Element<'a, Message>, height: f32) -> Element<'a, Message> {
    container(
        row![
            column![
                label(title, typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text()),
                space().height(1),
                label(line, typography::SMALL.size(13.0, 16.5))
                    .color(theme::muted())
                    .wrapping(Wrapping::Word),
            ]
            .width(Length::Fill),
            space().width(12),
            control,
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding {
        left: 19.5,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

fn data_card(model: &Model) -> Element<'_, Message> {
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 7.5,
        left: 13.5,
        right: 12.0,
    };
    let options: Vec<History> = amity_config::Amity::HISTORY_DAYS
        .iter()
        .copied()
        .map(History)
        .collect();
    let confirming = model.deleting.is_some_and(|first| first.elapsed().as_secs() < 6);
    let delete = pressable(
        label(
            if confirming {
                "Delete everything"
            } else {
                "Delete history"
            },
            typography::BUTTON.weight(500).size(13.0, 18.0),
        )
        .color(if confirming { Color::WHITE } else { DANGER_TEXT }),
    )
    .height(34)
    .padding(Padding::from([0.0, 13.0]))
    .center()
    .on_press(Message::Delete)
    .style(move |status| {
        if confirming {
            Appearance::filled(theme::danger(), 8.0)
        } else if status.hovered || status.pressed {
            Appearance::filled(
                Color {
                    a: 0.12,
                    ..theme::danger()
                },
                8.0,
            )
            .border(DANGER_BORDER, 1.0)
        } else {
            Appearance::clear(8.0).border(DANGER_BORDER, 1.0)
        }
    });
    card(rows([
        data_row(
            "Keep conversation history",
            "Older conversations are deleted from Amity Cloud",
            dropdown_with(
                look,
                &options,
                Some(History(model.amity.history_days)),
                Message::History,
            ),
            79.0,
        ),
        data_row(
            "Use my data to improve Amity",
            "Off by default. Your code is never used for training.",
            switch(model.amity.improve_amity)
                .on_press(Message::SwitchImprove)
                .into(),
            63.0,
        ),
        data_row(
            "Delete Amity history",
            "Removes all conversations and project memory",
            delete.into(),
            79.0,
        ),
    ]))
    .width(Length::Fill)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let header = container(crate::page_title("Privacy & permissions"))
        .height(36)
        .align_y(Vertical::Center);
    let left = column![
        container(section("App permissions")).height(16),
        space().height(10),
        permissions_card(model),
    ]
    .width(Length::FillPortion(1));
    let right = column![
        container(section("Amity data")).height(16),
        space().height(10),
        sends_card(),
        space().height(10),
        data_card(model),
        space().height(22),
        container(section("Diagnostics")).height(16),
        space().height(10),
        card(rows([data_row(
            "Keep crash reports to send",
            "Off by default. A report of each application that quits is kept for AmityOS",
            switch(model.diagnostics.crash_reports)
                .on_press(Message::SwitchCrashReports)
                .into(),
            63.0,
        )]))
        .width(Length::Fill),
    ]
    .width(Length::FillPortion(1));
    let mut page: Column<'_, Message> =
        column![header, space().height(22), row![left, space().width(20), right]];
    let note = match (&model.reading, &model.notice) {
        (_, Some((text, failed))) => Some((text.clone(), *failed)),
        (Some(Err(problem)), None) => Some((
            format!("The sandboxed applications cannot be read: {problem}."),
            true,
        )),
        _ => None,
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
