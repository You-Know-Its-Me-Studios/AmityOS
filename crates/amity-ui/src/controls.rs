//! Controls: buttons, switches, checkboxes, key caps, tags, segmented controls.
//!
//! Measurements are in `docs/design/system.md` section 8.

use iced::{
    alignment, border,
    widget::{container, row, Container},
    Alignment, Background, Border, Color, Element, Length, Padding,
};

use crate::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance, Pressable, Status},
    text::label,
    theme,
    tokens::{metric, radius, typography},
};

/// The seven button looks of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Accent fill: the one action a surface wants.
    Primary,
    /// Outline.
    Secondary,
    /// Text only.
    Quiet,
    /// Accent tint, for an action attached to content ("Insert into project").
    Tinted,
    /// Light fill on dark: the approving answer of a permission prompt.
    Light,
    /// Red outline: a destructive action that needs a deliberate click.
    DangerOutline,
    /// Red text: a destructive action in a row or a menu.
    DangerText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    /// Dialog footers.
    Large,
    /// Pages and cards.
    Default,
    /// Toasts, cards inside dialogs.
    Compact,
    /// Buttons in list rows.
    Inline,
}

impl ButtonSize {
    /// Height of a filled button. An outlined one is 2 px taller and wider: its border
    /// sits outside this box (measured on screenshots 04, 14 and 15).
    pub const fn height(self) -> f32 {
        match self {
            ButtonSize::Large => metric::BUTTON_LARGE,
            ButtonSize::Default => metric::BUTTON,
            ButtonSize::Compact => metric::BUTTON_COMPACT,
            ButtonSize::Inline => metric::BUTTON_INLINE,
        }
    }

    pub const fn padding(self) -> f32 {
        match self {
            ButtonSize::Large => 18.0,
            ButtonSize::Default => 14.0,
            ButtonSize::Compact => 12.0,
            ButtonSize::Inline => 10.0,
        }
    }

    pub const fn radius(self) -> f32 {
        match self {
            ButtonSize::Large => radius::FIELD,
            ButtonSize::Default | ButtonSize::Compact => radius::CONTROL,
            ButtonSize::Inline => radius::SMALL,
        }
    }
}

/// The look of a button of `kind` in a status.
pub fn button_appearance(kind: ButtonKind, corner: f32, status: Status) -> Appearance {
    // Hover lightens and press darkens a fill by 6 %; clear buttons get a tint instead.
    let lift = |fill: Color| {
        if status.pressed {
            theme::shade(fill, -0.06)
        } else if status.hovered {
            theme::shade(fill, 0.06)
        } else {
            fill
        }
    };
    let wash = || {
        if status.pressed {
            Some(Background::Color(theme::pressed_fill()))
        } else if status.hovered {
            Some(Background::Color(theme::hover_fill()))
        } else {
            None
        }
    };
    let mut appearance = match kind {
        ButtonKind::Primary => {
            Appearance::filled(lift(theme::accent_action()), corner).text(theme::on_accent())
        }
        ButtonKind::Light => Appearance::filled(lift(theme::text()), corner).text(theme::ground()),
        ButtonKind::Tinted => Appearance::filled(lift(theme::selection_strong()), corner).text(theme::text()),
        ButtonKind::Secondary => Appearance {
            background: wash(),
            ..Appearance::clear(corner)
                .border(theme::control_border(), 1.0)
                .text(theme::text())
        },
        ButtonKind::Quiet => Appearance {
            background: wash(),
            ..Appearance::clear(corner).text(theme::body())
        },
        ButtonKind::DangerOutline => Appearance {
            background: wash(),
            ..Appearance::clear(corner)
                .border(
                    Color {
                        a: 0.6,
                        ..theme::danger()
                    },
                    1.0,
                )
                .text(theme::danger())
        },
        ButtonKind::DangerText => Appearance {
            background: wash(),
            ..Appearance::clear(corner).text(theme::danger())
        },
    };
    if status.disabled {
        appearance.opacity = 0.45;
    }
    appearance
}

