//! Installing an application and a permission prompt (design screenshot 22): the dialog
//! that says what an application is and what it asks for before it is installed, over the
//! veiled desktop, and the card that asks the user whether a running application may have
//! what it asks for. Measured on screenshot 22 (`.cache/tmp/specs/22.md`).

use amity_ui::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{column, container, image, row, space, stack, text::Wrapping, Column, Row},
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Shadow, Size, Vector,
};

use crate::{
    app::Message,
    install::{split_place, Offer},
    model::Picture,
    surface::taskbar::picture,
};

const VEIL: Color = Color::from_rgba8(0x04, 0x03, 0x12, 0.6);
const SURFACE: Color = Color::from_rgb8(0x0E, 0x0D, 0x22);
const RAISED: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const PANEL_EDGE: Color = Color::from_rgb8(0x2B, 0x2A, 0x3C);
const CARD_EDGE: Color = Color::from_rgb8(0x25, 0x24, 0x40);
const SEPARATOR: Color = Color::from_rgb8(0x20, 0x1F, 0x3C);
const CONTROL_EDGE: Color = Color::from_rgb8(0x34, 0x33, 0x45);
const VIOLET: Color = Color::from_rgb8(0x8B, 0x5C, 0xF6);
const VIOLET_SOFT: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const SUCCESS: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);
const SWITCH_OFF: Color = Color::from_rgb8(0x3A, 0x37, 0x60);
const ICON_TILE: Color = Color::from_rgb8(0x4A, 0x1D, 0x5E);
const ORCHID: Color = Color::from_rgb8(0xF0, 0xAB, 0xFC);
const WARNING_EDGE: Color = Color::from_rgb8(0x78, 0x5D, 0x22);
const DANGER: Color = Color::from_rgb8(0xF8, 0x71, 0x71);

/// The dialog's width, its top, and the gap it keeps from a prompt beside it.
pub const DIALOG_WIDTH: f32 = 520.0;
const DIALOG_TOP: f32 = 110.0;
const BESIDE_PROMPT: f32 = 80.0;
const PADDING: f32 = 29.0;
const ROW: f32 = 58.0;

/// The prompt's card, where it stands (from the top and from the right of the screen), and
/// the room around it for its shadow on its surface.
pub const PROMPT: Size = Size::new(400.0, 163.0);
pub const PROMPT_TOP: f32 = 137.0;
pub const PROMPT_RIGHT: f32 = 180.0;
pub const PROMPT_ROOM: (f32, f32) = (80.0, 40.0);

/// The dialog as it is open.
#[derive(Clone, Debug)]
pub struct Dialog {
    pub offer: Offer,
    pub installing: bool,
    pub error: Option<String>,
}

/// A permission prompt as it is shown.
#[derive(Clone, Debug)]
pub struct Prompt {
    pub app: String,
    pub picture: Picture,
    pub title: String,
    pub subtitle: String,
    pub grant: String,
    pub deny: String,
}

/// The dialog's height for its permissions.
pub fn dialog_height(dialog: &Dialog) -> f32 {
    let rows = dialog.offer.asks.len() as f32;
    let asks = if rows > 0.0 {
        19.5 + 16.0 + 7.5 + rows * ROW + (rows - 1.0) + 2.0
    } else {
        0.0
    };
    let error = if dialog.error.is_some() { 30.0 } else { 0.0 };
    PADDING + 64.0 + 20.0 + 54.0 + asks + 20.0 + error + 42.0 + PADDING
}

/// Where the dialog's left edge stands: centred, or left of a prompt that is shown.
pub fn dialog_left(screen: Size, prompt_shown: bool) -> f32 {
    let centred = ((screen.width - DIALOG_WIDTH) / 2.0).round();
    if prompt_shown {
        let prompt_left = screen.width - PROMPT_RIGHT - PROMPT.width;
        centred.min(prompt_left - BESIDE_PROMPT - DIALOG_WIDTH).max(16.0)
    } else {
        centred
    }
}

