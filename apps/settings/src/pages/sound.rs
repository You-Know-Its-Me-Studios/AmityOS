//! Settings > Sound (design screenshot 32): the default output and input with their
//! volumes and how loud they are now, the applications playing sound with theirs, the
//! alert sound and Amity's voice.
//!
//! What is shown is the sound server's (PipeWire), read off the interface's thread when
//! the page opens and every three seconds while it is shown (`crate::sound`); the meters
//! are measured while the page is shown and stop when it is left.

use std::{collections::HashMap, path::PathBuf, time::Instant};

use amity_config::Settings as _;
use amity_ui::{
    controls::switch,
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, section, DropdownLook},
    slider::slider,
    surfaces::{card, rows},
    text::{label, tracked},
    theme,
    tokens::typography,
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, image, row, space, svg, text::Wrapping, Column},
    Alignment, Background, Color, Element, Length, Padding, Task,
};

use super::on_worker;
use crate::sound::{self, AlertSound, Device, Meter, Sound};

/// The colour of the device symbols (between `body` and `text`).
const SYMBOL: Color = Color::from_rgb(0xE4 as f32 / 255.0, 0xE1 as f32 / 255.0, 0xF7 as f32 / 255.0);
/// The width of each card's content and the room the value takes at the right.
const VALUE: f32 = 48.0;

/// A choice of the alert sound: none, or one of the theme's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    None,
    Sound(AlertSound),
}

impl std::fmt::Display for Alert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Alert::None => f.write_str("None"),
            Alert::Sound(sound) => sound.fmt(f),
        }
    }
}

/// A device in a dropdown: shown by its description.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice(pub Device);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.description)
    }
}

#[derive(Debug, Default)]
pub struct Model {
    reading: Option<Result<Sound, String>>,
    reading_now: bool,
    /// The meters of the default output and input while the page is shown, and the
    /// devices they measure.
    meters: (Option<(String, Meter)>, Option<(String, Meter)>),
    /// The segments the meters light now.
    levels: (usize, usize),
    settings: amity_config::Sound,
    sounds: Vec<AlertSound>,
    /// Volumes being changed: one change of each at a time, the last wanted after it.
    out: HashMap<u32, bool>,
    wanted: HashMap<u32, f32>,
    slid_at: Option<Instant>,
    notice: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Tick,
    Level,
    Read(Option<Result<Sound, String>>),
    ChooseOutput(Choice),
    ChooseInput(Choice),
    Volume(u32, f32),
    VolumeDone(u32, Option<String>),
    Done(Option<String>),
    ChooseAlert(Alert),
    PlayAlert,
    SwitchVoice,
}

impl Model {
    pub fn load() -> Model {
        Model {
            settings: amity_config::Sound::load(),
            sounds: sound::alert_sounds(&sound::theme_folders()),
            ..Model::default()
        }
    }

    /// The page comes into view: it is read, and the meters start.
    pub fn shown(&mut self) -> Task<Message> {
        self.settings = amity_config::Sound::load();
        self.sounds = sound::alert_sounds(&sound::theme_folders());
        self.read()
    }

    /// The page is left: the meters stop.
    pub fn hidden(&mut self) {
        self.meters = (None, None);
        self.levels = (0, 0);
    }

    fn read(&mut self) -> Task<Message> {
        if self.reading_now {
            return Task::none();
        }
        self.reading_now = true;
        on_worker(|| Some(sound::read()), Message::Read)
    }

    /// Whether a slider was moved a moment ago: a reading does not move it back then.
    fn sliding(&self) -> bool {
        self.slid_at.is_some_and(|at| at.elapsed().as_millis() < 1500)
    }

    /// Measures the default devices, starting a meter for a device that has none.
    fn measure(&mut self) {
        let Some(Ok(sound)) = &self.reading else {
            return;
        };
        let wanted = (
            sound.output().map(|device| device.name.clone()),
            sound.input().map(|device| device.name.clone()),
        );
        for (slot, name, output) in [
            (&mut self.meters.0, wanted.0, true),
            (&mut self.meters.1, wanted.1, false),
        ] {
            let same = slot.as_ref().map(|(measured, _)| measured) == name.as_ref();
            if !same {
                *slot = name.and_then(|name| Meter::start(&name, output).ok().map(|meter| (name, meter)));
            }
        }
    }

