//! Rows and lists: setting rows, sidebar rows, section labels, search fields, dropdowns.
//!
//! Measurements are in `docs/design/system.md` section 8 (screenshots 07 and 28).

use iced::{
    alignment::Vertical,
    border,
    widget::{
        column, container, row, space, stack, text::LineHeight, text_input, Column, Container, TextInput,
    },
    Alignment, Background, Border, Element, Length, Padding, Pixels,
};

use crate::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance, Pressable},
    text::{font, label, tracked},
    theme,
    tokens::{metric, radius, typography},
};

/// A section label above a card: upper case, spaced, muted (13 px).
pub fn section<'a, Message: 'a>(title: &str) -> Element<'a, Message> {
    tracked(title, typography::OVERLINE).color(theme::muted()).into()
}

/// The text of a setting row: a title and, below it, a muted description.
pub fn row_text<'a, Message: 'a>(title: &str, description: Option<&str>) -> Column<'a, Message> {
    let mut text = column![label(title, typography::LABEL.size(14.0, 19.6)).color(theme::text())];
    if let Some(description) = description {
        text = text.push(label(description, typography::SMALL.size(13.0, 18.2)).color(theme::muted()));
    }
    text
}

/// A setting row of a card: text at the left, a control at the right, 63 high.
pub fn setting<'a, Message: 'a>(
    title: &str,
    description: Option<&str>,
    control: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    setting_sized(title, description, control, metric::CARD_ROW)
}

