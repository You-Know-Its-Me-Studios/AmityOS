//! The calendar above the clock (design screenshot 25): today, a month, the events of the
//! user's calendars, the clocks of other places and the focus timer.
//!
//! It opens above the clock with a gap of 16, on a surface that covers the screen: a
//! press beside it closes it. The compositor blurs what is behind its panel.

use amity_config::TaskbarPosition;
use amity_ui::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::{label, shifted, tracked},
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{column, container, mouse_area, opaque, row, space, stack, svg, text::Wrapping},
    Alignment, Background, Color, Element, Length, Padding, Size,
};

use crate::{app::Message, calendar::Listed, model::CalendarState};

/// The panel's size and corners, and how far it is from the screen's side and from the
/// taskbar.
pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 430.0;
pub const CORNER: f32 = 22.0;
const SIDE: f32 = 16.0;
const GAP: f32 = 16.0;
/// The panel's own colour and how much of what is behind it that covers: fitted on the
/// empty parts of the reference's panel, over the blurred wallpaper.
const PANEL: Color = Color::from_rgb(13.9 / 255.0, 11.5 / 255.0, 33.8 / 255.0);
const PANEL_OPACITY: f32 = 0.917;
/// The two columns: the month, and what is on.
const MONTH: f32 = 320.0;
const DAY_WIDTH: f32 = (MONTH - 6.0 * DAY_GAP) / 7.0;
const DAY_HEIGHT: f32 = 36.0;
const DAY_GAP: f32 = 4.0;
const DAY_CORNER: f32 = 10.0;
const SIDE_COLUMN: f32 = 338.0;
/// The colours of the calendars, in their order: the bar at the left of an event.
const CALENDAR_COLOURS: [Color; 5] = [
    Color::from_rgb(167.0 / 255.0, 139.0 / 255.0, 250.0 / 255.0),
    Color::from_rgb(96.0 / 255.0, 165.0 / 255.0, 250.0 / 255.0),
    Color::from_rgb(240.0 / 255.0, 171.0 / 255.0, 252.0 / 255.0),
    Color::from_rgb(52.0 / 255.0, 211.0 / 255.0, 153.0 / 255.0),
    Color::from_rgb(251.0 / 255.0, 191.0 / 255.0, 36.0 / 255.0),
];
/// Text on the panel that is a step below the text colour: the days, the arrows.
const SOFT: Color = Color::from_rgb(228.0 / 255.0, 225.0 / 255.0, 247.0 / 255.0);

/// A wash of the text colour at `percent`: the panel's parts are washes over it.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// Where the panel stands on a screen of `screen`: left, top, width and height. Above
/// the clock at the right end of a taskbar at the bottom, below it for one at the top.
pub fn place(screen: Size, taskbar: TaskbarPosition, reserved: f32) -> (f32, f32, f32, f32) {
    let left = (screen.width - SIDE - WIDTH).round().max(0.0);
    let top = match taskbar {
        TaskbarPosition::Bottom => screen.height - reserved - GAP - HEIGHT,
        TaskbarPosition::Top => reserved + GAP,
    };
    (left, top.round().max(0.0), WIDTH, HEIGHT)
}

/// A button that goes to the month before or after.
fn month_button<'a>(symbol: Icon, by: i32) -> Element<'a, Message> {
    pressable(icon(symbol, 14.0, SOFT))
        .width(32)
        .height(32)
        .center()
        .on_press(Message::CalendarMonth(by))
        .style(|status| {
            let wash = if status.hovered || status.pressed { 11 } else { 6 };
            Appearance::filled(over(wash), 8.0)
        })
        .into()
}

/// The line under a day that has an event: the lower edge of the day's box, 2 thick,
/// thinning out along its corners.
fn underline<'a>() -> Element<'a, Message> {
    let (w, h, r, t) = (DAY_WIDTH, DAY_HEIGHT, DAY_CORNER, 2.0);
    let source = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\
         <path fill=\"currentColor\" d=\"M0 {top} A{r} {r} 0 0 0 {r} {h} L{right} {h} A{r} {r} 0 0 0 {w} {top} \
         A{r} {inner} 0 0 1 {right} {edge} L{r} {edge} A{r} {inner} 0 0 1 0 {top} Z\"/></svg>",
        top = h - r,
        right = w - r,
        inner = r - t,
        edge = h - t,
    );
    let colour = theme::accent_mid();
    svg(svg::Handle::from_memory(source.into_bytes()))
        .width(DAY_WIDTH)
        .height(DAY_HEIGHT)
        .style(move |_, _| svg::Style { color: Some(colour) })
        .into()
}