fn at<'a>(element: impl Into<Element<'a, Message>>, at: Point) -> Element<'a, Message> {
    container(element)
        .padding(Padding {
            left: at.x.max(0.0),
            top: at.y.max(0.0),
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The application's icon: its picture from the remote, or its initials on a tile.
fn app_icon<'a>(offer: &Offer) -> Element<'a, Message> {
    match &offer.icon {
        Some(path) => image(image::Handle::from_path(path))
            .content_fit(ContentFit::Contain)
            .filter_method(image::FilterMethod::Linear)
            .border_radius(16.0)
            .width(64.0)
            .height(64.0)
            .into(),
        None => {
            let initials: String = offer
                .name
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            container(label(initials, typography::DIALOG_TITLE).color(ORCHID))
                .width(64.0)
                .height(64.0)
                .center(64.0)
                .style(|_| container::Style {
                    background: Some(Background::Color(ICON_TILE)),
                    border: border::rounded(16.0),
                    ..container::Style::default()
                })
                .into()
        }
    }
}

fn fact<'a>(caption: &'static str, value: String, check: bool, width: f32) -> Element<'a, Message> {
    let mut value_row = row![label(value, typography::LABEL)
        .color(theme::text())
        .wrapping(Wrapping::None)]
    .spacing(8.0)
    .align_y(Alignment::Center);
    if check {
        value_row = value_row.push(icon(Icon::Check, 14.0, SUCCESS));
    }
    container(column![
        label(caption, typography::CAPTION.weight(400)).color(theme::muted()),
        container(value_row)
            .height(20.0)
            .align_y(Vertical::Center)
            .clip(true),
    ])
    .width(width)
    .height(54.0)
    .padding(Padding {
        top: 9.5,
        left: 13.0,
        right: 8.0,
        ..Padding::ZERO
    })
    .style(|_| container::Style {
        background: Some(Background::Color(RAISED)),
        border: border::rounded(10.5),
        ..container::Style::default()
    })
    .into()
}

/// A small switch (44 by 26, its knob 20).
fn switch<'a>(on: bool, press: Message) -> Element<'a, Message> {
    let knob = container(space())
        .width(20.0)
        .height(20.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(if on { Color::WHITE } else { theme::body() })),
            border: border::rounded(10.0),
            ..container::Style::default()
        });
    pressable(
        container(knob)
            .width(44.0)
            .height(26.0)
            .padding(3.0)
            .align_x(if on { Horizontal::Right } else { Horizontal::Left }),
    )
    .width(44.0)
    .height(26.0)
    .on_press(press)
    .style(move |_| Appearance::filled(if on { VIOLET } else { SWITCH_OFF }, 13.0))
    .into()
}

fn ask_icon(index: usize, dialog: &Dialog) -> Icon {
    match dialog.offer.asks[index].kind {
        crate::install::AskKind::Files(_) => Icon::Folder,
        crate::install::AskKind::Network => Icon::Globe,
        crate::install::AskKind::Sound => Icon::Mic,
        crate::install::AskKind::Devices => Icon::Camera,
        crate::install::AskKind::OtherWindows => Icon::AppWindow,
    }
}

