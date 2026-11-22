//! The frame of an Amity application window (design system 8.5).
//!
//! Amity applications draw their own frame: a rounded border, a title bar or their own
//! top row, and the window controls. The compositor adds the shadow. An application
//! puts [`WindowAction`] in its message type and passes the actions it receives to
//! [`perform`].

use iced::{
    alignment::Vertical,
    border::Radius,
    mouse,
    widget::{container, mouse_area, row, space, stack, Container, Row},
    window::{self, Direction},
    Alignment, Background, Border, Element, Length, Padding, Task,
};

use crate::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    surfaces::separator,
    text::label,
    theme,
    tokens::{metric, radius, typography},
};

/// What the user asked of the window.
#[derive(Clone, Copy, Debug)]
pub enum WindowAction {
    /// Start moving the window (a press on the title bar).
    Move,
    ToggleMaximize,
    Minimize,
    Close,
    /// Start resizing from an edge or corner.
    Resize(Direction),
}

/// Carries out a window action on the application's window.
pub fn perform<Message: Send + 'static>(action: WindowAction) -> Task<Message> {
    window::latest().and_then(move |id| match action {
        WindowAction::Move => window::drag(id),
        WindowAction::ToggleMaximize => window::toggle_maximize(id),
        WindowAction::Minimize => window::minimize(id, true),
        WindowAction::Close => window::close(id),
        WindowAction::Resize(direction) => window::drag_resize(id, direction),
    })
}

/// The window settings every Amity application starts from: no system frame, and a
/// transparent surface for the rounded corners.
pub fn settings(width: f32, height: f32) -> window::Settings {
    window::Settings {
        size: iced::Size::new(width, height),
        min_size: Some(iced::Size::new(480.0, 320.0)),
        decorations: false,
        transparent: true,
        ..window::Settings::default()
    }
}

/// The application style that goes with [`settings`]: nothing behind the frame.
pub fn style() -> iced::theme::Style {
    iced::theme::Style {
        background_color: iced::Color::TRANSPARENT,
        text_color: theme::body(),
    }
}

/// Which window controls a top row shows. The actions of the others stay available
/// from the keyboard and the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controls {
    pub minimize: bool,
    pub maximize: bool,
    pub close: bool,
}

impl Controls {
    pub const ALL: Controls = Controls {
        minimize: true,
        maximize: true,
        close: true,
    };
    pub const CLOSE: Controls = Controls {
        minimize: false,
        maximize: false,
        close: true,
    };
}

/// One window control: a 42 by 28 hit area around its glyph.
fn control<'a, Message: Clone + 'a>(
    symbol: Icon,
    size: f32,
    action: Message,
    danger: bool,
) -> Element<'a, Message> {
    pressable(icon(symbol, size, theme::body()))
        .width(42)
        .height(28)
        .center()
        .on_press(action)
        .style(move |status| {
            let mut appearance = Appearance::clear(radius::SMALL);
            if status.pressed || status.hovered {
                let wash = if danger {
                    iced::Color {
                        a: if status.pressed { 0.32 } else { 0.22 },
                        ..theme::danger()
                    }
                } else if status.pressed {
                    theme::pressed_fill()
                } else {
                    theme::hover_fill()
                };
                appearance.background = Some(Background::Color(wash));
            }
            appearance
        })
        .into()
}

/// The window controls, right to left: close, maximize, minimize. Glyph sizes as
/// measured on screenshot 07 (a 9 px line, a 10 px square, an 8 px cross).
pub fn controls<'a, Message: Clone + 'a>(
    shown: Controls,
    on_action: impl Fn(WindowAction) -> Message,
) -> Row<'a, Message> {
    let mut buttons = row![].align_y(Alignment::Center);
    if shown.minimize {
        buttons = buttons.push(control(
            Icon::Minus,
            14.0,
            on_action(WindowAction::Minimize),
            false,
        ));
    }
    if shown.maximize {
        buttons = buttons.push(control(
            Icon::Square,
            13.0,
            on_action(WindowAction::ToggleMaximize),
            false,
        ));
    }
    if shown.close {
        buttons = buttons.push(control(Icon::X, 15.0, on_action(WindowAction::Close), true));
    }
    buttons
}

/// A title bar: icon, title, optional extra content, and the controls. Pressing it
/// moves the window; a double click maximizes or restores it.
pub fn title_bar<'a, Message: Clone + 'a>(
    icon: Option<Element<'a, Message>>,
    title: &str,
    extra: Option<Element<'a, Message>>,
    shown: Controls,
    on_action: impl Fn(WindowAction) -> Message + Copy,
) -> Element<'a, Message> {
    title_bar_of_height(
        icon,
        title,
        extra,
        shown,
        on_action,
        metric::TITLE_BAR_HEIGHT,
        18.0,
    )
}

