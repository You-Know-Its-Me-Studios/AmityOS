//! The dialog that says an application quit unexpectedly (design screenshot 23): which,
//! what Amity can say about it, the crash report systemd-coredump kept, and reopening it.
//!
//! The dialog stands on the desktop, which the background veils while it is open.

use amity_ui::{
    controls::button_appearance,
    controls::ButtonKind,
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::label,
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::Vertical,
    border,
    widget::{column, container, mouse_area, opaque, row, space, stack, text::Wrapping, Column},
    Alignment, Background, Color, Element, Length, Padding, Size,
};

use crate::{app::Message, model::CrashDialog};

pub const WIDTH: f32 = 600.0;
pub const CORNER: f32 = 22.0;
const PADDING: f32 = 29.0;
const TOP: f32 = 100.0;
/// The heights of the dialog's parts: its height follows from them.
const HEADER: f32 = 75.0;
const GAP: f32 = 20.0;
const AMITY: f32 = 151.0;
const AFTER_AMITY: f32 = 18.0;
const DETAILS_CLOSED: f32 = 40.0;
/// The details' heading, the room above its first line, a line, and the room under the
/// last.
const DETAILS_HEAD: f32 = 39.0;
const DETAILS_LINE: f32 = 19.0;
const DETAILS_FOOT: f32 = 17.0;
const AFTER_DETAILS: f32 = 18.0;
const BUTTONS: f32 = 40.0;
/// The danger tile's fill (danger at 14 % over the panel).
const DANGER_FILL: Color = Color::from_rgb(0x2F as f32 / 255.0, 0x1B as f32 / 255.0, 0x2D as f32 / 255.0);
/// Amity's card.
const AMITY_FILL: Color = Color::from_rgb(0x1A as f32 / 255.0, 0x14 as f32 / 255.0, 0x37 as f32 / 255.0);
const AMITY_BORDER: Color = Color::from_rgb(0x4B as f32 / 255.0, 0x3D as f32 / 255.0, 0x7B as f32 / 255.0);
const AMITY_TEXT: Color = Color::from_rgb(0xE4 as f32 / 255.0, 0xE1 as f32 / 255.0, 0xF7 as f32 / 255.0);
/// The primary buttons here are the plain violet.
const VIOLET: Color = Color::from_rgb(0x8B as f32 / 255.0, 0x5C as f32 / 255.0, 0xF6 as f32 / 255.0);

fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// The height of the technical details' card.
fn details_height(dialog: &CrashDialog) -> f32 {
    if dialog.details_open {
        DETAILS_HEAD + dialog.lines.len() as f32 * DETAILS_LINE + DETAILS_FOOT
    } else {
        DETAILS_CLOSED
    }
}

/// The panel's place and size on a screen of `screen`: centred, 100 from the top (less
/// on a screen too low for it).
pub fn place(dialog: &CrashDialog, screen: Size) -> (f32, f32, f32, f32) {
    let height =
        PADDING * 2.0 + HEADER + GAP + AMITY + AFTER_AMITY + details_height(dialog) + AFTER_DETAILS + BUTTONS;
    let left = ((screen.width - WIDTH) / 2.0).round().max(0.0);
    let top = TOP.min(((screen.height - height) / 2.0).max(0.0)).round();
    (left, top, WIDTH, height)
}

fn primary<'a>(
    words: &'a str,
    size: f32,
    weight: u16,
    height: f32,
    press: Option<Message>,
) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(label(words, typography::BUTTON.weight(weight).size(size, 18.0)).color(Color::WHITE))
        .height(height)
        .padding(Padding::from([0.0, if height >= 40.0 { 20.0 } else { 14.0 }]))
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let fill = if !enabled {
                Color { a: 0.4, ..VIOLET }
            } else if status.pressed {
                theme::tinted(tokens::Color::rgb(0x8B5CF6), 85)
            } else {
                VIOLET
            };
            Appearance::filled(fill, if height >= 40.0 { 9.0 } else { 8.0 })
        })
        .into()
}

fn outlined<'a>(
    words: &'a str,
    size: f32,
    weight: u16,
    height: f32,
    corner: f32,
    press: Message,
) -> Element<'a, Message> {
    pressable(label(words, typography::BUTTON.weight(weight).size(size, 18.0)).color(theme::text()))
        .height(height)
        .padding(Padding::from([0.0, if height >= 40.0 { 17.0 } else { 15.0 }]))
        .center()
        .on_press(press)
        .style(move |status| button_appearance(ButtonKind::Secondary, corner, status))
        .into()
}