    fn change_volume(&mut self, id: u32, fraction: f32) -> Task<Message> {
        self.slid_at = Some(Instant::now());
        if self.out.get(&id).copied().unwrap_or(false) {
            self.wanted.insert(id, fraction);
            return Task::none();
        }
        self.out.insert(id, true);
        on_worker(
            move || Some(sound::set_volume(id, fraction).err()),
            move |problem: Option<Option<String>>| Message::VolumeDone(id, problem.flatten()),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => return self.read(),
            Message::Level => {
                let peak = |meter: &Option<(String, Meter)>| {
                    meter
                        .as_ref()
                        .map_or(0, |(_, meter)| sound::segments(meter.peak()))
                };
                self.levels = (peak(&self.meters.0), peak(&self.meters.1));
            }
            Message::Read(reading) => {
                self.reading_now = false;
                let mut reading = reading.unwrap_or_else(|| Err("the sound server was not asked".to_owned()));
                // While a slider is moved, what it shows is what was asked for.
                if let (true, Ok(new), Some(Ok(old))) = (self.sliding(), &mut reading, &self.reading) {
                    let kept: HashMap<u32, f32> = old
                        .outputs
                        .iter()
                        .chain(old.inputs.iter())
                        .map(|device| (device.id, device.volume))
                        .chain(old.streams.iter().map(|stream| (stream.id, stream.volume)))
                        .collect();
                    for device in new.outputs.iter_mut().chain(new.inputs.iter_mut()) {
                        if let Some(volume) = kept.get(&device.id) {
                            device.volume = *volume;
                        }
                    }
                    for stream in &mut new.streams {
                        if let Some(volume) = kept.get(&stream.id) {
                            stream.volume = *volume;
                        }
                    }
                }
                self.reading = Some(reading);
                self.measure();
            }
            Message::ChooseOutput(Choice(device)) | Message::ChooseInput(Choice(device)) => {
                let id = device.id;
                return on_worker(
                    move || Some(sound::set_default(id).err()),
                    |problem: Option<Option<String>>| Message::Done(problem.flatten()),
                );
            }
            Message::Volume(id, fraction) => {
                if let Some(Ok(sound)) = &mut self.reading {
                    for device in sound.outputs.iter_mut().chain(sound.inputs.iter_mut()) {
                        if device.id == id {
                            device.volume = fraction;
                            device.muted = false;
                        }
                    }
                    for stream in &mut sound.streams {
                        if stream.id == id {
                            stream.volume = fraction;
                            stream.muted = false;
                        }
                    }
                }
                return self.change_volume(id, fraction);
            }
            Message::VolumeDone(id, problem) => {
                self.out.insert(id, false);
                if let Some(problem) = problem {
                    self.notice = Some(format!("The volume was not changed: {problem}"));
                }
                if let Some(fraction) = self.wanted.remove(&id) {
                    return self.change_volume(id, fraction);
                }
            }
            Message::Done(problem) => {
                self.notice = problem.map(|problem| format!("The device was not changed: {problem}"));
                return self.read();
            }
            Message::ChooseAlert(alert) => {
                self.settings.alert_sound = match &alert {
                    Alert::None => amity_config::Sound::NO_ALERT.to_owned(),
                    Alert::Sound(sound) => sound.name.clone(),
                };
                self.store();
                if let Alert::Sound(sound) = alert {
                    self.notice = sound::play(&sound.file).err();
                }
            }
            Message::PlayAlert => {
                if let Some(Alert::Sound(sound)) = self.alert() {
                    self.notice = sound::play(&sound.file).err();
                }
            }
            Message::SwitchVoice => {
                self.settings.amity_voice = !self.settings.amity_voice;
                self.store();
            }
        }
        Task::none()
    }

    fn store(&mut self) {
        if let Err(error) = self.settings.save() {
            self.notice = Some(format!("The sound settings were not stored: {error}"));
        }
    }

    /// The alert sound as the settings have it: one of the theme's, or none (also when
    /// the stored one is not installed).
    fn alert(&self) -> Option<Alert> {
        if self.settings.alert_sound == amity_config::Sound::NO_ALERT {
            return Some(Alert::None);
        }
        self.sounds
            .iter()
            .find(|sound| sound.name == self.settings.alert_sound)
            .cloned()
            .map(Alert::Sound)
            .or(Some(Alert::None))
    }

