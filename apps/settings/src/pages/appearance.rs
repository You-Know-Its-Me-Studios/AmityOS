//! Settings > Appearance (design screenshot 28): wallpaper, accent colour, taskbar and
//! glass. Every change is stored at once in `appearance.json`; the shell follows it.

use std::path::PathBuf;

use amity_config::{Appearance, IconSize, Settings, TaskbarPosition, Wallpaper};
use amity_ui::{
    controls::{segmented, switch},
    icon::{icon, Icon},
    pressable::{pressable, Appearance as Look},
    rows::{dropdown, section, setting_sized, swatch},
    surfaces::{card, rows},
    text::label,
    theme,
    tokens::{text as ink, typography, Accent},
};
use iced::{
    alignment::{Horizontal, Vertical},
    mouse,
    widget::{canvas, column, container, image, pin, row, space, stack},
    Alignment, Background, Border, Color, ContentFit, Element, Length, Point, Rectangle, Renderer, Size,
    Theme,
};

/// The plain colours offered next to the AmityOS wallpaper.
const SOLIDS: [&str; 3] = ["#1E1050", "#0B1E4A", "#16151F"];
const DEFAULT_WALLPAPER: &str = "/usr/share/amityos/wallpapers/amity-default.png";

#[derive(Clone, Debug)]
pub struct Model {
    settings: Appearance,
    /// The AmityOS wallpaper, for its thumbnail.
    default_image: Option<image::Handle>,
    /// Whether changes are written: not in a design fixture.
    persistent: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Wallpaper(usize),
    AddWallpaper,
    Accent(Accent),
    Position(TaskbarPosition),
    AutoHide,
    ShowPrompt,
    Transparency(u8),
    IconSize(usize),
    Font(TextFont),
}

/// The one text font AmityOS ships; the row exists for fonts added later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFont {
    Default,
}

impl std::fmt::Display for TextFont {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Default (Inter)")
    }
}

fn parse_hex(text: &str) -> Color {
    let value = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0);
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

impl Model {
    pub fn load(fixture: Option<&str>) -> Model {
        let path = std::env::var_os("AMITY_WALLPAPER")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_WALLPAPER));
        let default_image = path.is_file().then(|| image::Handle::from_path(path));
        if fixture == Some("28") {
            return Model {
                settings: Appearance {
                    glass_transparency: 70,
                    ..Appearance::default()
                },
                default_image,
                persistent: false,
            };
        }
        let model = Model {
            settings: Appearance::load(),
            default_image,
            persistent: true,
        };
        model.apply();
        model
    }

    /// Makes this window follow the settings it shows.
    fn apply(&self) {
        theme::set_accent(Accent::from_name(&self.settings.accent).unwrap_or_default());
        theme::set_glass_opacity(self.settings.glass_opacity());
    }

    /// The wallpaper choices in display order.
    fn choices(&self) -> Vec<Wallpaper> {
        let mut choices = vec![Wallpaper::Default];
        choices.extend(SOLIDS.iter().map(|color| Wallpaper::Solid {
            color: (*color).to_owned(),
        }));
        choices.extend(
            self.settings
                .added_wallpapers
                .iter()
                .map(|path| Wallpaper::Image { path: path.clone() }),
        );
        choices
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Wallpaper(index) => {
                if let Some(choice) = self.choices().into_iter().nth(index) {
                    self.settings.wallpaper = choice;
                }
            }
            // Needs the file dialog, which is not built yet.
            Message::AddWallpaper => return,
            Message::Accent(accent) => self.settings.accent = accent.name().to_owned(),
            Message::Position(position) => self.settings.taskbar_position = position,
            Message::AutoHide => self.settings.taskbar_auto_hide = !self.settings.taskbar_auto_hide,
            Message::ShowPrompt => self.settings.show_prompt = !self.settings.show_prompt,
            Message::Transparency(percent) => {
                self.settings.glass_transparency = percent.min(Appearance::MAX_TRANSPARENCY);
            }
            Message::IconSize(index) => {
                self.settings.icon_size = IconSize::ALL.get(index).copied().unwrap_or_default();
            }
            Message::Font(_) => return,
        }
        if self.persistent {
            self.apply();
            if let Err(error) = self.settings.save() {
                eprintln!("amity-settings: the appearance settings were not saved: {error}");
            }
        }
    }
}

