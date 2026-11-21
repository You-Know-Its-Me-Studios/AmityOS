//! The launcher and the window switcher.
//!
//! Both work as specified in docs/specs/shell-behaviour.md and are drawn with the
//! design system's parts. The launcher's full design (screenshot 02) builds on this.

use amity_ui::{
    controls::key_cap,
    pressable::{pressable, Appearance},
    surfaces::panel,
    text::{font, label},
    theme,
    tokens::{metric, radius, typography},
};
use iced::{
    border,
    widget::{center, column, container, mouse_area, opaque, row, space, stack, text::Wrapping, text_input},
    Alignment, Background, Color, Element, Length, Padding,
};

use super::taskbar::picture;
use crate::{
    app::{Message, Shell, LAUNCHER_ROWS, QUERY_ID},
    logic::{application_name, ellipsize, initials, page_start},
    model::Picture,
};

/// Width of the launcher and switcher panels.
const PANEL_WIDTH: f32 = 672.0;

fn caption<'a>(content: impl Into<String>) -> amity_ui::text::Label<'a> {
    label(content, typography::CAPTION)
        .color(theme::muted())
        .wrapping(Wrapping::None)
}

fn overlay_panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .width(PANEL_WIDTH)
        .padding(24)
        .style(|_| container::Style {
            text_color: Some(theme::body()),
            ..panel(theme::glass(), theme::control_border(), radius::LAUNCHER)
        })
        .into()
}

fn tile<'a>(name: &str) -> Element<'a, Message> {
    picture(&Picture::Initials(initials(name)), 34.0)
}

/// The launcher: a search field over the installed applications.
pub fn launcher(shell: &Shell) -> Element<'_, Message> {
    let search = text_input("Search apps", &shell.query)
        .id(QUERY_ID)
        .on_input(Message::Query)
        .on_submit(Message::Submit)
        .padding(Padding::from([14.0, 18.0]))
        .size(18.0)
        .font(font(typography::LABEL))
        .style(|_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(theme::field_fill()),
                border: border::Border {
                    color: if focused {
                        theme::accent_soft()
                    } else {
                        theme::hairline()
                    },
                    width: 1.0,
                    radius: radius::CARD.into(),
                },
                icon: theme::muted(),
                placeholder: theme::muted(),
                value: theme::text(),
                selection: theme::selection_strong(),
            }
        });

    let mut results = column![].spacing(4);
    if shell.results.is_empty() {
        results = results.push(
            container(label("No matching applications", typography::BODY).color(theme::muted()))
                .padding(Padding::from([14.0, 12.0])),
        );
    }
    let first = page_start(shell.selected, LAUNCHER_ROWS);
    for row_index in first..shell.results.len().min(first + LAUNCHER_ROWS) {
        let Some(entry) = shell.result(row_index) else {
            continue;
        };
        let selected = row_index == shell.selected;
        let mut names = column![label(ellipsize(&entry.name, 60), typography::LABEL).color(theme::text())];
        if let Some(description) = entry.generic_name.as_ref().or(entry.comment.as_ref()) {
            names = names.push(caption(ellipsize(description, 80)));
        }
        results = results.push(
            pressable(
                row![tile(&entry.name), names]
                    .spacing(12)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8.0, 10.0]))
            .on_press(Message::Activate(row_index))
            .style(move |status| {
                if selected {
                    Appearance::filled(theme::selection_strong(), radius::CONTROL)
                } else if status.hovered {
                    Appearance::filled(theme::hover_fill(), radius::CONTROL)
                } else {
                    Appearance::clear(radius::CONTROL)
                }
            }),
        );
    }

    let mut footer = row![
        key_cap("Enter"),
        caption("Open"),
        space().width(8.0),
        key_cap("Esc"),
        caption("Close"),
        space().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if shell.results.len() > LAUNCHER_ROWS {
        let last = shell.results.len().min(first + LAUNCHER_ROWS);
        footer = footer.push(caption(format!(
            "{}–{} of {}",
            first + 1,
            last,
            shell.results.len()
        )));
    }

    let mut content = column![search, results].spacing(16);
    if let Some(error) = &shell.launch_error {
        content = content.push(label(error.clone(), typography::BODY).color(theme::danger()));
    }
    content = content.push(footer);

    let scrim = mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.4,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            }),
    )
    .on_press(Message::CloseLauncher);

    stack![
        scrim,
        container(opaque(overlay_panel(content)))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .padding(Padding {
                top: 120.0,
                ..Padding::ZERO
            }),
    ]
    .into()
}

/// The window switcher shown while Alt is held.
pub fn switcher(shell: &Shell) -> Element<'_, Message> {
    let Some(state) = &shell.switcher else {
        return space().into();
    };
    let mut rows = column![].spacing(4);
    for (index, id) in state.candidates.iter().enumerate() {
        let Some(window) = shell.windows.iter().find(|window| window.id == *id) else {
            continue;
        };
        let selected = index == state.selected;
        let name = application_name(&window.app_id, &shell.catalogue);
        let title = if window.title.is_empty() {
            name.clone()
        } else {
            window.title.clone()
        };
        let status = if window.minimized { "Minimized" } else { "Open" };
        rows = rows.push(
            container(
                row![
                    tile(&name),
                    column![
                        label(ellipsize(&title, 56), typography::LABEL).color(theme::text()),
                        caption(name),
                    ],
                    space().width(Length::Fill),
                    caption(status),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8.0, 10.0]))
            .style(move |_| container::Style {
                background: selected.then(|| Background::Color(theme::selection_strong())),
                border: border::rounded(radius::CONTROL),
                ..container::Style::default()
            }),
        );
    }
    let hint = row![
        key_cap("Tab"),
        caption("Next"),
        space().width(8.0),
        key_cap("Esc"),
        caption("Cancel")
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .height(metric::KEY_CAP);

    center(overlay_panel(column![rows, hint].spacing(16))).into()
}