pub fn view(dialog: &CrashDialog, screen: Size) -> Element<'_, Message> {
    let danger = theme::danger();
    let tile = container(icon(Icon::AlertTriangle, 24.0, danger))
        .width(52)
        .height(52)
        .align_x(Alignment::Center)
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(DANGER_FILL)),
            border: border::rounded(14.0),
            ..container::Style::default()
        });
    let header = row![
        tile,
        space().width(16),
        column![
            label(
                format!("{} quit unexpectedly", dialog.name),
                typography::DIALOG_TITLE
            )
            .color(theme::text())
            .wrapping(Wrapping::None),
            space().height(5),
            label(dialog.body.clone(), typography::BODY.size(14.0, 22.0))
                .color(theme::body())
                .wrapping(Wrapping::Word)
                .width(Length::Fill),
        ],
    ]
    .height(HEADER);

    let amity = container(
        column![
            row![
                emblem(18.0),
                space().width(9),
                label(
                    dialog.amity_title.clone(),
                    typography::LABEL_STRONG.size(14.0, 20.0)
                )
                .color(theme::text()),
            ]
            .align_y(Alignment::Center),
            space().height(8),
            container(
                label(dialog.amity_text.clone(), typography::BODY.size(14.0, 22.0))
                    .color(AMITY_TEXT)
                    .wrapping(Wrapping::Word)
                    .width(Length::Fill),
            )
            .height(44),
            space().height(Length::Fill),
            row![
                primary("Show fix", 13.0, 500, 34.0, None),
                space().width(8),
                outlined("Ask a follow-up", 13.0, 400, 34.0, 9.0, Message::CrashAsk),
            ],
        ]
        .padding(Padding {
            top: 17.0,
            right: 17.0,
            bottom: 16.0,
            left: 17.0,
        }),
    )
    .width(Length::Fill)
    .height(AMITY)
    .style(|_| panel(AMITY_FILL, AMITY_BORDER, 14.0));

    let disclosure = pressable(
        row![
            icon(
                if dialog.details_open {
                    Icon::TriangleDown
                } else {
                    Icon::TriangleRight
                },
                10.0,
                theme::body()
            ),
            space().width(5),
            label(
                "Technical details",
                typography::LABEL.weight(500).size(13.0, 18.0)
            )
            .color(theme::body()),
        ]
        .align_y(Alignment::Center),
    )
    .on_press(Message::CrashDetails)
    .style(|_| Appearance::clear(4.0));
    let mut details: Column<'_, Message> = column![disclosure];
    if dialog.details_open {
        details = details.push(space().height(9.5));
        let code = typography::CODE.size(12.0, 19.0);
        for (name, value, place) in &dialog.lines {
            details = details.push(
                row![
                    container(label(name.clone(), code).color(theme::body())).width(72),
                    // Values are on a grid of the code face's characters: a value with a
                    // place beside it is shortened to the 20 characters before the place.
                    container(
                        label(
                            if place.is_empty() {
                                value.clone()
                            } else {
                                crate::logic::ellipsize(value, 20)
                            },
                            code
                        )
                        .color(theme::body())
                        .wrapping(Wrapping::None)
                    )
                    .width(if place.is_empty() {
                        Length::Fill
                    } else {
                        Length::Fixed(151.2)
                    })
                    .clip(true),
                    label(place.clone(), code)
                        .color(theme::body())
                        .wrapping(Wrapping::None),
                ]
                .height(DETAILS_LINE)
                .align_y(Alignment::Center),
            );
        }
    }
    let details = container(details.padding(Padding {
        top: 13.0,
        right: 15.0,
        bottom: 0.0,
        left: 15.0,
    }))
    .width(Length::Fill)
    .height(details_height(dialog))
    .clip(true)
    .style(|_| panel(theme::raised(), theme::hairline(), 12.0));

    let check = pressable(if dialog.include {
        Element::from(icon(Icon::Check, 12.0, Color::WHITE))
    } else {
        Element::from(space())
    })
    .width(16)
    .height(16)
    .center()
    .on_press(Message::CrashInclude)
    .style(move |_| {
        if dialog.include {
            Appearance::filled(VIOLET, 4.0)
        } else {
            Appearance::clear(4.0).border(theme::control_border(), 1.0)
        }
    });
    let sent: Element<'_, Message> = match &dialog.sent {
        Some(words) => label(words.clone(), typography::SMALL.size(13.0, 18.0))
            .color(theme::muted())
            .wrapping(Wrapping::None)
            .into(),
        None => row![
            check,
            space().width(12),
            label(
                "Include recovery details in report",
                typography::SMALL.size(13.0, 18.0)
            )
            .color(theme::body()),
        ]
        .align_y(Alignment::Center)
        .into(),
    };
    let close = pressable(label("Close", typography::BODY.size(14.0, 20.0)).color(theme::body()))
        .height(BUTTONS)
        .padding(Padding::from([0.0, 14.0]))
        .center()
        .on_press(Message::CrashClose)
        .style(|status| {
            if status.hovered || status.pressed {
                Appearance::filled(theme::hover_fill(), 9.0)
            } else {
                Appearance::clear(9.0)
            }
        });
    let footer = row![
        container(sent).padding(Padding {
            left: 4.0,
            ..Padding::ZERO
        }),
        space().width(Length::Fill),
        close,
        space().width(13),
        outlined("Send report", 14.0, 500, BUTTONS, 10.0, Message::CrashSend),
        space().width(10),
        primary(
            "Reopen",
            14.0,
            600,
            BUTTONS,
            dialog.reopen.then_some(Message::CrashReopen)
        ),
    ]
    .align_y(Alignment::Center)
    .height(BUTTONS);

    let content = column![
        header,
        space().height(GAP),
        amity,
        space().height(AFTER_AMITY),
        details,
        space().height(AFTER_DETAILS),
        footer,
    ];
    let (left, top, _, height) = place(dialog, screen);
    let panel = container(content)
        .width(WIDTH)
        .height(height)
        .padding(PADDING)
        .style(move |_| panel(theme::surface(), over(11), CORNER));
    let panel = cast(panel, tokens::shadow::CRASH, CORNER);
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill));
    stack![
        beside,
        container(opaque(panel)).padding(Padding {
            top,
            left,
            ..Padding::ZERO
        }),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_stands_where_its_reference_has_it() {
        // Screenshot 23: six lines of details; the panel is at 420, 100 and 600 by 550.
        let dialog = CrashDialog {
            details_open: true,
            lines: vec![(String::new(), String::new(), String::new()); 6],
            ..CrashDialog::default()
        };
        assert_eq!(
            place(&dialog, Size::new(1440.0, 900.0)),
            (420.0, 100.0, 600.0, 550.0)
        );
    }
}
