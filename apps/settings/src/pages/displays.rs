//! Settings > Displays (design screenshot 30): the displays the compositor drives, where
//! they stand (dragged to arrange), and for the one that is chosen its resolution, scale
//! and refresh rate; which display is the primary one; night light.
//!
//! What is shown is the compositor's report (`amity_config::displays::Report`), read when
//! the page opens and every second while it is shown. What is changed is written to the
//! settings (`displays.json`), which the compositor applies within a second.

use amity_config::{
    displays::{self, Displays, Mode, Report, Reported, Schedule},
    Settings as _,
};
use amity_ui::{
    controls::{segmented, switch},
    rows::{dropdown_with, section, DropdownLook},
    surfaces::{card, panel, rows},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, mouse_area, pin, row, space, stack, text::Wrapping, Column},
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Task,
};

use super::outlined;

/// The arrangement card, and where the displays are drawn in it.
const CARD_HEIGHT: f32 = 232.0;
const CARD_CORNER: f32 = 16.5;
const AREA_TOP: f32 = 32.0;
const AREA_BOTTOM: f32 = 28.0;
const AREA_SIDE: f32 = 18.0;
/// Displays that touch are drawn this far apart.
const GAP: f32 = 10.0;
const TILE_CORNER: f32 = 10.0;
/// The tiles' fills and borders.
const TILE: Color = Color::from_rgb(0x1A as f32 / 255.0, 0x18 as f32 / 255.0, 0x40 as f32 / 255.0);
const TILE_BORDER: Color = Color::from_rgb(0x43 as f32 / 255.0, 0x41 as f32 / 255.0, 0x62 as f32 / 255.0);
const CHOSEN: Color = Color::from_rgb(0x2A as f32 / 255.0, 0x1F as f32 / 255.0, 0x66 as f32 / 255.0);
const HALO: Color = Color::from_rgb(0x27 as f32 / 255.0, 0x1B as f32 / 255.0, 0x4B as f32 / 255.0);
const BAR: Color = Color::from_rgb(0x67 as f32 / 255.0, 0x5A as f32 / 255.0, 0xA2 as f32 / 255.0);
const CHOSEN_CAPTION: Color = Color::from_rgb(0xED as f32 / 255.0, 0xE9 as f32 / 255.0, 0xFE as f32 / 255.0);

#[derive(Debug, Default)]
pub struct Model {
    report: Option<Report>,
    settings: Displays,
    /// The display chosen in the arrangement, by its id.
    chosen: Option<String>,
    /// A display being dragged: its id, where the pointer was pressed, and how far it has
    /// moved since (in the card's pixels).
    drag: Option<(String, Point, Point)>,
    pointer: Point,
    /// The width of the arrangement card, as it was last drawn.
    width: f32,
    /// The place of the computer's time zone, looked up when the page is shown.
    location: Option<(f64, f64)>,
    notice: Option<String>,
}

/// A resolution in the dropdown: "3840 × 2160 (recommended)".
#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    pub recommended: bool,
}

impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} × {}", self.width, self.height)?;
        if self.recommended {
            f.write_str(" (recommended)")?;
        }
        Ok(())
    }
}

/// A refresh rate in the dropdown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate(pub Mode);

impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.refresh_words())
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Tick,
    Choose(String),
    Pointer(Point),
    Press,
    Release,
    Width(f32),
    ChooseSize(Size),
    ChooseRate(Rate),
    ChooseScale(usize),
    MakePrimary,
    Identify,
    SwitchNight,
    ChooseSchedule(Schedule),
}

impl Model {
    pub fn load() -> Model {
        Model {
            settings: Displays::load(),
            width: 858.0,
            ..Model::default()
        }
    }

    pub fn shown(&mut self) -> Task<Message> {
        self.settings = Displays::load();
        self.location = displays::local_location();
        self.read();
        Task::none()
    }

    fn read(&mut self) {
        self.report = Report::read();
        let ids: Vec<String> = self.displays().iter().map(|display| display.id.clone()).collect();
        if self.chosen.as_ref().is_none_or(|chosen| !ids.contains(chosen)) {
            // The primary display first.
            self.chosen = ids.first().cloned();
        }
    }

    fn displays(&self) -> &[Reported] {
        self.report
            .as_ref()
            .map_or(&[], |report| report.displays.as_slice())
    }

