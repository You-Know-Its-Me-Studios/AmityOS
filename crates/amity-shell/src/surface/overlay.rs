//! The window switcher.
//!
//! It works as specified in docs/specs/shell-behaviour.md and is drawn with the design
//! system's parts. The launcher is in `launcher.rs`.

use amity_ui::{
    controls::key_cap,
    surfaces::panel,
    text::label,
    theme,
    tokens::{metric, radius, typography},
};
use iced::{
    border,
    widget::{center, column, container, row, space, text::Wrapping},
    Alignment, Background, Element, Length, Padding,
};

use super::taskbar::picture;
use crate::{
    app::{Message, Shell},
    logic::{application_name, ellipsize, initials},
    model::Picture,
};

/// Width of the switcher's panel.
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