    /// What the page shows, for the checks.
    pub fn state(&self) -> serde_json::Value {
        let reading = self.reading.as_ref().and_then(|reading| reading.as_ref().ok());
        let device = |device: Option<&Device>| {
            device.map(|device| {
                serde_json::json!({
                    "name": device.description,
                    "volume": (device.volume * 100.0).round(),
                    "muted": device.muted,
                })
            })
        };
        serde_json::json!({
            "output": device(reading.and_then(Sound::output)),
            "input": device(reading.and_then(Sound::input)),
            "outputs": reading.map(|sound| sound.outputs.iter().map(|d| d.description.clone()).collect::<Vec<_>>()),
            "apps": reading.map(|sound| sound.streams.iter().map(|stream| serde_json::json!({
                "name": stream.application,
                "volume": (stream.volume * 100.0).round(),
            })).collect::<Vec<_>>()),
            "levels": [self.levels.0, self.levels.1],
            "alert": self.alert().map(|alert| alert.to_string()),
            "alerts": self.sounds.iter().map(AlertSound::title).collect::<Vec<_>>(),
            "voice": self.settings.amity_voice,
            "problem": self.reading.as_ref().and_then(|reading| reading.as_ref().err()),
            "notice": self.notice,
        })
    }
}

/// A device's dropdown: as wide as its chosen device.
fn device_dropdown<'a>(
    devices: &[Device],
    chosen: Option<&Device>,
    on_select: fn(Choice) -> Message,
) -> Element<'a, Message> {
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 9.5,
        left: 13.5,
        right: 12.0,
    };
    let options: Vec<Choice> = devices.iter().cloned().map(Choice).collect();
    dropdown_with(look, &options, chosen.cloned().map(Choice), on_select)
}

/// A meter of ten segments, `lit` of them lit: green, amber from the sixth.
fn meter<'a>(lit: usize) -> Element<'a, Message> {
    let mut segments = row![].spacing(3);
    for index in 0..10 {
        let color = if index >= lit {
            theme::track()
        } else if index >= 5 {
            theme::warning()
        } else {
            theme::success()
        };
        segments = segments.push(container(space()).width(Length::Fill).height(10).style(move |_| {
            container::Style {
                background: Some(Background::Color(color)),
                border: iced::border::rounded(2),
                ..container::Style::default()
            }
        }));
    }
    segments.width(Length::Fill).into()
}

/// The card of the default output or input.
fn device_card<'a>(
    heading: &'static str,
    level_label: &'static str,
    symbol: Icon,
    devices: &'a [Device],
    chosen: Option<&'a Device>,
    on_select: fn(Choice) -> Message,
    lit: usize,
) -> Element<'a, Message> {
    let top = row![
        tracked(heading, typography::OVERLINE.size(13.0, 16.0)).color(theme::muted()),
        space().width(Length::Fill),
        device_dropdown(devices, chosen, on_select),
    ]
    .align_y(Alignment::Center)
    .height(34);
    let volume: Element<'a, Message> = match chosen {
        Some(device) => {
            let id = device.id;
            let shown = if device.muted { 0.0 } else { device.volume.min(1.0) };
            row![
                space().width(1),
                icon(symbol, 18.0, SYMBOL),
                space().width(11.5),
                slider(shown, move |fraction| Message::Volume(id, fraction)).step(0.01),
                container(
                    label(
                        format!("{}%", (shown * 100.0).round()),
                        typography::SMALL.size(13.0, 18.0)
                    )
                    .color(theme::body())
                )
                .width(VALUE)
                .align_x(Horizontal::Right),
            ]
            .align_y(Alignment::Center)
            .height(18)
            .into()
        }
        None => container(label("No device", typography::SMALL.size(13.0, 18.0)).color(theme::muted()))
            .height(18)
            .into(),
    };
    let level = row![
        container(
            label(level_label, typography::SMALL.size(12.0, 15.0))
                .color(theme::muted())
                .wrapping(Wrapping::Word)
        )
        .width(47),
        space().width(13),
        meter(lit),
    ]
    .align_y(Alignment::Center);
    card(
        column![top, space().height(14), volume, space().height(14.5), level]
            .padding(Padding {
                top: 18.0,
                right: 18.0,
                bottom: 0.0,
                left: 18.0,
            })
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(148)
    .into()
}

/// The picture of an application playing sound: its icon, or a speaker.
fn app_picture<'a>(icon_name: Option<&str>, binary: Option<&str>) -> Element<'a, Message> {
    let found: Option<PathBuf> = icon_name
        .and_then(amity_apps::find_icon)
        .or_else(|| binary.and_then(amity_apps::find_icon));
    match found {
        Some(path) if path.extension().is_some_and(|ext| ext == "svg") => {
            svg(svg::Handle::from_path(path)).width(16).height(16).into()
        }
        Some(path) => image(path).width(16).height(16).into(),
        None => icon(Icon::Volume2, 16.0, theme::body()).into(),
    }
}