    fn chosen(&self) -> Option<&Reported> {
        let chosen = self.chosen.as_ref()?;
        self.displays().iter().find(|display| &display.id == chosen)
    }

    fn store(&mut self) {
        match self.settings.save() {
            Ok(()) => self.notice = None,
            Err(error) => self.notice = Some(format!("The display settings were not stored: {error}")),
        }
    }

    /// How the displays are drawn: a factor from logical pixels to the card's, and the
    /// place of the layout's top left corner in the card.
    fn drawing(&self) -> (f32, Point) {
        let displays = self.displays();
        let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for display in displays {
            let (w, h) = display.logical();
            left = left.min(display.position.0);
            top = top.min(display.position.1);
            right = right.max(display.position.0 + w);
            bottom = bottom.max(display.position.1 + h);
        }
        if displays.is_empty() || right <= left || bottom <= top {
            return (0.0, Point::ORIGIN);
        }
        let (width, height) = ((right - left) as f32, (bottom - top) as f32);
        let area_width = self.width - 2.0 * AREA_SIDE;
        let area_height = CARD_HEIGHT - AREA_TOP - AREA_BOTTOM;
        let factor = (area_width / width).min(area_height / height);
        let origin = Point::new(
            (self.width - width * factor) / 2.0 - left as f32 * factor,
            AREA_TOP + (area_height - height * factor) / 2.0 - top as f32 * factor,
        );
        (factor, origin)
    }

    /// The display under a point of the card.
    fn display_at(&self, point: Point) -> Option<String> {
        let (factor, origin) = self.drawing();
        self.displays().iter().find_map(|display| {
            let (w, h) = display.logical();
            let x = origin.x + display.position.0 as f32 * factor;
            let y = origin.y + display.position.1 as f32 * factor;
            (point.x >= x
                && point.x < x + w as f32 * factor
                && point.y >= y
                && point.y < y + h as f32 * factor)
                .then(|| display.id.clone())
        })
    }