/// A [`title_bar`] of another height, its icon `inset` from the window's edge (the
/// Editor's is 42 px high with its icon at 13, screenshot 19).
pub fn title_bar_of_height<'a, Message: Clone + 'a>(
    icon: Option<Element<'a, Message>>,
    title: &str,
    extra: Option<Element<'a, Message>>,
    shown: Controls,
    on_action: impl Fn(WindowAction) -> Message + Copy,
    height: f32,
    inset: f32,
) -> Element<'a, Message> {
    let mut left = row![].align_y(Alignment::Center).spacing(11.5);
    if let Some(icon) = icon {
        left = left.push(icon);
    }
    left = left.push(label(title, typography::WINDOW_TITLE).color(theme::text()));
    if let Some(extra) = extra {
        left = left.push(extra);
    }
    let bar = container(
        row![left, space().width(Length::Fill), controls(shown, on_action)]
            .align_y(Alignment::Center)
            .padding(Padding {
                left: inset,
                right: 3.0,
                ..Padding::ZERO
            }),
    )
    .width(Length::Fill)
    .height(height)
    .align_y(Vertical::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(theme::raised())),
        border: Border {
            radius: top_radius(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    iced::widget::column![
        mouse_area(bar)
            .on_press(on_action(WindowAction::Move))
            .on_double_click(on_action(WindowAction::ToggleMaximize)),
        separator(),
    ]
    .into()
}

/// Radius of the inner corners of the frame: the window radius less the border.
const INNER: f32 = radius::WINDOW - 1.0;

/// Corner radii for the part of a window that touches its top corners.
pub fn top_radius() -> Radius {
    Radius {
        top_left: INNER,
        top_right: INNER,
        bottom_right: 0.0,
        bottom_left: 0.0,
    }
}

/// Corner radii for a part that touches the bottom-left corner (a sidebar).
pub fn bottom_left_radius() -> Radius {
    Radius {
        top_left: 0.0,
        top_right: 0.0,
        bottom_right: 0.0,
        bottom_left: INNER,
    }
}

/// Corner radii for a part that touches the frame's corners named: `radius` (the frame's,
/// less its border) at those, square elsewhere.
pub fn corners_of(
    radius: f32,
    top_left: bool,
    top_right: bool,
    bottom_right: bool,
    bottom_left: bool,
) -> Radius {
    let at = |touches: bool| if touches { radius } else { 0.0 };
    Radius {
        top_left: at(top_left),
        top_right: at(top_right),
        bottom_right: at(bottom_right),
        bottom_left: at(bottom_left),
    }
}

/// [`corners_of`] for the frame of [`frame`].
pub fn corners(top_left: bool, top_right: bool, bottom_right: bool, bottom_left: bool) -> Radius {
    corners_of(INNER, top_left, top_right, bottom_right, bottom_left)
}

/// Corner radii for a part that touches both bottom corners (a status bar).
pub fn bottom_radius() -> Radius {
    Radius {
        top_left: 0.0,
        top_right: 0.0,
        bottom_right: INNER,
        bottom_left: INNER,
    }
}

/// The frame around a window's content: rounded, with a hairline border, and edges
/// that resize the window. The content's parts round their own outer corners
/// ([`top_radius`] and the others), because the renderer cannot clip to a curve.
pub fn frame<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    on_action: impl Fn(WindowAction) -> Message,
) -> Element<'a, Message> {
    rounded_frame(content, on_action, radius::WINDOW)
}

/// [`frame`] with corners of `radius` (a dialog-like window: the first-run setup); its
/// parts round theirs with [`corners_of`] and `radius - 1`.
pub fn rounded_frame<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    on_action: impl Fn(WindowAction) -> Message,
    radius: f32,
) -> Element<'a, Message> {
    let body: Container<'a, Message> = container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::surface())),
            text_color: Some(theme::body()),
            border: Border {
                color: theme::over(theme::tinted(crate::tokens::text::TEXT, 9), theme::surface()),
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        });

    // Invisible strips along the edges and squares in the corners start a resize.
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 14.0;
    let strip = |width: Length, height: Length, direction: Direction, pointer: mouse::Interaction| {
        mouse_area(space().width(width).height(height))
            .interaction(pointer)
            .on_press(on_action(WindowAction::Resize(direction)))
    };
    let horizontal = mouse::Interaction::ResizingHorizontally;
    let vertical = mouse::Interaction::ResizingVertically;
    let falling = mouse::Interaction::ResizingDiagonallyDown;
    let rising = mouse::Interaction::ResizingDiagonallyUp;
    let fixed = Length::Fixed;
    let top = row![
        strip(fixed(CORNER), fixed(EDGE), Direction::NorthWest, falling),
        strip(Length::Fill, fixed(EDGE), Direction::North, vertical),
        strip(fixed(CORNER), fixed(EDGE), Direction::NorthEast, rising),
    ];
    let bottom = row![
        strip(fixed(CORNER), fixed(EDGE), Direction::SouthWest, rising),
        strip(Length::Fill, fixed(EDGE), Direction::South, vertical),
        strip(fixed(CORNER), fixed(EDGE), Direction::SouthEast, falling),
    ];
    let sides = row![
        strip(fixed(EDGE), Length::Fill, Direction::West, horizontal),
        space().width(Length::Fill),
        strip(fixed(EDGE), Length::Fill, Direction::East, horizontal),
    ]
    .height(Length::Fill);
    stack![body, iced::widget::column![top, sides, bottom]].into()
}