fn apps_card(sound: &Sound) -> Element<'_, Message> {
    if sound.streams.is_empty() {
        return card(
            container(
                label(
                    "No application is playing sound.",
                    typography::SMALL.size(13.0, 18.0),
                )
                .color(theme::muted()),
            )
            .height(42)
            .padding(Padding::from([0.0, 19.0]))
            .align_y(Vertical::Center),
        )
        .width(Length::Fill)
        .into();
    }
    let items = sound.streams.iter().map(|stream| {
        let id = stream.id;
        let shown = if stream.muted { 0.0 } else { stream.volume.min(1.0) };
        container(
            row![
                app_picture(stream.icon.as_deref(), stream.binary.as_deref()),
                space().width(12),
                container(
                    label(
                        stream.application.clone(),
                        typography::LABEL.weight(400).size(14.0, 19.0)
                    )
                    .color(theme::text())
                    .wrapping(Wrapping::None)
                )
                .width(207.5)
                .clip(true),
                slider(shown, move |fraction| Message::Volume(id, fraction))
                    .step(0.01)
                    .fill(theme::accent_soft())
                    .knob(Color::TRANSPARENT),
                container(
                    label(
                        format!("{}%", (shown * 100.0).round()),
                        typography::SMALL.size(13.0, 18.0)
                    )
                    .color(theme::body())
                )
                .width(VALUE)
                .align_x(Horizontal::Right),
            ]
            .align_y(Alignment::Center),
        )
        .height(42)
        .padding(Padding {
            left: 19.0,
            right: 18.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .into()
    });
    card(rows(items)).width(Length::Fill).into()
}

fn setting_row<'a>(
    title: &str,
    line: &str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        row![
            column![
                label(title, typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text()),
                space().height(1),
                label(line, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            control.into(),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(59)
    .padding(Padding::from([0.0, 18.5]))
    .align_y(Vertical::Center)
    .into()
}

fn alerts_card(model: &Model) -> Element<'_, Message> {
    let mut options = vec![Alert::None];
    options.extend(model.sounds.iter().cloned().map(Alert::Sound));
    let chosen = model.alert();
    let playable = matches!(chosen, Some(Alert::Sound(_)));
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 7.5,
        left: 13.5,
        right: 12.0,
    };
    let play = pressable(container(icon(Icon::PlayFilled, 12.0, SYMBOL)).center(Length::Fill))
        .width(34)
        .height(34)
        .on_press_maybe(playable.then_some(Message::PlayAlert))
        .style(|status| {
            let mut look = Appearance::clear(8.0).border(theme::control_border(), 1.0);
            if status.hovered || status.pressed {
                look.background = Some(Background::Color(theme::hover_fill()));
            }
            look
        });
    let alert = setting_row(
        "Alert sound",
        "Plays for approvals, failed builds and errors",
        row![play, dropdown_with(look, &options, chosen, Message::ChooseAlert)]
            .spacing(16)
            .align_y(Alignment::Center),
    );
    let voice = setting_row(
        "Amity voice responses",
        "Amity reads short replies aloud when you speak to it",
        switch(model.settings.amity_voice).on_press(Message::SwitchVoice),
    );
    card(rows([alert, voice])).width(Length::Fill).into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let header = container(crate::page_title("Sound"))
        .height(36)
        .align_y(Vertical::Center);
    let mut page: Column<'_, Message> = column![header, space().height(20)];
    match &model.reading {
        None => {
            page = page.push(
                label("Asking the sound server…", typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
            );
        }
        Some(Err(problem)) => {
            page = page.push(
                card(
                    container(
                        label(
                            format!("The sound server cannot be asked: {problem}."),
                            typography::SMALL.size(13.0, 18.0),
                        )
                        .color(theme::warning()),
                    )
                    .padding(Padding::from([14.0, 19.0])),
                )
                .width(Length::Fill),
            );
        }
        Some(Ok(sound)) => {
            let cards = row![
                device_card(
                    "Output",
                    "Level",
                    Icon::Volume,
                    &sound.outputs,
                    sound.output(),
                    Message::ChooseOutput,
                    model.levels.0,
                ),
                space().width(16),
                device_card(
                    "Input",
                    "Mic level",
                    Icon::MicHead,
                    &sound.inputs,
                    sound.input(),
                    Message::ChooseInput,
                    model.levels.1,
                ),
            ];
            page = page
                .push(cards)
                .push(space().height(20))
                .push(container(section("App volume")).height(16))
                .push(space().height(10))
                .push(apps_card(sound));
        }
    }
    page = page
        .push(space().height(20))
        .push(container(section("Alerts & Amity voice")).height(16))
        .push(space().height(10))
        .push(alerts_card(model));
    if let Some(notice) = &model.notice {
        page = page
            .push(space().height(14))
            .push(label(notice.clone(), typography::SMALL.size(13.0, 18.0)).color(theme::warning()));
    }
    page.into()
}
