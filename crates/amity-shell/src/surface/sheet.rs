//! The shortcut sheet (design screenshot 27): every keyboard shortcut on one screen, in
//! six cards, with a field that searches them.
//!
//! The sheet covers the screen with a scrim; the compositor blurs the desktop behind it.
//! What it lists is the table of `amity_config::shortcuts`, with the keys as the user's
//! settings have them. A shortcut whose screen is not built yet is shown fainter.

use amity_config::shortcuts::{SheetGroup, SheetRow};
use amity_ui::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    surfaces::panel,
    text::{font, label},
    theme,
    tokens::{text as ink, typography},
};
use iced::{
    alignment::Vertical,
    border,
    widget::{
        column, container, row, space,
        text::{LineHeight, Wrapping},
        text_input,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Pixels,
};

use crate::{app::Message, model::SheetState};

/// Widget id of the sheet's search field.
pub const SEARCH_ID: &str = "shortcut-search";
/// The veil over the blurred desktop: fitted on the reference's backdrop.
const SCRIM: Color = Color::from_rgb(5.0 / 255.0, 4.0 / 255.0, 18.0 / 255.0);
const SCRIM_OPACITY: f32 = 0.748;
/// The cards' own colour and how much of the scrim behind them that covers: fitted on
/// the empty parts of the reference's cards. The same colour as the launcher's panel.
const CARD: Color = Color::from_rgb(15.8 / 255.0, 13.4 / 255.0, 37.0 / 255.0);
const CARD_OPACITY: f32 = 0.855;
/// From the screen's edges to the sheet's content, and between its cards.
const MARGIN: f32 = 64.0;
const GAP: f32 = 16.0;
/// A card: five rows under a heading.
const CARD_HEIGHT: f32 = 251.0;
const ROW: f32 = 38.0;
/// Text on the sheet: lighter than body text.
const TEXT: Color = Color::from_rgb(228.0 / 255.0, 225.0 / 255.0, 247.0 / 255.0);

/// A wash of the text colour at `percent`: the sheet's parts are washes over what they
/// stand on.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

fn dimmed(color: Color, available: bool) -> Color {
    if available {
        color
    } else {
        Color {
            a: color.a * 0.45,
            ..color
        }
    }
}

/// A key cap of a row: outlined, 23 high, as wide as its text and 8.6 at each side
/// (measured: "Super" 51.4, "L" 24.4).
fn cap<'a>(text: &str, available: bool) -> Element<'a, Message> {
    let fill = over(8);
    container(
        label(text.to_owned(), typography::CAPTION.size(12.0, 16.0))
            .color(dimmed(TEXT, available))
            .wrapping(Wrapping::None)
            .nudge(-0.5),
    )
    .height(23)
    .padding(Padding::from([0.0, 8.95]))
    .align_y(Vertical::Center)
    .style(move |_| panel(fill, over(15), 5.5))
    .into()
}

/// A key cap in running text: filled, 20 high (the hint under the title).
fn small_cap<'a>(text: &'static str) -> Element<'a, Message> {
    container(
        label(text, typography::CAPTION.weight(400).size(12.0, 16.0))
            .color(TEXT)
            .nudge(-0.5),
    )
    .height(20)
    .padding(Padding::from([0.0, 6.3]))
    .align_y(Vertical::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(over(10))),
        border: border::rounded(6.5),
        ..container::Style::default()
    })
    .into()
}

fn shortcut<'a>(shortcut: &'a SheetRow) -> Element<'a, Message> {
    let mut caps = row![].spacing(4.4).align_y(Alignment::Center);
    for text in &shortcut.caps {
        caps = caps.push(cap(text, shortcut.available));
    }
    row![
        label(shortcut.label.clone(), typography::BODY.size(14.0, 20.0))
            .color(dimmed(TEXT, shortcut.available))
            .wrapping(Wrapping::None),
        space().width(Length::Fill),
        caps,
    ]
    .align_y(Alignment::Center)
    .height(ROW)
    .into()
}