/// A day of the month, or the empty place of one.
fn day<'a>(state: &CalendarState, day: Option<u32>) -> Element<'a, Message> {
    let Some(day) = day else {
        return space().width(DAY_WIDTH).height(DAY_HEIGHT).into();
    };
    let today = state.today == Some(day);
    // Tabular digits: every number stands in its column, and the one has its foot.
    let style = tokens::TypeStyle {
        family: tokens::family::DIGITS,
        ..typography::BODY
            .size(13.0, 18.0)
            .weight(if today { 600 } else { 500 })
    };
    let number = container(
        label(day.to_string(), style)
            .color(if today { Color::WHITE } else { SOFT })
            .wrapping(Wrapping::None),
    )
    .width(DAY_WIDTH)
    .height(DAY_HEIGHT)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| {
        if today {
            container::Style {
                background: Some(Background::Color(theme::accent_color())),
                border: border::rounded(DAY_CORNER),
                ..container::Style::default()
            }
        } else {
            container::Style::default()
        }
    });
    if state.marked.contains(&day) && !today {
        stack![underline(), number].into()
    } else {
        number.into()
    }
}

/// The left column: today, and the month.
fn month<'a>(state: &'a CalendarState) -> Element<'a, Message> {
    let heading = row![
        label(state.month.clone(), typography::LABEL_STRONG.size(14.0, 20.0)).color(theme::text()),
        space().width(Length::Fill),
        month_button(Icon::ChevronLeft, -1),
        space().width(4),
        month_button(Icon::ChevronRight, 1),
    ]
    .align_y(Alignment::Center)
    .height(32);

    let mut week_days = row![].spacing(DAY_GAP);
    for name in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
        week_days = week_days.push(
            container(label(name, typography::SMALL.size(13.0, 18.0)).color(theme::muted()))
                .width(DAY_WIDTH)
                .height(20)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
        );
    }
    let mut weeks = column![].spacing(DAY_GAP);
    for week in &state.weeks {
        let mut days = row![].spacing(DAY_GAP);
        for place in week {
            days = days.push(day(state, *place));
        }
        weeks = weeks.push(days);
    }

    column![
        container(
            label(state.weekday.clone(), typography::SMALL.size(13.0, 16.0))
                .color(theme::accent_soft())
                .nudge(0.75)
        )
        .height(16)
        .align_y(Vertical::Center),
        // The date stands a little below the middle of its room.
        container(shifted(
            tracked(state.date.clone(), typography::PAGE_TITLE.size(26.0, 34.0)).color(theme::text()),
            0.0,
            2.25
        ))
        .height(34)
        .align_y(Vertical::Center),
        space().height(16.5),
        heading,
        space().height(11.75),
        week_days,
        space().height(11.25),
        weeks,
    ]
    .width(MONTH)
    .into()
}

/// A heading of the right column: upper case, spaced, 12 px.
fn heading<'a>(text: &str) -> Element<'a, Message> {
    container(tracked(text, typography::OVERLINE.size(12.0, 16.0)).color(theme::muted()))
        .height(16)
        .align_y(Vertical::Center)
        .into()
}