/// A setting row of a given height: the references do not use one height throughout.
pub fn setting_sized<'a, Message: 'a>(
    title: &str,
    description: Option<&str>,
    control: impl Into<Element<'a, Message>>,
    height: f32,
) -> Container<'a, Message> {
    container(
        row![
            row_text(title, description),
            space().width(Length::Fill),
            control.into()
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding {
        left: 18.0,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
}

/// A row of a sidebar: an icon and a label; the selected row is tinted.
pub fn sidebar_row<'a, Message: Clone + 'a>(
    symbol: Element<'a, Message>,
    text: &str,
    selected: bool,
) -> Pressable<'a, Message> {
    let color = if selected { theme::text() } else { theme::body() };
    // The selected row's label is a weight heavier.
    let style = if selected {
        typography::LABEL
    } else {
        typography::LABEL.weight(400)
    };
    pressable(
        row![
            container(symbol)
                .width(18)
                .height(18)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(Vertical::Center),
            label(text, style).color(color),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(metric::SIDEBAR_ROW)
    .padding(Padding {
        left: 12.0,
        right: 12.0,
        ..Padding::ZERO
    })
    .style(move |status| {
        if selected {
            Appearance::filled(theme::selection(), radius::CONTROL)
        } else if status.pressed {
            Appearance::filled(theme::pressed_fill(), radius::CONTROL)
        } else if status.hovered {
            Appearance::filled(theme::hover_fill(), radius::CONTROL)
        } else {
            Appearance::clear(radius::CONTROL)
        }
    })
}

/// The style of a text field: field fill, hairline border, soft accent when focused.
pub fn field_style(status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    let fill = theme::field_fill();
    text_input::Style {
        background: Background::Color(fill),
        border: Border {
            color: if focused {
                theme::accent_soft()
            } else {
                theme::tinted(crate::tokens::text::TEXT, 11)
            },
            width: 1.0,
            radius: radius::FIELD.into(),
        },
        icon: theme::muted(),
        placeholder: theme::muted(),
        value: theme::text(),
        selection: theme::selection_strong(),
    }
}

/// A search field with a magnifier at the left, 40 high.
pub fn search_field<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let input: TextInput<'a, Message> = text_input(placeholder, value)
        .on_input(on_input)
        .size(13)
        .line_height(LineHeight::Absolute(Pixels(20.0)))
        .font(font(typography::BODY))
        .padding(Padding {
            top: 10.0,
            right: 12.0,
            bottom: 10.0,
            left: 39.0,
        })
        .style(|_, status| field_style(status));
    stack![
        input,
        container(icon(Icon::Search, 16.0, theme::muted()))
            .height(metric::FIELD)
            .padding(Padding {
                left: 13.0,
                ..Padding::ZERO
            })
            .align_y(Vertical::Center),
    ]
    .into()
}

/// How the closed box of a dropdown looks.
#[derive(Clone, Copy, Debug)]
pub struct DropdownLook {
    /// The type style of the chosen option.
    pub text: crate::tokens::TypeStyle,
    pub height: f32,
    /// The size of the chevron.
    pub chevron: f32,
    pub corner: f32,
    /// Between the option and the chevron.
    pub spacing: f32,
    /// The insets at the left and at the right, with the border.
    pub left: f32,
    pub right: f32,
}

impl Default for DropdownLook {
    fn default() -> Self {
        DropdownLook {
            text: typography::BUTTON.weight(400),
            height: metric::DROPDOWN,
            chevron: 16.0,
            corner: radius::SMALL,
            spacing: 6.0,
            left: 13.0,
            right: 12.0,
        }
    }
}

/// A dropdown, 34 high and as wide as its chosen option: the option and a chevron.
/// Pressing it opens the list of `options` below it.
pub fn dropdown<'a, T, Message>(
    options: &[T],
    selected: Option<T>,
    on_select: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    Message: Clone + 'a,
{
    dropdown_with(DropdownLook::default(), options, selected, on_select)
}

/// A [`dropdown`] whose closed box has a look of its own.
pub fn dropdown_with<'a, T, Message>(
    look: DropdownLook,
    options: &[T],
    selected: Option<T>,
    on_select: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    Message: Clone + 'a,
{
    let current = selected.as_ref().map(ToString::to_string).unwrap_or_default();
    let anchor = container(
        row![
            label(current, look.text).color(theme::text()),
            icon(Icon::ChevronDown, look.chevron, theme::body()),
        ]
        .spacing(look.spacing)
        .align_y(Alignment::Center),
    )
    .height(look.height)
    .padding(Padding {
        left: look.left,
        right: look.right,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .style(move |_| crate::surfaces::panel(theme::surface(), theme::control_border(), look.corner));

    let mut list = column![].spacing(1);
    for option in options {
        let chosen = selected.as_ref() == Some(option);
        list = list.push(
            pressable(
                row![
                    label(option.to_string(), typography::BODY.size(14.0, 20.0)),
                    space().width(Length::Fill),
                    if chosen {
                        Element::from(icon(Icon::Check, 14.0, theme::accent_soft()))
                    } else {
                        Element::from(space().width(14))
                    },
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(metric::MENU_ROW)
            .padding(Padding {
                left: 10.0,
                right: 10.0,
                ..Padding::ZERO
            })
            .on_press(on_select(option.clone()))
            .style(move |status| {
                if status.pressed || status.hovered || status.focused {
                    Appearance::filled(theme::selection_strong(), radius::KEY).text(theme::text())
                } else {
                    Appearance::clear(radius::KEY).text(if chosen { theme::text() } else { theme::body() })
                }
            }),
        );
    }
    // A long list (the keyboard layouts) shows ten of its rows at a time.
    let list: Element<'a, Message> = if options.len() > LONG_MENU {
        crate::scroll::scroll(list)
            .height(LONG_MENU as f32 * (metric::MENU_ROW + 1.0))
            .into()
    } else {
        // Rows that fill a column that shrinks to what is in it get no width of their
        // own: the menu was a sliver. Under the rows lies the same list with their words
        // not drawn, as wide as its widest option: it gives the menu its size, and the
        // rows fill that.
        let mut sizer = column![].spacing(1);
        for option in options {
            sizer = sizer.push(
                container(
                    row![
                        label(option.to_string(), typography::BODY.size(14.0, 20.0))
                            .color(iced::Color::TRANSPARENT),
                        // The rows' two gaps (before and after their filling space) and
                        // the check mark's room.
                        space().width(16.0 + 16.0 + 14.0),
                    ]
                    .align_y(Alignment::Center),
                )
                .height(metric::MENU_ROW)
                .padding(Padding {
                    left: 10.0,
                    right: 10.0,
                    ..Padding::ZERO
                }),
            );
        }
        stack![sizer, list.width(Length::Fill)].into()
    };
    crate::popover::popover(anchor, menu_panel(list)).into()
}

/// How many rows a menu shows before it scrolls.
const LONG_MENU: usize = 10;

/// The panel of a menu inside a window: 6 px padding around its rows, radius 10.
/// Inside a window nothing can be blurred behind it, so its fill is opaque.
pub fn menu_panel<'a, Message: 'a>(rows: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    let fill = theme::over(theme::tinted(crate::tokens::text::TEXT, 4), theme::surface());
    container(rows)
        .width(Length::Shrink)
        .max_width(320)
        .padding(6)
        .style(move |_| container::Style {
            text_color: Some(theme::body()),
            shadow: crate::surfaces::shadow(crate::tokens::shadow::OVERLAY),
            ..crate::surfaces::panel(fill, theme::control_border(), radius::MENU)
        })
}

/// A round swatch of a colour choice; the selected one has a light ring.
pub fn swatch<'a, Message: Clone + 'a>(
    color: iced::Color,
    selected: bool,
    side: f32,
) -> Pressable<'a, Message> {
    // The ring of the selected swatch is inside its circle; without a ring the circle
    // is filled to its edge.
    pressable(space()).width(side).height(side).style(move |status| {
        let (ring, width) = if selected {
            (theme::text(), 2.5)
        } else if status.hovered {
            (
                theme::over(theme::tinted(crate::tokens::text::TEXT, 40), color),
                1.5,
            )
        } else {
            (color, 0.0)
        };
        Appearance {
            background: Some(Background::Color(color)),
            border: Border {
                color: ring,
                width,
                radius: border::Radius::from(side / 2.0),
            },
            opacity: 1.0,
            ..Appearance::default()
        }
    })
}