/// The install dialog.
fn dialog_panel<'a>(dialog: &Dialog) -> Element<'a, Message> {
    let offer = &dialog.offer;
    let line = if offer.summary.is_empty() {
        format!("from {}", offer.source)
    } else {
        format!("{} · from {}", offer.summary, offer.source)
    };
    let header = row![
        app_icon(offer),
        column![
            label(format!("Install {}?", offer.name), typography::DIALOG_TITLE)
                .color(theme::text())
                .wrapping(Wrapping::None),
            label(line, typography::SMALL)
                .color(theme::muted())
                .wrapping(Wrapping::None),
        ]
        .spacing(2.0)
        .padding(Padding {
            top: 8.0,
            ..Padding::ZERO
        }),
    ]
    .spacing(16.0)
    .height(64.0);
    let inner = DIALOG_WIDTH - 2.0 * PADDING;
    let facts = row![
        fact(
            "Publisher",
            offer.publisher.clone().unwrap_or_else(|| "Unknown".to_owned()),
            offer.verified,
            147.0
        ),
        fact(
            "Size",
            offer.size.clone().unwrap_or_else(|| "Unknown".to_owned()),
            false,
            148.0
        ),
        fact(
            "Version",
            offer.version.clone().unwrap_or_else(|| "Unknown".to_owned()),
            false,
            147.0
        ),
    ]
    .spacing(10.0);
    let mut content: Column<'a, Message> = column![header, space().height(20.0), facts];
    if !offer.asks.is_empty() {
        let mut rows: Column<'a, Message> = column![];
        for (index, ask) in offer.asks.iter().enumerate() {
            if index > 0 {
                rows = rows.push(container(space()).width(Length::Fill).height(1.0).style(|_| {
                    container::Style {
                        background: Some(Background::Color(SEPARATOR)),
                        ..container::Style::default()
                    }
                }));
            }
            let text = column![
                label(ask.title, typography::LABEL.size(14.0, 18.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None),
                label(
                    ask.detail.clone(),
                    typography::CAPTION.weight(400).size(12.0, 14.0)
                )
                .color(theme::muted())
                .wrapping(Wrapping::None),
            ];
            rows = rows.push(
                container(
                    row![
                        container(icon(ask_icon(index, dialog), 16.0, VIOLET_SOFT))
                            .width(16.0)
                            .center(16.0),
                        container(text).width(Length::Fill).clip(true),
                        switch(ask.on, Message::InstallToggle(index)),
                    ]
                    .spacing(16.0)
                    .align_y(Alignment::Center),
                )
                .height(ROW)
                .padding(Padding {
                    left: 18.0,
                    right: 16.0,
                    ..Padding::ZERO
                })
                .align_y(Vertical::Center),
            );
        }
        content = content
            .push(space().height(19.5))
            .push(label("It asks for", typography::OVERLINE).color(theme::muted()))
            .push(space().height(7.5))
            .push(
                container(rows)
                    .width(inner)
                    .padding(1.0)
                    .style(|_| container::Style {
                        background: Some(Background::Color(RAISED)),
                        border: Border {
                            color: CARD_EDGE,
                            width: 1.0,
                            radius: 14.0.into(),
                        },
                        ..container::Style::default()
                    }),
            );
    }
    content = content.push(space().height(20.0));
    if let Some(error) = &dialog.error {
        content = content.push(
            container(label(error.clone(), typography::SMALL).color(DANGER))
                .height(30.0)
                .width(inner)
                .clip(true),
        );
    }
    let installing = dialog.installing;
    let cancel = pressable(
        container(label("Cancel", typography::LABEL).color(theme::text()))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(84.0)
    .height(42.0)
    .style(|status| Appearance {
        background: status.hovered.then_some(Background::Color(theme::hover_fill())),
        border: Border {
            color: CONTROL_EDGE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Appearance::clear(10.0)
    });
    let install = pressable(
        container(
            label(
                if installing { "Installing…" } else { "Install" },
                typography::LABEL_STRONG,
            )
            .color(Color::WHITE),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center),
    )
    .width(if installing { 120.0 } else { 85.0 })
    .height(42.0)
    .style(move |status| {
        Appearance::filled(
            if installing {
                Color::from_rgb8(0x5B, 0x46, 0x9E)
            } else if status.hovered {
                Color::from_rgb8(0x9A, 0x70, 0xF8)
            } else {
                VIOLET
            },
            9.0,
        )
    });
    // While it installs, nothing more can be pressed.
    let (cancel, install) = if installing {
        (cancel, install)
    } else {
        (
            cancel.on_press(Message::InstallCancel),
            install.on_press(Message::InstallConfirm),
        )
    };
    content = content.push(
        row![space().width(Length::Fill), cancel, install]
            .spacing(10.0)
            .width(inner),
    );
    container(content)
        .width(DIALOG_WIDTH)
        .height(dialog_height(dialog))
        .padding(PADDING)
        .style(|_| container::Style {
            background: Some(Background::Color(SURFACE)),
            border: Border {
                color: PANEL_EDGE,
                width: 1.0,
                radius: 22.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.84),
                offset: Vector::new(0.0, 24.0),
                blur_radius: 144.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// The install dialog over the veiled desktop, on a surface of `screen`; the taskbar
/// (`reserved` at the bottom) stays above the veil.
pub fn view<'a>(dialog: &Dialog, prompt_shown: bool, screen: Size, reserved: f32) -> Element<'a, Message> {
    let veil = container(
        container(space())
            .width(Length::Fill)
            .height((screen.height - reserved).max(0.0))
            .style(|_| container::Style {
                background: Some(Background::Color(VEIL)),
                ..container::Style::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    stack![
        veil,
        at(
            iced::widget::opaque(dialog_panel(dialog)),
            Point::new(dialog_left(screen, prompt_shown), DIALOG_TOP)
        ),
    ]
    .into()
}

fn prompt_button<'a>(words: String, kind: u8, press: Message) -> Element<'a, Message> {
    let (font, ink) = match kind {
        0 => (
            typography::LABEL_STRONG.size(13.0, 16.0),
            Color::from_rgb8(0x14, 0x12, 0x2E),
        ),
        1 => (typography::BODY.size(13.0, 16.0), theme::text()),
        _ => (typography::BODY.size(13.0, 16.0), theme::body()),
    };
    let width = if kind == 1 { 116.0 } else { 113.0 };
    pressable(
        container(label(words, font).color(ink).wrapping(Wrapping::None))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(width)
    .height(38.0)
    .on_press(press)
    .style(move |status| match kind {
        0 => Appearance::filled(
            if status.hovered {
                Color::WHITE
            } else {
                Color::from_rgb8(0xF4, 0xF2, 0xFF)
            },
            8.0,
        ),
        1 => Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: CONTROL_EDGE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Appearance::clear(9.0)
        },
        _ => {
            if status.hovered {
                Appearance::filled(theme::hover_fill(), 8.0)
            } else {
                Appearance::clear(8.0)
            }
        }
    })
    .into()
}

/// The permission prompt's card, on a surface with room for its shadow.
pub fn prompt<'a>(prompt: &Prompt) -> Element<'a, Message> {
    let (before, place) = split_place(&prompt.title);
    let mut title: Row<'a, Message> = row![label(before, typography::LABEL_STRONG.size(16.0, 22.0))
        .color(theme::text())
        .wrapping(Wrapping::None)];
    if let Some(place) = place {
        title = title.push(
            label(place, typography::CODE.weight(700).size(14.0, 22.0))
                .color(theme::text())
                .wrapping(Wrapping::None),
        );
    }
    let subtitle: Element<'a, Message> = match prompt.subtitle.strip_prefix("Requested by ") {
        Some(command) => row![
            label("Requested by ", typography::SMALL)
                .color(theme::muted())
                .wrapping(Wrapping::None),
            label(command.to_owned(), typography::CODE.size(13.0, 18.0))
                .color(theme::muted())
                .wrapping(Wrapping::None),
        ]
        .into(),
        None => label(prompt.subtitle.clone(), typography::SMALL)
            .color(theme::muted())
            .wrapping(Wrapping::None)
            .into(),
    };
    let tile = container(picture(&prompt.picture, 40.0)).width(40.0).height(40.0);
    let card = container(column![
        row![
            tile,
            column![container(title).clip(true), container(subtitle).clip(true)]
                .spacing(0.0)
                .width(Length::Fill),
        ]
        .spacing(12.5)
        .height(40.0),
        space().height(14.0),
        row![
            prompt_button(prompt.grant.clone(), 0, Message::PromptAnswer(0)),
            prompt_button("Always allow".to_owned(), 1, Message::PromptAnswer(1)),
            prompt_button(prompt.deny.clone(), 2, Message::PromptAnswer(2)),
        ]
        .spacing(8.0),
        space().height(14.0),
        label(
            "Change this later in Settings › Privacy & permissions",
            typography::CAPTION.weight(400)
        )
        .color(theme::muted())
        .wrapping(Wrapping::None),
    ])
    .width(PROMPT.width)
    .height(PROMPT.height)
    .padding(Padding {
        top: 21.0,
        left: 21.0,
        right: 20.0,
        bottom: 12.0,
    })
    .clip(true)
    .style(|_| container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            color: WARNING_EDGE,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.52),
            offset: Vector::new(0.0, 42.0),
            blur_radius: 84.0,
        },
        ..container::Style::default()
    });
    container(iced::widget::opaque(card))
        .padding(Padding {
            left: PROMPT_ROOM.0,
            top: PROMPT_ROOM.1,
            ..Padding::ZERO
        })
        .into()
}