/// A button around any content.
pub fn button_with<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    kind: ButtonKind,
    size: ButtonSize,
) -> Pressable<'a, Message> {
    let corner = size.radius();
    let border = match kind {
        ButtonKind::Secondary | ButtonKind::DangerOutline => 1.0,
        _ => 0.0,
    };
    pressable(content)
        .height(size.height() + 2.0 * border)
        .padding(Padding::from([0.0, size.padding() + border]))
        .center()
        .style(move |status| button_appearance(kind, corner, status))
}

/// A button with a text label. Attach the action with `.on_press(..)`.
pub fn button<'a, Message: Clone + 'a>(
    text: impl Into<String>,
    kind: ButtonKind,
    size: ButtonSize,
) -> Pressable<'a, Message> {
    button_with(label(text, label_style(kind, size)), kind, size)
}

/// The type style of a button's label: 14 px in the large buttons of dialogs, 13 px in
/// all others.
pub fn label_style(kind: ButtonKind, size: ButtonSize) -> crate::tokens::TypeStyle {
    match (size, kind) {
        (ButtonSize::Large, ButtonKind::Primary | ButtonKind::Light) => typography::BUTTON_LARGE,
        (ButtonSize::Large, _) => typography::BUTTON_LARGE.weight(500),
        _ => typography::BUTTON,
    }
}

/// A button with an icon before its label.
pub fn icon_button<'a, Message: Clone + 'a>(
    symbol: Icon,
    text: impl Into<String>,
    kind: ButtonKind,
    size: ButtonSize,
) -> Pressable<'a, Message> {
    let color = match kind {
        ButtonKind::Primary => theme::on_accent(),
        ButtonKind::Light => theme::ground(),
        ButtonKind::DangerOutline | ButtonKind::DangerText => theme::danger(),
        ButtonKind::Quiet => theme::body(),
        _ => theme::text(),
    };
    button_with(
        row![icon(symbol, 16.0, color), label(text, label_style(kind, size))]
            .spacing(8)
            .align_y(Alignment::Center),
        kind,
        size,
    )
}

/// A square button that holds only an icon (window controls, toolbar buttons).
pub fn icon_only<'a, Message: Clone + 'a>(symbol: Icon, side: f32, icon_size: f32) -> Pressable<'a, Message> {
    pressable(icon(symbol, icon_size, theme::body()))
        .width(side)
        .height(side)
        .center()
        .style(|status| {
            let mut appearance = Appearance::clear(radius::SMALL);
            if status.pressed {
                appearance.background = Some(Background::Color(theme::pressed_fill()));
            } else if status.hovered {
                appearance.background = Some(Background::Color(theme::hover_fill()));
            }
            appearance
        })
}

/// A switch, 48 by 28. Attach the toggle with `.on_press(..)`.
pub fn switch<'a, Message: Clone + 'a>(is_on: bool) -> Pressable<'a, Message> {
    let inset = (metric::SWITCH_HEIGHT - metric::SWITCH_KNOB) / 2.0;
    let knob_color = if is_on {
        Color::WHITE
    } else {
        theme::color(crate::tokens::line::SWITCH_OFF_KNOB)
    };
    let knob = container("")
        .width(metric::SWITCH_KNOB)
        .height(metric::SWITCH_KNOB)
        .style(move |_| container::Style {
            background: Some(Background::Color(knob_color)),
            border: border::rounded(metric::SWITCH_KNOB / 2.0),
            ..container::Style::default()
        });
    pressable(knob)
        .width(metric::SWITCH_WIDTH)
        .height(metric::SWITCH_HEIGHT)
        .padding(inset)
        .align_x(if is_on {
            alignment::Horizontal::Right
        } else {
            alignment::Horizontal::Left
        })
        .style(move |status| {
            let track = if is_on {
                theme::accent_color()
            } else {
                theme::color(crate::tokens::line::SWITCH_OFF)
            };
            let track = if status.hovered {
                theme::shade(track, 0.06)
            } else {
                track
            };
            let mut appearance = Appearance::filled(track, metric::SWITCH_HEIGHT / 2.0);
            if status.disabled {
                appearance.opacity = 0.45;
            }
            appearance
        })
}

