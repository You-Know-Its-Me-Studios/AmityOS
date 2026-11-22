//! The snap layouts (design screenshot 10): six ways of sharing the screen, each drawn as
//! a tile of its zones. A press on a zone puts the window there; "Let Amity arrange this
//! workspace" asks Amity. On a surface that covers the screen: a press beside it closes
//! it. Measured on screenshot 10.

use amity_ipc::snap::LAYOUTS;
use amity_ui::{
    icon::emblem,
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::label,
    theme,
    tokens::{self, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, mouse_area, opaque, row, space, stack, text::Wrapping, Column, Row},
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Size,
};

use crate::app::Message;

pub const SIZE: Size = Size::new(268.0, 213.0);
pub const CORNER: f32 = 16.0;
const PADDING: f32 = 15.0;
const TILE: Size = Size::new(74.0, 52.0);
const TILE_GAP: f32 = 8.0;
const ZONE_GAP: f32 = 4.0;
const FILL: Color = Color::from_rgba8(0x10, 0x0E, 0x25, 0.94);
const EDGE: Color = Color::from_rgb8(0x39, 0x37, 0x4C);
const TILE_FILL: Color = Color::from_rgb8(0x23, 0x21, 0x38);
const TILE_EDGE: Color = Color::from_rgb8(0x38, 0x36, 0x4B);
const ZONE: Color = Color::from_rgb8(0x56, 0x50, 0x79);
const LIT_TILE_FILL: Color = Color::from_rgb8(0x2D, 0x24, 0x50);
const LIT_ZONE: Color = Color::from_rgb8(0x61, 0x56, 0x8C);
const ACCENT: Color = Color::from_rgb8(0xA7, 0x8B, 0xFA);
const AMITY_FILL: Color = Color::from_rgb8(0x33, 0x27, 0x59);

/// The snap layouts as they are open.
#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    /// The window they snap.
    pub window: u64,
    /// The top left corner, in the surface.
    pub at: Point,
    /// The zone under the pointer: layout and zone.
    pub hovered: Option<(u8, u8)>,
    /// Amity was asked to arrange the workspace and has not answered.
    pub asking: bool,
}

fn zone<'a>(picker: &Picker, layout: u8, index: u8) -> Element<'a, Message> {
    let lit_tile = picker.hovered.is_some_and(|(hovered, _)| hovered == layout);
    let lit = picker.hovered == Some((layout, index));
    let color = if lit {
        ACCENT
    } else if lit_tile {
        LIT_ZONE
    } else {
        ZONE
    };
    mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: iced::border::rounded(3.0),
                ..container::Style::default()
            }),
    )
    .on_enter(Message::SnapHover(Some((layout, index))))
    .on_exit(Message::SnapHover(None))
    .on_press(Message::SnapChose(layout, index))
    .into()
}

/// The zones of a layout, as rows and columns (their fractions are those of
/// `amity_ipc::snap::LAYOUTS`).
fn zones<'a>(picker: &Picker, layout: u8) -> Element<'a, Message> {
    let z = |index: u8| zone(picker, layout, index);
    let portion =
        |element: Element<'a, Message>, part: u16| container(element).width(Length::FillPortion(part));
    match layout {
        0 => row![portion(z(0), 1), portion(z(1), 1)].spacing(ZONE_GAP).into(),
        1 => row![portion(z(0), 2), portion(z(1), 1)].spacing(ZONE_GAP).into(),
        2 => row![portion(z(0), 1), portion(z(1), 1), portion(z(2), 1)]
            .spacing(ZONE_GAP)
            .into(),
        3 => row![
            portion(z(0), 1),
            container(column![z(1), z(2)].spacing(ZONE_GAP)).width(Length::FillPortion(1)),
        ]
        .spacing(ZONE_GAP)
        .into(),
        4 => column![
            row![z(0), z(1)].spacing(ZONE_GAP).height(Length::Fill),
            row![z(2), z(3)].spacing(ZONE_GAP).height(Length::Fill),
        ]
        .spacing(ZONE_GAP)
        .into(),
        _ => column![
            container(row![portion(z(0), 2), portion(z(1), 1)].spacing(ZONE_GAP))
                .height(Length::FillPortion(2)),
            container(z(2)).height(Length::FillPortion(1)),
        ]
        .spacing(ZONE_GAP)
        .into(),
    }
}

fn tile<'a>(picker: &Picker, layout: u8) -> Element<'a, Message> {
    let lit = picker.hovered.is_some_and(|(hovered, _)| hovered == layout);
    container(zones(picker, layout))
        .width(TILE.width)
        .height(TILE.height)
        .padding(6.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(if lit { LIT_TILE_FILL } else { TILE_FILL })),
            border: Border {
                color: if lit { ACCENT } else { TILE_EDGE },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The picker on a surface that covers the screen.
pub fn view<'a>(picker: &Picker) -> Element<'a, Message> {
    let mut tiles: Column<'a, Message> = column![].spacing(TILE_GAP);
    for first in [0u8, 3] {
        let mut line: Row<'a, Message> = row![].spacing(TILE_GAP);
        for layout in first..first + 3 {
            if usize::from(layout) < LAYOUTS.len() {
                line = line.push(tile(picker, layout));
            }
        }
        tiles = tiles.push(line);
    }
    let words = if picker.asking {
        "Asking Amity…"
    } else {
        "Let Amity arrange this workspace"
    };
    let amity = pressable(
        row![
            emblem(14.0),
            // The words wrap onto two lines, as in the reference.
            container(
                container(
                    label(words, typography::BODY.size(13.0, 16.0))
                        .color(theme::text())
                        .align_x(Horizontal::Center),
                )
                .max_width(150.0),
            )
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        ]
        .align_y(Alignment::Center)
        .padding(Padding::from([0.0, 6.0])),
    )
    .width(Length::Fill)
    .height(36.0)
    .on_press(Message::SnapAmity)
    .style(|status| {
        Appearance::filled(
            if status.hovered {
                Color::from_rgb8(0x3D, 0x30, 0x68)
            } else {
                AMITY_FILL
            },
            8.0,
        )
    });
    let content = column![
        container(
            label("Snap layout", typography::OVERLINE)
                .color(theme::muted())
                .wrapping(Wrapping::None),
        )
        .height(16.0)
        .align_y(Vertical::Center),
        tiles,
        amity,
    ]
    .spacing(10.0);
    let border = EDGE;
    let face = cast(
        container(content)
            .width(SIZE.width)
            .height(SIZE.height)
            .padding(Padding {
                top: 14.0,
                left: PADDING,
                right: PADDING,
                bottom: PADDING,
            })
            .style(move |_| panel(FILL, border, CORNER)),
        tokens::shadow::MENU,
        CORNER,
    );
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseSnap)
        .on_right_press(Message::CloseSnap);
    stack![
        beside,
        container(opaque(face))
            .padding(Padding {
                top: picker.at.y,
                left: picker.at.x,
                ..Padding::ZERO
            })
            .align_y(Vertical::Top),
    ]
    .into()
}