/// An event: its calendar's colour, its title, and when it is.
fn event<'a>(event: &'a Listed) -> Element<'a, Message> {
    let colour = CALENDAR_COLOURS[event.calendar % CALENDAR_COLOURS.len()];
    let bar = container(space())
        .width(3)
        .height(33)
        .style(move |_| container::Style {
            background: Some(Background::Color(colour)),
            border: border::rounded(1.5),
            ..container::Style::default()
        });
    container(
        row![
            space().width(12),
            bar,
            space().width(12),
            column![
                label(event.title.clone(), typography::LABEL.size(14.0, 20.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None)
                    .nudge(-1.0),
                label(event.when.clone(), typography::SMALL.size(12.0, 16.0))
                    .color(theme::muted())
                    .wrapping(Wrapping::None)
                    .nudge(-1.0),
            ],
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(54)
    .align_y(Vertical::Center)
    .clip(true)
    .style(|_| container::Style {
        background: Some(Background::Color(over(5))),
        border: border::rounded(12.0),
        ..container::Style::default()
    })
    .into()
}

/// Today's events and the next ones, in the room of three.
fn events<'a>(state: &'a CalendarState) -> Element<'a, Message> {
    let mut cards = column![].spacing(8);
    for listed in &state.events {
        cards = cards.push(event(listed));
    }
    let content: Element<'a, Message> = if state.events.is_empty() {
        container(label("Nothing planned", typography::SMALL.size(13.0, 18.0)).color(theme::muted()))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .into()
    } else {
        cards.into()
    };
    container(content).height(3.0 * 54.0 + 2.0 * 8.0).into()
}

/// The clock of another place, in a tile `width` wide.
fn clock<'a>(city: &'a str, time: &'a str, width: f32) -> Element<'a, Message> {
    container(column![
        label(city.to_owned(), typography::SMALL.size(12.0, 16.0))
            .color(theme::muted())
            .wrapping(Wrapping::None)
            .nudge(0.75),
        space().height(2),
        // Tabular digits, as the days have them: the times of the places stand alike.
        // What stands for a time that is not known ("--:--") is not in that face.
        label(
            time.to_owned(),
            tokens::TypeStyle {
                family: if time.chars().all(|c| c.is_ascii_digit() || c == ':') {
                    tokens::family::DIGITS
                } else {
                    typography::LABEL_STRONG.family
                },
                ..typography::LABEL_STRONG.size(16.0, 22.0)
            }
        )
        .color(theme::text())
        .wrapping(Wrapping::None)
        .nudge(-1.0),
    ])
    .width(width)
    .height(57)
    .padding(Padding {
        left: 10.0,
        right: 6.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .clip(true)
    .style(|_| container::Style {
        background: Some(Background::Color(over(5))),
        border: border::rounded(11.0),
        ..container::Style::default()
    })
    .into()
}

/// The clocks of other places: whole pixels each, as the reference has them (107, 108,
/// 107 for three).
fn clocks<'a>(state: &'a CalendarState) -> Element<'a, Message> {
    let count = state.clocks.len().max(1);
    let room = SIDE_COLUMN - 8.0 * (count as f32 - 1.0);
    let base = (room / count as f32).floor();
    let extra = (room - base * count as f32).round() as usize;
    let mut tiles = row![].spacing(8);
    for (index, (city, time)) in state.clocks.iter().enumerate() {
        // What is left over goes to the tiles in the middle.
        let wider = extra > 0 && index >= (count - extra) / 2 && index < (count - extra) / 2 + extra;
        tiles = tiles.push(clock(city, time, base + if wider { 1.0 } else { 0.0 }));
    }
    container(tiles).height(57).into()
}

