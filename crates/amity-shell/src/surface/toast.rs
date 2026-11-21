//! Notifications at the top right of the screen (design screenshot 01).

use amity_ui::{
    controls::{button, ButtonKind, ButtonSize},
    icon::Icon,
    surfaces::{icon_tile, panel},
    text::label,
    theme,
    tokens::{radius, typography},
};
use iced::{
    widget::{column, container, row, space},
    Alignment, Element, Length, Padding,
};

use crate::{
    app::Message,
    model::{Toast, ToastKind},
};

/// Width of a toast.
pub const WIDTH: f32 = 344.0;
/// Height of a toast with actions, and without.
pub const HEIGHT: f32 = 116.0;
pub const HEIGHT_PLAIN: f32 = 72.0;
/// Distance from the top and right edges of the screen, and between toasts.
pub const MARGIN: f32 = 20.0;
pub const GAP: f32 = 12.0;

pub fn height_of(toast: &Toast) -> f32 {
    if toast.actions.is_empty() {
        HEIGHT_PLAIN
    } else {
        HEIGHT
    }
}

/// Height of the surface that holds `toasts`.
pub fn stack_height(toasts: &[Toast]) -> f32 {
    let cards: f32 = toasts.iter().map(height_of).sum();
    cards + GAP * toasts.len().saturating_sub(1) as f32
}

fn card<'a>(toast: &'a Toast) -> Element<'a, Message> {
    let (symbol, color) = match toast.kind {
        ToastKind::Success => (Icon::Check, theme::success()),
        ToastKind::Warning => (Icon::AlertTriangle, theme::warning()),
        ToastKind::Failure => (Icon::X, theme::danger()),
        ToastKind::Information => (Icon::Info, theme::accent_soft()),
    };
    let mut text = column![
        row![
            label(toast.title.clone(), typography::LABEL_STRONG.size(14.0, 20.0)).color(theme::text()),
            space().width(Length::Fill),
            column![
                space().height(2),
                label(
                    toast.age.clone(),
                    typography::CAPTION.weight(400).size(12.0, 18.0)
                )
                .color(theme::muted()),
            ],
        ]
        .align_y(Alignment::Center),
        label(toast.detail.clone(), typography::CODE.size(13.0, 20.0)).color(theme::muted()),
    ]
    .width(Length::Fill);
    if !toast.actions.is_empty() {
        let mut actions = row![].spacing(8).align_y(Alignment::Start);
        for (index, action) in toast.actions.iter().enumerate() {
            let kind = if index == 0 {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            actions = actions.push(
                button(action.label.clone(), kind, ButtonSize::Compact)
                    .on_press(Message::ToastAction(toast.id, action.key.clone())),
            );
        }
        // An outlined button is 2 px taller; the row is placed by the filled one.
        text = text.push(space().height(11.5)).push(actions);
    }
    container(row![
        column![space().height(2), icon_tile(symbol, color, 36.0)],
        space().width(12),
        text,
    ])
    .width(WIDTH)
    .height(height_of(toast))
    .padding(Padding {
        top: 15.5,
        right: 17.0,
        bottom: 0.0,
        left: 17.0,
    })
    .style(|_| panel(theme::glass(), theme::hairline(), radius::WINDOW))
    .into()
}

/// The toast surface: the cards from the newest down.
pub fn view(toasts: &[Toast]) -> Element<'_, Message> {
    column(toasts.iter().map(card)).spacing(GAP).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ToastAction;

    fn toast(actions: usize) -> Toast {
        Toast {
            id: 1,
            kind: ToastKind::Information,
            title: String::new(),
            detail: String::new(),
            age: String::new(),
            actions: (0..actions)
                .map(|n| ToastAction {
                    label: n.to_string(),
                    key: n.to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn the_surface_is_as_high_as_its_cards_and_gaps() {
        assert_eq!(stack_height(&[]), 0.0);
        assert_eq!(stack_height(&[toast(2)]), HEIGHT);
        assert_eq!(stack_height(&[toast(2), toast(0)]), HEIGHT + GAP + HEIGHT_PLAIN);
    }
}