const TILE_WIDTH: f32 = 168.0;
const TILE_HEIGHT: f32 = 100.0;
const TILE_RADIUS: f32 = 12.0;

/// One wallpaper choice. The selected one has an accent border and a halo.
fn wallpaper_tile<'a>(model: &'a Model, choice: &Wallpaper, index: usize) -> Element<'a, Message> {
    let selected = *choice == model.settings.wallpaper;
    let inset = if selected { 2.0 } else { 1.0 };
    let picture: Element<'a, Message> = match choice {
        Wallpaper::Default => match &model.default_image {
            Some(handle) => image(handle.clone())
                .content_fit(ContentFit::Cover)
                .width(Length::Fill)
                .height(Length::Fill)
                .border_radius(TILE_RADIUS - inset)
                .into(),
            None => space().into(),
        },
        Wallpaper::Image { path } => image(image::Handle::from_path(path))
            .content_fit(ContentFit::Cover)
            .width(Length::Fill)
            .height(Length::Fill)
            .border_radius(TILE_RADIUS - inset)
            .into(),
        Wallpaper::Solid { .. } => space().into(),
    };
    let fill = match choice {
        Wallpaper::Solid { color } => parse_hex(color),
        _ => theme::ground(),
    };
    let tile = pressable(picture)
        .width(TILE_WIDTH)
        .height(TILE_HEIGHT)
        .padding(inset)
        .on_press(Message::Wallpaper(index))
        .style(move |status| Look {
            background: Some(Background::Color(fill)),
            border: Border {
                color: if selected {
                    theme::accent_mid()
                } else if status.hovered {
                    theme::over(theme::tinted(ink::TEXT, 24), fill)
                } else {
                    theme::over(theme::tinted(ink::TEXT, 5), fill)
                },
                width: inset,
                radius: TILE_RADIUS.into(),
            },
            opacity: 1.0,
            ..Look::default()
        });
    // The halo is 3 px outside the tile and takes no room in the row.
    let halo = container(space())
        .width(TILE_WIDTH + 6.0)
        .height(TILE_HEIGHT + 6.0)
        .style(move |_| container::Style {
            border: Border {
                color: if selected {
                    theme::selection_strong()
                } else {
                    Color::TRANSPARENT
                },
                width: 3.0,
                radius: (TILE_RADIUS + 3.0).into(),
            },
            ..container::Style::default()
        });
    stack![halo, container(tile).padding(3)].into()
}

/// The dashed outline of the "Add..." tile.
struct Dashes;

impl<Message> canvas::Program<Message> for Dashes {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let outline = canvas::Path::rounded_rectangle(
            Point::new(0.5, 0.5),
            Size::new(bounds.width - 1.0, bounds.height - 1.0),
            TILE_RADIUS.into(),
        );
        frame.stroke(
            &outline,
            canvas::Stroke {
                width: 1.0,
                style: canvas::Style::Solid(theme::tinted(ink::TEXT, 24)),
                line_dash: canvas::LineDash {
                    segments: &[3.0, 3.0],
                    offset: 0,
                },
                ..canvas::Stroke::default()
            },
        );
        vec![frame.into_geometry()]
    }
}

fn add_tile<'a>() -> Element<'a, Message> {
    let fill = theme::tinted(ink::TEXT, 4);
    let content = column![
        icon(Icon::Plus, 21.5, theme::accent_soft()),
        space().height(4),
        label("Add...", typography::BUTTON.weight(400))
            .color(theme::body())
            .nudge(0.6),
    ]
    .align_x(Alignment::Center);
    let tile = pressable(content)
        .width(120)
        .height(TILE_HEIGHT)
        .center()
        .on_press(Message::AddWallpaper)
        .style(move |status| {
            let fill = if status.hovered {
                theme::tinted(ink::TEXT, 8)
            } else {
                fill
            };
            Look::filled(fill, TILE_RADIUS)
        });
    container(stack![tile, canvas(Dashes).width(120).height(TILE_HEIGHT)])
        .padding(3)
        .into()
}

