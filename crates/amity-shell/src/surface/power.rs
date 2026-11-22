//! The power dialog (design screenshot 14): shut down, restart, sleep or sign out, with
//! what would be lost named first.
//!
//! The dialog covers the screen with a scrim; the compositor blurs the desktop behind it.

use amity_ui::{
    controls::{button, button_appearance, button_with, ButtonKind, ButtonSize},
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::{avatar, panel},
    text::{label, shifted},
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, space},
    Alignment, Background, Color, Element, Length, Padding,
};

use crate::{
    app::Message,
    logic::confirm_label,
    model::{PowerChoice, PowerDialog},
    surface::taskbar::picture,
};

/// The veil over the blurred desktop: its colour and opacity are fitted on the
/// reference's backdrop.
const SCRIM: Color = Color::from_rgb(4.0 / 255.0, 4.0 / 255.0, 18.0 / 255.0);
const SCRIM_OPACITY: f32 = 0.597;
/// The dialog's own colour and how much of what is behind it that covers: fitted on the
/// reference, whose dialog is a little bluer where the backdrop glows.
const PANEL: Color = Color::from_rgb(16.4 / 255.0, 14.2 / 255.0, 37.9 / 255.0);
const PANEL_OPACITY: f32 = 0.90;
const WIDTH: f32 = 640.0;
/// The dialog's two buttons are rounder than large buttons elsewhere.
const LARGE_RADIUS: f32 = 10.0;
const AMBER: Color = Color::from_rgb(252.0 / 255.0, 211.0 / 255.0, 77.0 / 255.0);

fn tile<'a>(choice: PowerChoice, selected: bool) -> Element<'a, Message> {
    // The round symbols are drawn larger than the others, as in the reference; all of
    // them stand around the same middle.
    let (symbol, size) = match choice {
        PowerChoice::ShutDown => (Icon::Power, 24.0),
        PowerChoice::Restart => (Icon::Restart, 28.8),
        PowerChoice::Sleep => (Icon::Moon, 28.8),
        PowerChoice::SignOut => (Icon::SignOut, 24.0),
    };
    let grown = (size - 24.0) / 2.0;
    let weight = if selected { 600 } else { 500 };
    let symbol_color = if selected {
        theme::text()
    } else {
        Color::from_rgb8(0xE4, 0xE1, 0xF7)
    };
    pressable(
        column![
            space().height(29.5 - grown),
            icon(symbol, size, symbol_color),
            space().height(13.5 - grown),
            label(choice.label(), typography::LABEL.size(14.0, 20.0).weight(weight)).color(theme::text()),
        ]
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(112)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(Vertical::Top)
    .on_press(Message::PowerChoose(choice))
    .style(move |status| {
        if selected {
            let fill = theme::tinted(tokens::accent::VIOLET, 16);
            Appearance::filled(fill, 16.0).border(theme::accent_color(), 2.0)
        } else {
            let tint = if status.hovered || status.pressed { 9 } else { 5 };
            let fill = theme::tinted(ink::TEXT, tint);
            Appearance::filled(fill, 16.0).border(theme::over(theme::control_border(), fill), 1.0)
        }
    })
    .into()
}

/// What would be lost: applications with unsaved work, and tasks Amity is running.
fn warning<'a>(dialog: &'a PowerDialog) -> Option<Element<'a, Message>> {
    if dialog.unsaved.is_empty() && dialog.amity_tasks == 0 {
        return None;
    }
    let amber_line = Color {
        a: 0.198,
        ..theme::color(tokens::state::WARNING)
    };
    let mut content = column![];
    if !dialog.unsaved.is_empty() {
        let count = dialog.unsaved.len();
        let title = if count == 1 {
            "1 app has unsaved work".to_owned()
        } else {
            format!("{count} apps have unsaved work")
        };
        content = content.push(
            row![
                space().width(1),
                icon(Icon::AlertTriangle, 18.0, AMBER),
                space().width(8.5),
                label(title, typography::LABEL.size(14.0, 20.0).weight(600)).color(AMBER),
            ]
            .align_y(Alignment::Center)
            .height(20),
        );
        content = content.push(space().height(8));
        for (index, app) in dialog.unsaved.iter().enumerate() {
            let save: Element<'_, Message> = if !app.saveable {
                // An application that only holds back signing out cannot be asked to save.
                space().width(0).into()
            } else {
                button_with(
                    label("Save", typography::BUTTON.weight(400).size(12.0, 18.0)),
                    ButtonKind::Secondary,
                    ButtonSize::Inline,
                )
                .height(30)
                .padding(Padding::from([0.0, 11.3]))
                .on_press(Message::PowerSave(index))
                .into()
            };
            content = content.push(
                row![
                    space().width(2),
                    // A pixel above the middle of its row, where the reference has it.
                    shifted(picture(&app.picture, 16.0), 0.0, -1.0),
                    space().width(10),
                    label(app.app.clone(), typography::LABEL.size(14.0, 20.0)).color(theme::text()),
                    space().width(10),
                    // A document's name in monospace; an application's reason in words.
                    if app.saveable {
                        label(app.file.clone(), typography::CODE.size(13.0, 20.0)).color(theme::body())
                    } else {
                        label(app.file.clone(), typography::BODY.size(13.0, 20.0)).color(theme::body())
                    },
                    space().width(Length::Fill),
                    save,
                ]
                .align_y(Alignment::Center)
                .height(38),
            );
        }
    }
    if dialog.amity_tasks > 0 {
        if !dialog.unsaved.is_empty() {
            content =
                content
                    .push(space().height(6))
                    .push(container(space()).width(Length::Fill).height(1).style(move |_| {
                        container::Style {
                            background: Some(Background::Color(amber_line)),
                            ..container::Style::default()
                        }
                    }));
            content = content.push(space().height(12.5));
        }
        let tasks = if dialog.amity_tasks == 1 {
            "1 running task".to_owned()
        } else {
            format!("{} running tasks", dialog.amity_tasks)
        };
        content = content.push(
            row![
                space().width(2),
                emblem(16.0),
                space().width(11.5),
                label(
                    format!("Amity has {tasks}. It will pause and continue when you sign back in."),
                    typography::BODY.size(14.0, 20.0)
                )
                .color(Color::from_rgb8(0xE4, 0xE1, 0xF7)),
            ]
            .align_y(Alignment::Center)
            .height(20),
        );
    }
    let warning = theme::color(tokens::state::WARNING);
    let fill = Color { a: 0.075, ..warning };
    let edge = Color { a: 0.40, ..warning };
    Some(
        container(content)
            .width(Length::Fill)
            .padding(Padding {
                top: 16.0,
                right: 17.0,
                bottom: 15.5,
                left: 16.0,
            })
            .style(move |_| panel(fill, edge, tokens::radius::CARD))
            .into(),
    )
}