/// The focus timer: what it does, what is left of it, and its button.
fn focus<'a>(state: &'a CalendarState) -> Element<'a, Message> {
    let fill = Color {
        a: 0.12,
        ..theme::accent_color()
    };
    let edge = Color {
        a: 0.34,
        ..theme::accent_mid()
    };
    let line = |text: &'static str| {
        label(text, typography::SMALL.size(12.0, 15.0))
            .color(theme::body())
            .wrapping(Wrapping::None)
    };
    let button = pressable(
        label(
            if state.focusing { "Stop" } else { "Start" },
            typography::LABEL_STRONG.size(13.0, 18.0),
        )
        .color(Color::WHITE)
        .wrapping(Wrapping::None),
    )
    .width(59)
    .height(34)
    .center()
    .on_press(Message::FocusToggle)
    .style(|status| {
        let fill = if status.pressed {
            theme::shade(theme::accent_color(), -0.06)
        } else if status.hovered {
            theme::shade(theme::accent_color(), 0.06)
        } else {
            theme::accent_color()
        };
        Appearance::filled(fill, 9.0)
    });
    // Half a pixel below the middle of the card, where the reference has it.
    let button = container(button).padding(Padding {
        top: 1.0,
        ..Padding::ZERO
    });
    container(
        row![
            space().width(14),
            icon(Icon::FocusTimer, 22.0, theme::accent_soft()),
            space().width(14),
            column![
                label("Focus timer", typography::LABEL_STRONG.size(14.0, 18.0))
                    .color(theme::text())
                    .nudge(-1.25),
                line("Silences notifications."),
                line("Amity keeps working."),
            ],
            space().width(Length::Fill),
            label(
                state.focus.clone(),
                typography::POPUP_TITLE.weight(500).size(20.0, 26.0)
            )
            .color(theme::text())
            .wrapping(Wrapping::None),
            space().width(13.25),
            button,
            space().width(14),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(75)
    .padding(1)
    .align_y(Vertical::Center)
    .style(move |_| panel(fill, edge, 14.0))
    .into()
}

/// The calendar on a surface of `screen`, by a taskbar that takes `reserved` of the
/// screen's edge.
pub fn view<'a>(
    state: &'a CalendarState,
    screen: Size,
    taskbar: TaskbarPosition,
    reserved: f32,
) -> Element<'a, Message> {
    let side = column![
        heading("Today"),
        space().height(7.5),
        events(state),
        space().height(15.75),
        heading("World clocks"),
        space().height(7.25),
        clocks(state),
        space().height(16),
        focus(state),
    ]
    .width(SIDE_COLUMN);

    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let content = row![month(state), space().width(20), side];
    let panel = container(content)
        .width(WIDTH)
        .height(HEIGHT)
        .padding(Padding {
            top: 20.5,
            right: 21.0,
            bottom: 0.0,
            left: 21.0,
        })
        .style(move |_| panel(fill, over(12), CORNER));
    let panel = cast(panel, tokens::shadow::POPUP, CORNER);

    let (left, top, _, _) = place(screen, taskbar, reserved);
    // A press beside the calendar closes it; one on it does not reach what is behind.
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseCalendar);
    // The shadow falls on what is behind the calendar, not on the taskbar it stands
    // above: the panel is drawn in the room the taskbar leaves, cut at the taskbar's edge.
    let taskbar_above = match taskbar {
        TaskbarPosition::Top => reserved,
        TaskbarPosition::Bottom => 0.0,
    };
    let room = container(opaque(panel))
        .padding(Padding {
            top: (top - taskbar_above).max(0.0),
            left,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height((screen.height - reserved).max(0.0))
        .clip(true);
    stack![beside, column![space().height(taskbar_above), room]].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_stands_above_the_clock() {
        // Screenshot 25: the panel is at 704, 378 on a screen of 1440 by 900, 16 above a
        // taskbar that takes 76 of the screen's lower edge.
        let screen = Size::new(1440.0, 900.0);
        assert_eq!(
            place(screen, TaskbarPosition::Bottom, 76.0),
            (704.0, 378.0, 720.0, 430.0)
        );
        // Below a taskbar at the top.
        assert_eq!(place(screen, TaskbarPosition::Top, 76.0).1, 92.0);
        // On a screen too small for it, it starts at the screen's edge.
        let small = place(Size::new(600.0, 400.0), TaskbarPosition::Bottom, 76.0);
        assert_eq!((small.0, small.1), (0.0, 0.0));
    }

    #[test]
    fn the_days_fill_the_months_column() {
        assert!((7.0 * DAY_WIDTH + 6.0 * DAY_GAP - MONTH).abs() < 0.001);
        // Six weeks and what is above them fit the panel.
        let above = 20.5 + 16.0 + 34.0 + 16.5 + 32.0 + 11.75 + 20.0 + 11.25;
        assert!(above + 6.0 * DAY_HEIGHT + 5.0 * DAY_GAP <= HEIGHT - 21.0);
        // The right column ends 21 above the panel's lower edge.
        let side = 20.5 + 16.0 + 7.5 + (3.0 * 54.0 + 16.0) + 15.75 + 16.0 + 7.25 + 57.0 + 16.0 + 75.0;
        assert_eq!(side, HEIGHT - 21.0);
    }
}
