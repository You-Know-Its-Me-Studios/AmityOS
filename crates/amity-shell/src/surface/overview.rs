//! The workspace overview (design screenshot 10), on a surface that covers the screen:
//! the workspaces' cards at the top, the frames and titles of the visible workspace's
//! windows, whose pictures the compositor draws above this surface, and the keys that work
//! here at the bottom. Measured on screenshot 10.

use amity_ui::{
    dashed::dashed_outline,
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::{self, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{column, container, image, row, space, stack, text::Wrapping, Stack},
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Size,
};

use crate::{
    app::Message,
    model::Picture,
    overview::{Layout, CARD, NEW_CARD},
    surface::{background::Backdrop, taskbar::picture},
};

/// Corners of the cards and of the windows' frames.
const CORNER: f32 = 12.0;
const CARD_FILL: Color = Color::from_rgb8(0x0E, 0x0D, 0x22);
const CARD_EDGE: Color = Color::from_rgb8(0x30, 0x2F, 0x41);
const EMPTY_EDGE: Color = Color::from_rgb8(0x26, 0x25, 0x36);
const ACCENT: Color = Color::from_rgb8(0xA7, 0x8B, 0xFA);
const GLOW: Color = Color::from_rgb8(0x26, 0x18, 0x50);
const FRAME_EDGE: Color = Color::from_rgb8(0x2B, 0x2A, 0x3A);
const NEW_EDGE: Color = Color::from_rgb8(0x5E, 0x57, 0x81);
const NEW_INK: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const NEW_FILL: Color = Color::from_rgba8(0x0B, 0x09, 0x1C, 0.92);
/// The halo around the visible workspace's card.
const HALO: f32 = 4.0;
const KEY_FILL: Color = Color::from_rgb8(0x1C, 0x1E, 0x33);
const KEY_INK: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
/// What is laid over the blurred desktop.
const VEIL: Color = Color::from_rgba8(0x05, 0x03, 0x12, 0.85);
/// The labels under the cards: the top of their line, below the card.
const LABEL_GAP: f32 = 8.0;
/// The title above a window: the middle of its line, above the window.
const TITLE_ABOVE: f32 = 18.0;
/// The middle of the row of keys, above the bottom of the screen.
const KEYS_ABOVE: f32 = 38.5;

/// A window's title and picture as the overview shows them.
pub struct Titled {
    pub id: u64,
    pub title: String,
    pub picture: Picture,
}

/// Something placed at `at` in the surface.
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

fn card<'a>(layout: &'a Layout, index: usize, backdrop: &'a Backdrop) -> Element<'a, Message> {
    let card = &layout.cards[index];
    let space_id = card.space;
    let inside: Element<'a, Message> = match (card.windows.is_empty(), backdrop) {
        // A workspace without windows shows its desktop.
        (true, Backdrop::Image(handle)) => image(handle.clone())
            .content_fit(ContentFit::Cover)
            .filter_method(image::FilterMethod::Linear)
            .border_radius(CORNER - 1.0)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        (true, Backdrop::Color(color)) => {
            let color = *color;
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    border: border::rounded(CORNER - 1.0),
                    ..container::Style::default()
                })
                .into()
        }
        (false, _) => space().width(Length::Fill).height(Length::Fill).into(),
    };
    let visible = card.visible;
    let empty = card.windows.is_empty();
    let edge = if visible { 2.0 } else { 1.0 };
    let face = pressable(
        container(inside)
            .padding(edge)
            .width(CARD.width)
            .height(CARD.height),
    )
    .on_press(Message::OverviewSpace(space_id))
    .style(move |status| Appearance {
        background: (!empty || visible).then_some(Background::Color(CARD_FILL)),
        border: Border {
            color: if visible {
                ACCENT
            } else if status.hovered {
                theme::tinted(tokens::text::TEXT, 30)
            } else if empty {
                EMPTY_EDGE
            } else {
                CARD_EDGE
            },
            width: edge,
            radius: CORNER.into(),
        },
        ..Appearance::clear(CORNER)
    });
    let words = if visible {
        label(card.title.clone(), typography::LABEL_STRONG.size(13.0, 18.0)).color(theme::text())
    } else {
        label(card.title.clone(), typography::BODY.size(13.0, 18.0)).color(theme::body())
    };
    column![
        face,
        container(words.wrapping(Wrapping::None))
            .width(CARD.width)
            .align_x(Horizontal::Center)
            .clip(true),
    ]
    .spacing(LABEL_GAP)
    .into()
}

fn new_card<'a>() -> Element<'a, Message> {
    let face = stack![
        dashed_outline(NEW_CARD.width, NEW_CARD.height, CORNER, NEW_EDGE),
        container(
            column![
                icon(Icon::Plus, 24.0, NEW_INK),
                label("New", typography::BODY.size(13.0, 18.0)).color(NEW_INK),
            ]
            .spacing(2.0)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center),
    ];
    pressable(container(face).width(NEW_CARD.width).height(NEW_CARD.height))
        .on_press(Message::OverviewNew)
        .style(|status| {
            if status.hovered {
                Appearance::filled(theme::hover_fill(), CORNER)
            } else {
                Appearance::filled(NEW_FILL, CORNER)
            }
        })
        .into()
}