fn transparency_slider<'a>(percent: u8) -> Element<'a, Message> {
    amity_ui::slider::slider(f32::from(percent) / 100.0, |fraction| {
        Message::Transparency((fraction * 100.0).round() as u8)
    })
    .width(532)
    .step(0.01)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let settings = &model.settings;

    let mut tiles = row![].spacing(6).align_y(Alignment::Center);
    for (index, choice) in model.choices().iter().enumerate() {
        tiles = tiles.push(wallpaper_tile(model, choice, index));
    }
    tiles = tiles.push(add_tile());

    let current = Accent::from_name(&settings.accent).unwrap_or_default();
    let mut swatches = row![].spacing(15).align_y(Alignment::Center);
    // 39 px across; the selected one is drawn 2 px larger by its ring.
    for accent in Accent::ALL {
        swatches = swatches.push(
            swatch(theme::color(accent.color()), accent == current, 39.0).on_press(Message::Accent(accent)),
        );
    }
    let accents = row![
        swatches,
        space().width(20),
        label(
            "Used for buttons, focus rings and the active workspace.",
            typography::BODY.size(13.0, 20.0)
        )
        .color(theme::muted()),
    ]
    .align_y(Alignment::Center);

    let taskbar = card(rows([
        setting_sized(
            "Position",
            None,
            dropdown(
                &TaskbarPosition::ALL,
                Some(settings.taskbar_position),
                Message::Position,
            ),
            58.0,
        )
        .into(),
        setting_sized(
            "Auto-hide taskbar",
            Some("Slides away when a window is maximized"),
            switch(settings.taskbar_auto_hide).on_press(Message::AutoHide),
            59.0,
        )
        .into(),
        setting_sized(
            "Show Ask Amity box",
            Some("The prompt in the middle of the taskbar"),
            switch(settings.show_prompt).on_press(Message::ShowPrompt),
            59.0,
        )
        .into(),
    ]))
    .width(Length::Fill);

    let sizes: Vec<&str> = IconSize::ALL.iter().map(|size| size.name()).collect();
    let selected_size = IconSize::ALL
        .iter()
        .position(|size| *size == settings.icon_size)
        .unwrap_or(1);
    let glass = row![
        transparency_slider(settings.glass_transparency),
        container(
            label(
                format!("{}%", settings.glass_transparency),
                typography::BODY.size(13.0, 20.0)
            )
            .color(theme::body())
        )
        .width(52)
        .align_x(Horizontal::Right),
    ]
    .align_y(Alignment::Center);
    let look = card(rows([
        setting_sized("Glass transparency", None, glass, 41.0).into(),
        setting_sized(
            "Icon size",
            None,
            segmented(&sizes, selected_size, Message::IconSize),
            60.0,
        )
        .into(),
        setting_sized(
            "Text font",
            None,
            dropdown(&[TextFont::Default], Some(TextFont::Default), Message::Font),
            58.0,
        )
        .into(),
    ]))
    .width(Length::Fill);

    column![
        container(crate::page_title("Appearance")).height(36),
        space().height(22.2),
        container(section("Wallpaper")).height(16),
        space().height(9.8),
        // Each tile carries 3 px of room for the selection halo on every side; the row
        // is moved by that much so that the tiles themselves line up with the page.
        container(pin(tiles).x(-3.0).y(-3.0)).height(TILE_HEIGHT + 6.0),
        space().height(15.7),
        container(section("Accent color")).height(16),
        space().height(10.8),
        container(pin(accents).x(0.5).y(0.5))
            .height(39)
            .align_y(Vertical::Center),
        space().height(22.7),
        container(section("Taskbar")).height(16),
        space().height(9.8),
        taskbar,
        space().height(21.7),
        container(section("Look & feel")).height(16),
        space().height(10.3),
        look,
    ]
    .into()
}