    /// Puts a dragged display where it was dropped: beside the nearest edge of another
    /// display, touching it, in logical pixels.
    fn drop_display(&mut self, id: &str, moved: Point) {
        let (factor, _) = self.drawing();
        if factor <= 0.0 {
            return;
        }
        let Some(dragged) = self.displays().iter().find(|display| display.id == id).cloned() else {
            return;
        };
        let (w, h) = dragged.logical();
        let wanted = (
            dragged.position.0 + (moved.x / factor).round() as i32,
            dragged.position.1 + (moved.y / factor).round() as i32,
        );
        let others: Vec<Reported> = self
            .displays()
            .iter()
            .filter(|display| display.id != id)
            .cloned()
            .collect();
        let Some(place) = snap(wanted, (w, h), &others) else {
            return;
        };
        // Every display keeps the place it has; the dragged one takes its new one.
        for display in self.displays().to_vec() {
            let position = if display.id == id { place } else { display.position };
            self.settings.chosen_mut(&display.id).position = Some(position);
        }
        self.store();
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => self.read(),
            Message::Choose(id) => self.chosen = Some(id),
            Message::Width(width) => self.width = width,
            Message::Pointer(point) => {
                self.pointer = point;
                if let Some((_, from, moved)) = &mut self.drag {
                    *moved = Point::new(point.x - from.x, point.y - from.y);
                }
            }
            Message::Press => {
                if let Some(id) = self.display_at(self.pointer) {
                    self.chosen = Some(id.clone());
                    if self.displays().len() > 1 {
                        self.drag = Some((id, self.pointer, Point::ORIGIN));
                    }
                }
            }
            Message::Release => {
                if let Some((id, _, moved)) = self.drag.take() {
                    if moved.x.abs() + moved.y.abs() > 4.0 {
                        self.drop_display(&id, moved);
                    }
                }
            }
            Message::ChooseSize(size) => {
                if let Some(display) = self.chosen().cloned() {
                    // The size with the fastest refresh it offers, or the one it has now.
                    let current = display.current.map(|mode| mode.refresh);
                    let mut offered: Vec<Mode> = display
                        .modes
                        .iter()
                        .copied()
                        .filter(|mode| mode.width == size.width && mode.height == size.height)
                        .collect();
                    offered.sort_by_key(|mode| std::cmp::Reverse(mode.refresh));
                    let mode = offered
                        .iter()
                        .copied()
                        .find(|mode| Some(mode.refresh) == current)
                        .or(offered.first().copied());
                    if let Some(mode) = mode {
                        self.settings.chosen_mut(&display.id).mode = Some(mode);
                        self.store();
                    }
                }
            }
            Message::ChooseRate(Rate(mode)) => {
                if let Some(display) = self.chosen().cloned() {
                    self.settings.chosen_mut(&display.id).mode = Some(mode);
                    self.store();
                }
            }
            Message::ChooseScale(at) => {
                if let (Some(display), Some(scale)) = (self.chosen().cloned(), Displays::SCALES.get(at)) {
                    self.settings.chosen_mut(&display.id).scale = Some(*scale);
                    self.store();
                }
            }
            Message::MakePrimary => {
                if let Some(display) = self.chosen().cloned() {
                    self.settings.set_primary(&display.id);
                    self.store();
                }
            }
            Message::Identify => {
                let written = displays::identify_path().map(|path| {
                    path.parent().map(std::fs::create_dir_all);
                    std::fs::write(&path, b"")
                });
                if let Some(Err(error)) = written {
                    self.notice = Some(format!(
                        "The displays could not be asked to show their numbers: {error}"
                    ));
                }
            }
            Message::SwitchNight => {
                self.settings.night_light.on = !self.settings.night_light.on;
                self.store();
            }
            Message::ChooseSchedule(schedule) => {
                self.settings.night_light.schedule = schedule;
                self.store();
            }
        }
        Task::none()
    }

    /// What the page shows, for the checks.
    pub fn state(&self) -> serde_json::Value {
        let chosen = self.chosen();
        serde_json::json!({
            "displays": self.displays().iter().enumerate().map(|(at, display)| serde_json::json!({
                "number": at + 1,
                "id": display.id,
                "caption": caption(display),
                "position": [display.position.0, display.position.1],
            })).collect::<Vec<_>>(),
            "chosen": chosen.map(|display| display.id.clone()),
            "heading": chosen.map(|display| heading(self.displays(), display)),
            "resolution": chosen.and_then(|display| display.current).map(|mode| mode.size_words()),
            "refresh": chosen.and_then(|display| display.current).map(|mode| mode.refresh_words()),
            "scale": chosen.map(|display| (display.scale * 100.0).round()),
            "sizes": chosen.map(|display| sizes(display).iter().map(ToString::to_string).collect::<Vec<_>>()),
            "night_light": self.settings.night_light.on,
            "night_line": night_line(&self.settings.night_light, self.location),
            "night_active": self.report.as_ref().map(|report| report.night_light_active),
            "notice": self.notice,
        })
    }
}

/// Where a display of `size` dropped at `wanted` stands: touching the nearest edge of one
/// of `others`, not overlapping any; `None` when there are no others.
pub fn snap(wanted: (i32, i32), size: (i32, i32), others: &[Reported]) -> Option<(i32, i32)> {
    let (w, h) = size;
    let overlaps = |(x, y): (i32, i32)| {
        others.iter().any(|other| {
            let (ow, oh) = other.logical();
            let (ox, oy) = other.position;
            x < ox + ow && ox < x + w && y < oy + oh && oy < y + h
        })
    };
    let mut best: Option<((i32, i32), i64)> = None;
    for other in others {
        let (ow, oh) = other.logical();
        let (ox, oy) = other.position;
        // Beside each of its four edges, sliding along it as far as they still touch.
        let candidates = [
            (ox - w, wanted.1.clamp(oy - h + 1, oy + oh - 1)),
            (ox + ow, wanted.1.clamp(oy - h + 1, oy + oh - 1)),
            (wanted.0.clamp(ox - w + 1, ox + ow - 1), oy - h),
            (wanted.0.clamp(ox - w + 1, ox + ow - 1), oy + oh),
        ];
        for candidate in candidates {
            if overlaps(candidate) {
                continue;
            }
            let distance = (candidate.0 - wanted.0).pow(2) as i64 + (candidate.1 - wanted.1).pow(2) as i64;
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((candidate, distance));
            }
        }
    }
    best.map(|(place, _)| place)
}

