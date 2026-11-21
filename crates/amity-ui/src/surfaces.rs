//! Surfaces: cards, tiles, glass panels, separators.
//!
//! Measurements are in `docs/design/system.md` section 8.3.

use iced::{
    border,
    widget::{column, container, Column, Container},
    Background, Border, Color, Element, Length, Padding, Shadow, Vector,
};

use crate::{
    icon::{icon, Icon},
    theme,
    tokens::{self, radius},
};

/// The iced shadow of a token shadow.
pub fn shadow(token: tokens::Shadow) -> Shadow {
    Shadow {
        color: theme::color(token.color),
        offset: Vector::new(0.0, token.offset_y),
        blur_radius: token.blur,
    }
}

/// A filled panel with a 1 px border of `edge` over its own fill.
pub fn panel(fill: Color, edge: Color, corner: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: theme::over(edge, fill),
            width: 1.0,
            radius: corner.into(),
        },
        ..container::Style::default()
    }
}

/// A card: raised fill, hairline border, radius 14.
///
/// The border takes 1 px on every side, as it does in the references: the helpers below
/// set a padding of 1. A caller that sets its own padding has to include that pixel.
pub fn card<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content)
        .padding(1)
        .style(|_| panel(theme::raised(), theme::hairline(), radius::CARD))
}

/// A card on the window background instead of the raised fill (state cards, the type
/// table of the design sheet).
pub fn flat_card<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content)
        .padding(1)
        .style(|_| panel(theme::surface(), theme::hairline(), radius::CARD))
}

/// The card through which Amity reports or offers something: accent tint and border.
pub fn accent_card<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content).padding(1).style(|_| {
        panel(
            theme::accent_card_fill(),
            theme::accent_card_border(),
            radius::CARD,
        )
    })
}

/// A warning card: amber tint and border.
pub fn warning_card<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content).padding(1).style(|_| {
        panel(
            theme::tinted(tokens::state::WARNING, tokens::tint::WARNING_FILL),
            theme::tinted(tokens::state::WARNING, tokens::tint::WARNING_BORDER),
            radius::CARD,
        )
    })
}

/// A translucent shell surface. The compositor blurs what is behind it.
pub fn glass<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    corner: f32,
) -> Container<'a, Message> {
    container(content)
        .padding(1)
        .style(move |_| panel(theme::glass(), theme::hairline(), corner))
}

/// Rows of a card with a 1 px separator between them.
pub fn rows<'a, Message: 'a>(items: impl IntoIterator<Item = Element<'a, Message>>) -> Column<'a, Message> {
    let mut list = column![];
    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            list = list.push(separator());
        }
        list = list.push(item);
    }
    list
}

/// A horizontal 1 px line between rows.
pub fn separator<'a, Message: 'a>() -> Container<'a, Message> {
    container("")
        .width(Length::Fill)
        .height(1.0)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::separator())),
            ..container::Style::default()
        })
}

/// A vertical 1 px line of the given height (taskbar sections): text at 13 %.
pub fn divider<'a, Message: 'a>(height: f32) -> Container<'a, Message> {
    container("")
        .width(1.0)
        .height(height)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::tinted(tokens::text::TEXT, 13))),
            ..container::Style::default()
        })
}

/// A square tile tinted with `color` that holds an icon (dialog and toast headers).
pub fn icon_tile<'a, Message: 'a>(symbol: Icon, color: Color, side: f32) -> Container<'a, Message> {
    container(icon(symbol, (side * 0.5).round(), color))
        .width(side)
        .height(side)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..color })),
            border: border::rounded(if side >= 44.0 {
                radius::TILE
            } else {
                radius::CONTROL
            }),
            ..container::Style::default()
        })
}

/// A round avatar with an initial.
pub fn avatar<'a, Message: 'a>(initial: char, side: f32) -> Container<'a, Message> {
    let letter = crate::text::label(
        initial.to_uppercase().to_string(),
        tokens::typography::SUBHEADING.size((side * 0.4).round(), side * 0.5),
    )
    .color(theme::color(tokens::accent::VIOLET_SOFT));
    container(letter)
        .width(side)
        .height(side)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::color(tokens::accent::VIOLET_DEEP))),
            border: border::rounded(side / 2.0),
            ..container::Style::default()
        })
}

/// A plain filled rectangle (swatches, bars, meters).
pub fn block<'a, Message: 'a>(fill: Color, corner: f32) -> Container<'a, Message> {
    container("").style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: border::rounded(corner),
        ..container::Style::default()
    })
}

/// Padding of a card row: 19 horizontally, including the card's border.
pub const ROW_PADDING: Padding = Padding {
    top: 0.0,
    right: 18.0,
    bottom: 0.0,
    left: 18.0,
};