/// A window's frame (its picture is drawn into it by the compositor) and its title.
fn window<'a>(bounds: Rectangle, titled: &Titled, selected: bool) -> Vec<Element<'a, Message>> {
    let id = titled.id;
    let edge = if selected { 2.0 } else { 1.0 };
    let frame = pressable(
        container(space())
            .width(bounds.width + 2.0 * edge)
            .height(bounds.height + 2.0 * edge),
    )
    .on_press(Message::OverviewChose(id))
    .on_secondary_press_at(move |_, point| Message::OverviewSnap(id, point))
    .style(move |status| Appearance {
        background: Some(Background::Color(CARD_FILL)),
        border: Border {
            color: if selected {
                ACCENT
            } else if status.hovered {
                theme::tinted(tokens::text::TEXT, 30)
            } else {
                FRAME_EDGE
            },
            width: edge,
            radius: if selected { CORNER } else { CORNER + edge }.into(),
        },
        ..Appearance::clear(CORNER)
    });
    let title = row![
        picture(&titled.picture, 16.0),
        label(titled.title.clone(), typography::LABEL.size(15.0, 20.0))
            .color(theme::text())
            .wrapping(Wrapping::None),
    ]
    .spacing(8.0)
    .align_y(Alignment::Center);
    vec![
        at(frame, Point::new(bounds.x - edge, bounds.y - edge)),
        at(
            container(title)
                .width(bounds.width)
                .height(24.0)
                .align_y(Vertical::Center)
                .clip(true),
            Point::new(bounds.x, bounds.y - TITLE_ABOVE - 12.0),
        ),
    ]
}

/// A key as the overview shows it: flat, without an edge (screenshot 10).
fn key_cap<'a>(key: &'static str) -> Element<'a, Message> {
    container(
        label(key, typography::CAPTION)
            .color(KEY_INK)
            .wrapping(Wrapping::None),
    )
    .height(22.0)
    .padding(Padding::from([0.0, 6.5]))
    .align_y(Vertical::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(KEY_FILL)),
        border: border::rounded(6.0),
        ..container::Style::default()
    })
    .into()
}

/// The keys that work in the overview, each with what it does.
fn keys<'a>() -> Element<'a, Message> {
    let group = |caps: &[&'static str], words: &'static str| {
        let mut caps_row = row![].spacing(6.0).align_y(Alignment::Center);
        for cap in caps {
            caps_row = caps_row.push(key_cap(cap));
        }
        row![
            caps_row,
            label(words, typography::BODY.size(13.0, 18.0))
                .color(theme::body())
                .wrapping(Wrapping::None)
        ]
        .spacing(7.0)
        .align_y(Alignment::Center)
    };
    row![
        group(&["Super", "Tab"], "Overview"),
        group(&["Super", "← →"], "Switch workspace"),
        group(&["Super", "Z"], "Snap layouts"),
    ]
    .spacing(25.0)
    .align_y(Alignment::Center)
    .into()
}

/// The overview on a surface of `screen`.
pub fn view<'a>(
    layout: &'a Layout,
    titles: &[Titled],
    selected: Option<u64>,
    backdrop: &'a Backdrop,
    screen: Size,
) -> Element<'a, Message> {
    let mut layers: Stack<'a, Message> = Stack::new().width(Length::Fill).height(Length::Fill);
    // A press on nothing closes the overview.
    layers = layers.push(
        pressable(container(space()).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .on_press(Message::CloseOverview)
            .style(|_| Appearance::filled(VEIL, 0.0)),
    );
    for index in 0..layout.cards.len() {
        let bounds = layout.cards[index].bounds;
        if layout.cards[index].visible {
            layers = layers.push(at(
                container(space())
                    .width(bounds.width + 2.0 * HALO)
                    .height(bounds.height + 2.0 * HALO)
                    .style(|_| container::Style {
                        background: Some(Background::Color(GLOW)),
                        border: border::rounded(CORNER + HALO),
                        ..container::Style::default()
                    }),
                Point::new(bounds.x - HALO, bounds.y - HALO),
            ));
        }
        layers = layers.push(at(card(layout, index, backdrop), Point::new(bounds.x, bounds.y)));
    }
    layers = layers.push(at(new_card(), Point::new(layout.new_card.x, layout.new_card.y)));
    for shown in &layout.windows {
        if let Some(titled) = titles.iter().find(|titled| titled.id == shown.id) {
            for element in window(shown.bounds, titled, selected == Some(shown.id)) {
                layers = layers.push(element);
            }
        }
    }
    layers = layers.push(
        container(keys())
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .padding(Padding {
                top: screen.height - KEYS_ABOVE - 11.0,
                ..Padding::ZERO
            }),
    );
    layers.into()
}