/// "Built-in · 2560×1600", with " · Primary" for the primary display.
pub fn caption(display: &Reported) -> String {
    let mut words = display.kind().to_owned();
    if let Some(mode) = display.current {
        words.push_str(&format!(" · {}×{}", mode.width, mode.height));
    }
    if display.primary {
        words.push_str(" · Primary");
    }
    words
}

/// "Display 1 · External"
fn heading(displays: &[Reported], display: &Reported) -> String {
    let number = displays
        .iter()
        .position(|other| other.id == display.id)
        .map_or(1, |at| at + 1);
    format!("Display {number} · {}", display.kind())
}

/// The sizes a display offers, the largest first.
fn sizes(display: &Reported) -> Vec<Size> {
    let mut sizes: Vec<Size> = Vec::new();
    for mode in &display.modes {
        if !sizes
            .iter()
            .any(|size| size.width == mode.width && size.height == mode.height)
        {
            sizes.push(Size {
                width: mode.width,
                height: mode.height,
                recommended: display.preferred.is_some_and(|preferred| {
                    preferred.width == mode.width && preferred.height == mode.height
                }),
            });
        }
    }
    sizes.sort_by_key(|size| std::cmp::Reverse(size.width as u64 * size.height as u64));
    sizes
}

/// "Sunset to sunrise · 21:00 to 07:00", or "Always on".
fn night_line(settings: &displays::NightLight, location: Option<(f64, f64)>) -> String {
    match settings.schedule {
        Schedule::Always => "Always on".to_owned(),
        Schedule::Sunset => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_secs() as i64)
                .unwrap_or(0);
            let times = location.and_then(|(latitude, longitude)| {
                let noon = now - now.rem_euclid(86400) + 43200 - (longitude / 15.0 * 3600.0) as i64;
                displays::sun_times(noon, latitude, longitude)
            });
            match times {
                Some((rise, set)) => format!("Sunset to sunrise · {} to {}", clock(set), clock(rise)),
                None => "Sunset to sunrise · 21:00 to 07:00".to_owned(),
            }
        }
    }
}

/// A time as the computer's clock says it: "21:04".
fn clock(time: i64) -> String {
    // SAFETY: localtime_r only writes into the struct it is given.
    let (hour, minute) = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = time as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            (
                (time.rem_euclid(86400) / 3600) as i32,
                (time.rem_euclid(3600) / 60) as i32,
            )
        } else {
            (tm.tm_hour, tm.tm_min)
        }
    };
    format!("{hour:02}:{minute:02}")
}

fn tile<'a>(
    number: usize,
    display: &Reported,
    chosen: bool,
    width: f32,
    height: f32,
) -> Element<'a, Message> {
    let number_style = if chosen {
        typography::DISPLAY.size(30.0, 36.0)
    } else {
        typography::DISPLAY.weight(500).size(26.0, 32.0)
    };
    let words = column![
        label(number.to_string(), number_style).color(if chosen { theme::text() } else { theme::body() }),
        space().height(7),
        label(
            caption(display),
            typography::SMALL
                .weight(if chosen { 500 } else { 400 })
                .size(12.0, 16.0)
        )
        .color(if chosen { CHOSEN_CAPTION } else { theme::muted() })
        // A small tile has its caption on more lines.
        .wrapping(Wrapping::Word)
        .align_x(Horizontal::Center),
    ]
    .align_x(Horizontal::Center);
    let mut layers = stack![container(words)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([0.0, 8.0]))
        .center(Length::Fill)];
    if display.primary {
        // The taskbar of the primary display.
        layers = layers.push(
            container(
                container(space())
                    .width(Length::Fill)
                    .height(6)
                    .style(|_| container::Style {
                        background: Some(Background::Color(BAR)),
                        border: iced::border::rounded(3),
                        ..container::Style::default()
                    }),
            )
            .padding(Padding::from([8.0, 8.0])),
        );
    }
    let inner = container(layers).width(width).height(height).style(move |_| {
        if chosen {
            container::Style {
                border: Border {
                    color: theme::accent_mid(),
                    width: 2.0,
                    radius: TILE_CORNER.into(),
                },
                ..panel(CHOSEN, theme::accent_mid(), TILE_CORNER)
            }
        } else {
            panel(TILE, TILE_BORDER, TILE_CORNER)
        }
    });
    if chosen {
        container(inner)
            .padding(4)
            .style(|_| container::Style {
                background: Some(Background::Color(HALO)),
                border: iced::border::rounded(TILE_CORNER + 3.8),
                ..container::Style::default()
            })
            .into()
    } else {
        inner.into()
    }
}