fn card<'a>(group: &'a SheetGroup, width: f32) -> Element<'a, Message> {
    // Upper case and not spaced out, like the launcher's section labels.
    let heading = amity_ui::tokens::TypeStyle {
        letter_spacing: 0.0,
        ..typography::OVERLINE
    };
    let mut content = column![
        container(label(group.title, heading).color(theme::accent_soft()))
            .height(16)
            .align_y(Vertical::Center),
        space().height(10),
    ];
    for row in &group.rows {
        content = content.push(shortcut(row));
    }
    let fill = Color {
        a: CARD_OPACITY,
        ..CARD
    };
    container(content)
        .width(width)
        .height(CARD_HEIGHT)
        .padding(Padding {
            top: 18.5,
            right: 18.95,
            bottom: 0.0,
            left: 19.0,
        })
        .style(move |_| panel(fill, over(10), 16.0))
        .into()
}

/// The field that searches the shortcuts. It has the keyboard while the sheet is open.
fn search<'a>(state: &'a SheetState) -> Element<'a, Message> {
    let style = typography::BODY.size(14.0, 20.0);
    let input = text_input("Search shortcuts", &state.query)
        .id(SEARCH_ID)
        .on_input(Message::SheetQuery)
        .font(font(style))
        .size(style.size)
        .line_height(LineHeight::Absolute(Pixels(style.line_height)))
        .padding(0)
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: theme::muted(),
            // The reference's placeholder is the browser's own grey.
            placeholder: Color::from_rgb8(0x75, 0x75, 0x75),
            value: theme::text(),
            selection: theme::selection_strong(),
        });
    let fill = over(6);
    let edge = Color {
        a: 0.40,
        ..theme::accent_mid()
    };
    container(
        row![
            space().width(15),
            icon(Icon::Search, 16.0, theme::accent_soft()),
            space().width(12),
            input,
            space().width(12),
        ]
        .align_y(Alignment::Center),
    )
    .width(380)
    .height(44)
    .align_y(Vertical::Center)
    .style(move |_| panel(fill, edge, 12.0))
    .into()
}

fn close<'a>() -> Element<'a, Message> {
    pressable(icon(Icon::X, 20.0, TEXT))
        .width(44)
        .height(44)
        .center()
        .on_press(Message::CloseSheet)
        .style(|status| {
            let wash = if status.hovered || status.pressed { 12 } else { 8 };
            Appearance::filled(over(wash), 12.0)
        })
        .into()
}

pub fn view(state: &SheetState) -> Element<'_, Message> {
    let words = |text: &'static str| {
        label(text, typography::BODY.size(14.0, 19.0))
            .color(theme::body())
            .nudge(-1.0)
    };
    let hint = row![
        words("Press"),
        space().width(4),
        small_cap("Super"),
        space().width(4),
        small_cap("/"),
        space().width(3),
        words("any time to show this"),
    ]
    .align_y(Alignment::Center)
    .height(20);
    let header = row![
        column![
            label("Keyboard shortcuts", typography::DISPLAY)
                .color(theme::text())
                .nudge(-1.5),
            space().height(2.5),
            hint,
        ],
        space().width(Length::Fill),
        column![space().height(8), row![search(state), space().width(20), close()]],
    ];

    // Three cards in a row, on whole pixels as the reference has them: 427, 426, 427.
    let mut cards = column![].spacing(GAP);
    for line in state.shown.chunks(3) {
        let mut cells = row![].spacing(GAP);
        for (index, group) in line.iter().enumerate() {
            cells = cells.push(card(group, if index == 1 { 426.0 } else { 427.0 }));
        }
        cards = cards.push(cells);
    }
    let body: Element<'_, Message> = if state.shown.is_empty() {
        container(
            label(
                format!("No shortcut matches “{}”", state.query.trim()),
                typography::BODY.size(14.4, 20.0),
            )
            .color(theme::muted()),
        )
        .height(CARD_HEIGHT)
        .padding(Padding::from([18.5, 2.0]))
        .into()
    } else {
        cards.into()
    };

    container(
        container(column![header, space().height(21.5), body])
            .width(1312.0 + 2.0 * MARGIN)
            .padding(Padding {
                top: 41.0,
                right: MARGIN,
                bottom: 0.0,
                left: MARGIN,
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(Color {
            a: SCRIM_OPACITY,
            ..SCRIM
        })),
        text_color: Some(theme::body()),
        ..container::Style::default()
    })
    .into()
}