/// A checkbox, 16 by 16. Attach the toggle with `.on_press(..)`.
pub fn checkbox<'a, Message: Clone + 'a>(is_checked: bool) -> Pressable<'a, Message> {
    let mark: Element<'a, Message> = if is_checked {
        icon(Icon::Check, 12.0, Color::WHITE).into()
    } else {
        iced::widget::space().into()
    };
    pressable(mark)
        .width(metric::CHECKBOX)
        .height(metric::CHECKBOX)
        .center()
        .style(move |status| {
            if is_checked {
                Appearance::filled(theme::accent_color(), radius::CHECKBOX)
            } else {
                let edge = if status.hovered {
                    theme::body()
                } else {
                    theme::muted()
                };
                Appearance::clear(radius::CHECKBOX).border(edge, 1.5)
            }
        })
}

/// A key cap: one key of a shortcut.
pub fn key_cap<'a, Message: 'a>(key: impl Into<String>) -> Container<'a, Message> {
    container(label(key, typography::CAPTION).color(theme::body()))
        .height(metric::KEY_CAP)
        .padding(Padding::from([0.0, 7.75]))
        .align_y(alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::hover_fill())),
            border: Border {
                color: theme::tinted(crate::tokens::text::TEXT, 19),
                width: 1.0,
                radius: radius::KEY.into(),
            },
            ..container::Style::default()
        })
}

/// The key caps of a shortcut, such as `["Super", "Space"]`.
pub fn shortcut<'a, Message: 'a>(keys: &[&str]) -> Element<'a, Message> {
    row(keys.iter().map(|key| key_cap(*key).into())).spacing(4).into()
}

/// A small tag on the accent tint ("Active", "Default").
pub fn tag<'a, Message: 'a>(text: impl Into<String>) -> Container<'a, Message> {
    container(label(text, typography::CAPTION).color(theme::text()))
        .height(18.0)
        .padding(Padding::from([0.0, 6.0]))
        .align_y(alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::selection_strong())),
            border: border::rounded(radius::KEY),
            ..container::Style::default()
        })
}

/// A segmented control: one of `options` is selected.
pub fn segmented<'a, Message: Clone + 'a>(
    options: &[&str],
    selected: usize,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    segmented_of_height(options, selected, 30.0, 12.0, on_select)
}

/// A [`segmented`] control whose segments are `height` high, with `padding` beside their
/// words (26 and 10 px in the Editor's tab row, screenshot 19).
pub fn segmented_of_height<'a, Message: Clone + 'a>(
    options: &[&str],
    selected: usize,
    height: f32,
    padding: f32,
    on_select: impl Fn(usize) -> Message + 'a,
) -> Element<'a, Message> {
    let segments = options.iter().enumerate().map(|(index, option)| {
        let active = index == selected;
        pressable(label(
            *option,
            typography::BUTTON.weight(if active { 500 } else { 400 }),
        ))
        .height(height)
        .padding(Padding::from([0.0, padding]))
        .center()
        .on_press(on_select(index))
        .style(move |status| {
            if active {
                Appearance::filled(theme::selection_strong(), radius::SMALL).text(theme::text())
            } else if status.hovered {
                Appearance::filled(theme::hover_fill(), radius::SMALL).text(theme::text())
            } else {
                Appearance::clear(radius::SMALL).text(theme::body())
            }
        })
        .into()
    });
    container(row(segments))
        .padding(3)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::tinted(crate::tokens::text::TEXT, 6))),
            border: border::rounded(radius::CONTROL),
            ..container::Style::default()
        })
        .into()
}

/// A dot in a state colour (7 px in the taskbar, 9 px in lists).
pub fn dot<'a, Message: 'a>(color: Color, size: f32) -> Container<'a, Message> {
    container("")
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: border::rounded(size / 2.0),
            ..container::Style::default()
        })
}

/// The "working" dot: the state colour with a ring of the same colour at 30 %.
pub fn ringed_dot<'a, Message: 'a>(color: Color, size: f32) -> Container<'a, Message> {
    let ring = 4.0;
    container(dot(color, size))
        .padding(ring)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.3, ..color })),
            border: border::rounded(size / 2.0 + ring),
            ..container::Style::default()
        })
}