fn arrangement(model: &Model) -> Element<'_, Message> {
    let (factor, origin) = model.drawing();
    let mut layers = stack![container(
        label(
            "Drag to arrange. Windows move across the shared edge.",
            typography::SMALL.size(12.0, 16.0)
        )
        .color(theme::muted())
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: 11.0,
        left: 16.0,
        ..Padding::ZERO
    })];
    for (at, display) in model.displays().iter().enumerate() {
        let (w, h) = display.logical();
        let chosen = model.chosen.as_deref() == Some(display.id.as_str());
        let moved = match &model.drag {
            Some((id, _, moved)) if id == &display.id => *moved,
            _ => Point::ORIGIN,
        };
        let x = origin.x + display.position.0 as f32 * factor + GAP / 2.0 + moved.x;
        let y = origin.y + display.position.1 as f32 * factor + GAP / 2.0 + moved.y;
        let (width, height) = (
            (w as f32 * factor - GAP).max(1.0),
            (h as f32 * factor - GAP).max(1.0),
        );
        let halo = if chosen { 4.0 } else { 0.0 };
        layers = layers.push(
            pin(tile(at + 1, display, chosen, width, height))
                .x(x - halo)
                .y(y - halo),
        );
    }
    let area = mouse_area(
        iced::widget::sensor(
            container(layers)
                .width(Length::Fill)
                .height(CARD_HEIGHT)
                .padding(1)
                .style(|_| panel(theme::sunken(), theme::hairline(), CARD_CORNER)),
        )
        .on_show(|size| Message::Width(size.width))
        .on_resize(|size| Message::Width(size.width)),
    )
    .on_move(Message::Pointer)
    .on_press(Message::Press)
    .on_release(Message::Release);
    area.into()
}

fn setting_row<'a>(
    title: &str,
    line: Option<String>,
    control: impl Into<Element<'a, Message>>,
    height: f32,
) -> Element<'a, Message> {
    let mut words =
        column![label(title, typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text())];
    if let Some(line) = line {
        words = words
            .push(space().height(1))
            .push(label(line, typography::SMALL.size(13.0, 18.0)).color(theme::muted()));
    }
    container(row![words, space().width(Length::Fill), control.into()].align_y(Alignment::Center))
        .width(Length::Fill)
        .height(height)
        .padding(Padding {
            left: 18.5,
            right: 18.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .into()
}

fn look() -> DropdownLook {
    DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 7.5,
        left: 13.5,
        right: 12.0,
    }
}

fn display_card(model: &Model, display: &Reported) -> Element<'static, Message> {
    let offered = sizes(display);
    let current = display.current;
    let chosen_size = current.and_then(|mode| {
        offered
            .iter()
            .find(|size| size.width == mode.width && size.height == mode.height)
            .cloned()
    });
    let mut rates: Vec<Rate> = display
        .modes
        .iter()
        .copied()
        .filter(|mode| {
            current.is_some_and(|current| current.width == mode.width && current.height == mode.height)
        })
        .map(Rate)
        .collect();
    rates.sort_by_key(|rate| std::cmp::Reverse(rate.0.refresh));
    rates.dedup();
    let scales: Vec<String> = Displays::SCALES
        .iter()
        .map(|scale| format!("{}%", (scale * 100.0).round()))
        .collect();
    let scale_labels: Vec<&str> = scales.iter().map(String::as_str).collect();
    let selected_scale = Displays::SCALES
        .iter()
        .position(|scale| (scale - display.scale).abs() < 0.01)
        .unwrap_or(usize::MAX);
    let mut items: Vec<Element<'static, Message>> = vec![
        setting_row(
            "Resolution",
            None,
            dropdown_with(look(), &offered, chosen_size, Message::ChooseSize),
            58.0,
        ),
        setting_row(
            "Scale",
            None,
            segmented(&scale_labels, selected_scale, Message::ChooseScale),
            60.0,
        ),
        setting_row(
            "Refresh rate",
            None,
            dropdown_with(look(), &rates, current.map(Rate), Message::ChooseRate),
            58.0,
        ),
    ];
    if !display.primary && model.displays().len() > 1 {
        items.push(setting_row(
            "Primary display",
            Some("The taskbar and the shell's dialogs are on the primary display".to_owned()),
            outlined("Make primary", 34.0).on_press(Message::MakePrimary),
            58.0,
        ));
    }
    card(rows(items)).width(Length::Fill).into()
}