pub fn view(dialog: &PowerDialog) -> Element<'_, Message> {
    let initial = dialog.user.chars().next().unwrap_or('A');
    let header = row![
        avatar(initial, 48.0),
        space().width(14),
        column![
            label(dialog.user.clone(), typography::HEADING.size(18.0, 24.0)).color(theme::text()),
            label(
                format!("Signed in since {}", dialog.since),
                typography::SMALL.size(13.0, 18.0)
            )
            .color(theme::muted()),
        ],
    ]
    .align_y(Alignment::Center);

    let mut tiles = row![].spacing(12);
    for choice in PowerChoice::ALL {
        tiles = tiles.push(tile(choice, choice == dialog.choice));
    }

    let confirm = button(
        confirm_label(
            dialog.choice,
            dialog.unsaved.iter().filter(|app| app.saveable).count(),
            dialog.unsaved.iter().filter(|app| !app.saveable).count(),
        ),
        ButtonKind::Primary,
        ButtonSize::Large,
    )
    .height(44)
    .style(|status| button_appearance(ButtonKind::Primary, LARGE_RADIUS, status))
    .on_press(Message::PowerConfirm);
    let buttons = row![
        space().width(Length::Fill),
        button("Cancel", ButtonKind::Secondary, ButtonSize::Large)
            .style(|status| button_appearance(ButtonKind::Secondary, LARGE_RADIUS, status))
            .on_press(Message::PowerCancel),
        space().width(10),
        confirm,
    ]
    .align_y(Alignment::Center);

    let mut content = column![header, space().height(22), tiles, space().height(22)];
    if let Some(warning) = warning(dialog) {
        content = content.push(warning).push(space().height(22));
    }
    if let Some(error) = &dialog.error {
        content = content
            .push(label(error.clone(), typography::SMALL).color(theme::danger()))
            .push(space().height(12));
    }
    content = content.push(buttons);

    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let edge = theme::tinted(ink::TEXT, 10);
    let panel = container(content)
        .width(WIDTH)
        .padding(29)
        .style(move |_| panel(fill, edge, 24.0));
    let panel = cast(panel, tokens::shadow::DIALOG, 24.0);

    // The dialog stands above the middle of the screen, as in the reference.
    let placed = column![
        space().height(Length::FillPortion(150)),
        row![space().width(Length::Fill), panel, space().width(Length::Fill)],
        space().height(Length::FillPortion(247)),
    ];
    let scrim = Color {
        a: SCRIM_OPACITY,
        ..SCRIM
    };
    container(placed)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(scrim)),
            ..container::Style::default()
        })
        .into()
}
