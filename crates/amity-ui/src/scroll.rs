//! Scroll bars.
//!
//! No design screenshot shows one (docs/design/gaps.md 3.9): where a reference's content
//! is longer than its window (33), nothing is drawn at the window's edge. They are
//! modelled on the slider's track: a thumb 6 wide and round, without a rail, over what
//! scrolls. The thumb is shown while the pointer is over what scrolls, and is lighter
//! while the pointer is on the bar or drags it.

use iced::{
    border,
    widget::{
        container,
        scrollable::{self, Direction, Rail, Scrollable, Scrollbar, Scroller, Status},
    },
    Background, Border, Color, Element, Theme,
};

use crate::{theme, tokens::text::TEXT};

/// The width of the thumb, and its distance from the edge.
pub const WIDTH: f32 = 6.0;
pub const MARGIN: f32 = 3.0;

/// What scrolls up and down, with the design's scroll bar.
pub fn scroll<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Scrollable<'a, Message> {
    iced::widget::scrollable(content)
        .direction(Direction::Vertical(
            Scrollbar::new().width(WIDTH).scroller_width(WIDTH).margin(MARGIN),
        ))
        .style(style)
}

/// How strongly the thumb is drawn: not at all, as it is while the pointer is over what
/// scrolls, or as it is while the pointer is on the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thumb {
    Hidden,
    Shown,
    Held,
}

/// The thumb for a state of what scrolls.
pub fn thumb(status: Status) -> Thumb {
    match status {
        Status::Active { .. } => Thumb::Hidden,
        Status::Hovered {
            is_horizontal_scrollbar_hovered,
            is_vertical_scrollbar_hovered,
            ..
        } => {
            if is_horizontal_scrollbar_hovered || is_vertical_scrollbar_hovered {
                Thumb::Held
            } else {
                Thumb::Shown
            }
        }
        Status::Dragged { .. } => Thumb::Held,
    }
}

/// The style of a scrollable with the design's scroll bar.
pub fn style(theme: &Theme, status: Status) -> scrollable::Style {
    let color = match thumb(status) {
        Thumb::Hidden => Color::TRANSPARENT,
        Thumb::Shown => theme::tinted(TEXT, 18),
        Thumb::Held => theme::tinted(TEXT, 36),
    };
    let rail = Rail {
        background: None,
        border: Border::default(),
        scroller: Scroller {
            background: Background::Color(color),
            border: border::rounded(WIDTH / 2.0),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::default(theme, status).auto_scroll,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_with_the_pointer_and_is_held_on_the_bar() {
        let resting = Status::Active {
            is_horizontal_scrollbar_disabled: true,
            is_vertical_scrollbar_disabled: false,
        };
        let over = |on_bar: bool| Status::Hovered {
            is_horizontal_scrollbar_hovered: false,
            is_vertical_scrollbar_hovered: on_bar,
            is_horizontal_scrollbar_disabled: true,
            is_vertical_scrollbar_disabled: false,
        };
        let dragged = Status::Dragged {
            is_horizontal_scrollbar_dragged: false,
            is_vertical_scrollbar_dragged: true,
            is_horizontal_scrollbar_disabled: true,
            is_vertical_scrollbar_disabled: false,
        };
        assert_eq!(thumb(resting), Thumb::Hidden);
        assert_eq!(thumb(over(false)), Thumb::Shown);
        assert_eq!(thumb(over(true)), Thumb::Held);
        assert_eq!(thumb(dragged), Thumb::Held);
        // Nothing is drawn at the window's edge while the pointer is elsewhere, and no
        // rail at any time.
        let theme = Theme::Dark;
        let drawn = style(&theme, resting);
        assert_eq!(
            drawn.vertical_rail.scroller.background,
            Background::Color(Color::TRANSPARENT)
        );
        assert!(style(&theme, dragged).vertical_rail.background.is_none());
    }
}