fn night_card(model: &Model) -> Element<'_, Message> {
    let settings = &model.settings.night_light;
    let schedule = dropdown_with(
        look(),
        &Schedule::ALL,
        Some(settings.schedule),
        Message::ChooseSchedule,
    );
    let mut line = night_line(settings, model.location);
    if settings.on
        && model
            .report
            .as_ref()
            .is_some_and(|report| !report.night_light_possible && report.night_light_active)
    {
        line.push_str(" · these displays' colours cannot be changed");
    }
    card(setting_row(
        "Warmer colors at night",
        Some(line),
        row![schedule, switch(settings.on).on_press(Message::SwitchNight)]
            .spacing(16)
            .align_y(Alignment::Center),
        60.0,
    ))
    .width(Length::Fill)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let header = row![
        container(crate::page_title("Displays")).width(Length::Fill),
        outlined("Identify displays", 36.0)
            .on_press_maybe((!model.displays().is_empty()).then_some(Message::Identify)),
    ]
    .align_y(Alignment::Center)
    .height(36);
    let mut page: Column<'_, Message> = column![header, space().height(22)];
    if model.displays().is_empty() {
        page = page.push(
            card(
                container(
                    label(
                        "The compositor has not said which displays it drives.",
                        typography::SMALL.size(13.0, 18.0),
                    )
                    .color(theme::muted()),
                )
                .padding(Padding::from([14.0, 19.0])),
            )
            .width(Length::Fill),
        );
    } else {
        page = page.push(arrangement(model));
        if let Some(display) = model.chosen() {
            page = page
                .push(space().height(22))
                .push(container(section(&heading(model.displays(), display))).height(16))
                .push(space().height(10))
                .push(display_card(model, display));
        }
    }
    page = page
        .push(space().height(22))
        .push(container(section("Night light")).height(16))
        .push(space().height(10))
        .push(night_card(model));
    if let Some(notice) = &model.notice {
        page = page
            .push(space().height(14))
            .push(label(notice.clone(), typography::SMALL.size(13.0, 18.0)).color(theme::warning()));
    }
    page.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(id: &str, position: (i32, i32), size: (u32, u32)) -> Reported {
        Reported {
            id: id.to_owned(),
            current: Some(Mode {
                width: size.0,
                height: size.1,
                refresh: 60000,
            }),
            scale: 1.0,
            position,
            ..Reported::default()
        }
    }

    #[test]
    fn a_dropped_display_touches_the_nearest_edge() {
        let others = [display("a", (0, 0), (1440, 900))];
        // Dropped a little left of the other, lower: it stands at its left edge.
        assert_eq!(snap((-1300, 50), (1280, 800), &others), Some((-1280, 50)));
        // Dropped over it, nearer its right edge: at its right.
        assert_eq!(snap((900, 10), (1280, 800), &others), Some((1440, 10)));
        // Dropped far off its lower right corner: beside it, sliding no further than they
        // still touch.
        assert_eq!(snap((3000, 2000), (1280, 800), &others), Some((1440, 899)));
        // Dropped well below it: under it.
        assert_eq!(snap((100, 1500), (1280, 800), &others), Some((100, 900)));
        assert_eq!(snap((0, 0), (10, 10), &[]), None);
    }

    #[test]
    fn captions_and_sizes_say_what_the_display_is() {
        let mut built_in = display("eDP-1", (0, 0), (2560, 1600));
        built_in.built_in = true;
        built_in.primary = true;
        built_in.modes = vec![
            Mode {
                width: 1920,
                height: 1200,
                refresh: 60000,
            },
            Mode {
                width: 2560,
                height: 1600,
                refresh: 60000,
            },
            Mode {
                width: 2560,
                height: 1600,
                refresh: 120000,
            },
        ];
        built_in.preferred = Some(built_in.modes[1]);
        assert_eq!(caption(&built_in), "Built-in · 2560×1600 · Primary");
        let offered: Vec<String> = sizes(&built_in).iter().map(ToString::to_string).collect();
        assert_eq!(offered, ["2560 × 1600 (recommended)", "1920 × 1200"]);
    }
}
