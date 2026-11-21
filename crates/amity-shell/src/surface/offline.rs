//! The dialog that says Amity cannot be reached (design screenshot 15): why, what goes
//! on working, and which requests wait for Amity to be back.
//!
//! The dialog stands on the desktop, which the background veils while it is open; the
//! compositor blurs what is behind the dialog's panel.

use amity_ui::{
    controls::{button_appearance, button_with, ButtonKind, ButtonSize},
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::{label, shifted},
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::Vertical,
    border,
    widget::{column, container, mouse_area, opaque, row, space, stack, text::Wrapping},
    Alignment, Background, Color, Element, Length, Padding, Size,
};

use crate::{app::Message, logic::ellipsize, model::OfflineDialog};

pub const WIDTH: f32 = 560.0;
/// The panel's corners.
pub const CORNER: f32 = 22.0;
/// The panel's own colour and how much of what is behind it that covers. Fitted on the
/// reference's panel, where the wallpaper's ribbon is behind it: 5.4 % of the blurred
/// wallpaper shows, which is 8.3 % of the veiled desktop that is behind the panel here.
const PANEL: Color = Color::from_rgb(16.0 / 255.0, 13.8 / 255.0, 37.8 / 255.0);
const PANEL_OPACITY: f32 = 0.917;

/// The heights of the dialog's parts. Its height follows from them, and from that its
/// place on the screen and the rectangle the compositor blurs.
const PADDING: f32 = 29.0;
const HEADER: f32 = 56.0;
const GAP: f32 = 20.0;
/// Two lines of 23.25, and half a pixel more to the next part: everything below stands
/// on whole pixels, as in the reference.
const BODY: f32 = 46.5;
const AFTER_BODY: f32 = 20.5;
const TILES: f32 = 75.0;
const WAITING: f32 = 56.0;
const LIST_ROW: f32 = 26.0;
const LIST_TOP: f32 = 10.0;
const BUTTONS: f32 = 44.0;

/// A wash of the text colour at `percent`: the panel's parts are washes over it.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// The rows of the list of waiting requests: the requests shown, one more row when
/// there are more than that, and the row that offers to forget them.
fn list_rows(dialog: &OfflineDialog) -> usize {
    if !dialog.listed || dialog.waiting.is_empty() {
        return 0;
    }
    let shown = dialog.waiting.len().min(OfflineDialog::LISTED);
    shown + usize::from(dialog.waiting.len() > shown) + 1
}

/// The height of the dialog's panel: a whole number of pixels.
pub fn height(dialog: &OfflineDialog) -> f32 {
    let mut height = 2.0 * PADDING + HEADER + GAP + BODY + AFTER_BODY + TILES + GAP + BUTTONS;
    if !dialog.waiting.is_empty() {
        height += WAITING + GAP;
        let rows = list_rows(dialog);
        if rows > 0 {
            height += LIST_TOP + rows as f32 * LIST_ROW;
        }
    }
    height
}

/// Where the panel stands on a screen of `screen`: left, top, width and height in whole
/// pixels. In the middle, and above the middle as in the reference (170 above it and
/// 314 below on a screen 900 high).
pub fn place(dialog: &OfflineDialog, screen: Size) -> (f32, f32, f32, f32) {
    let height = height(dialog);
    let left = ((screen.width - WIDTH) / 2.0).round().max(0.0);
    let top = ((screen.height - height) * 170.0 / 484.0).round().max(0.0);
    (left, top, WIDTH, height)
}

/// One of the things that go on working without Amity, in a tile `width` wide.
fn works<'a>(name: &'static str, width: f32) -> Element<'a, Message> {
    // The check mark is 21 px and stands half a pixel up and left of the tile's padding,
    // as measured on the reference.
    let check = container(icon(Icon::Check, 21.0, theme::success()))
        .width(22)
        .height(22);
    container(column![
        shifted(check, -0.5, -0.5),
        space().height(5),
        label(name, typography::LABEL.size(14.0, 20.0))
            .color(theme::text())
            .nudge(-1.0),
    ])
    .width(width)
    .height(TILES)
    .padding(Padding {
        top: 15.0,
        left: 15.0,
        ..Padding::ZERO
    })
    .style(|_| panel(over(4), over(8), 12.0))
    .into()
}

/// "2 requests will send when you're back online", and the link that lists them.
fn waiting<'a>(dialog: &'a OfflineDialog) -> Element<'a, Message> {
    let count = dialog.waiting.len();
    let text = if count == 1 {
        "1 request will send when you're back online".to_owned()
    } else {
        format!("{count} requests will send when you're back online")
    };
    let view = pressable(
        label(
            if dialog.listed { "Hide" } else { "View" },
            typography::LABEL.size(13.0, 18.0),
        )
        .color(theme::accent_soft()),
    )
    .padding(Padding::from([6.0, 8.0]))
    .on_press(Message::OfflineView)
    .style(|status| {
        if status.hovered || status.pressed {
            Appearance::filled(over(6), 7.0)
        } else {
            Appearance::clear(7.0)
        }
    });
    let fill = Color {
        a: 0.10,
        ..theme::accent_color()
    };
    let edge = Color {
        a: 0.30,
        ..theme::accent_mid()
    };
    container(
        row![
            space().width(15),
            icon(Icon::Clock, 16.0, theme::accent_soft()),
            space().width(11),
            label(text, typography::BODY.size(14.0, 20.0))
                .color(Color::from_rgb8(0xE4, 0xE1, 0xF7))
                .nudge(-0.5),
            space().width(Length::Fill),
            view,
            space().width(16),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(WAITING)
    .padding(1)
    .align_y(Vertical::Center)
    .style(move |_| panel(fill, edge, 12.0))
    .into()
}

/// The waiting requests, the oldest first.
fn list<'a>(dialog: &'a OfflineDialog) -> Element<'a, Message> {
    let line = |text: String| {
        container(
            label(text, typography::SMALL.size(13.0, 18.0))
                .color(theme::body())
                .wrapping(Wrapping::None),
        )
        .height(LIST_ROW)
        .padding(Padding::from([0.0, 16.0]))
        .align_y(Vertical::Center)
    };
    let shown = dialog.waiting.len().min(OfflineDialog::LISTED);
    let mut rows = column![space().height(LIST_TOP)];
    for request in dialog.waiting.iter().take(shown) {
        rows = rows.push(line(format!("“{}”", ellipsize(request, 64))));
    }
    if dialog.waiting.len() > shown {
        rows = rows.push(line(format!("and {} more", dialog.waiting.len() - shown)));
    }
    // A request made by mistake does not have to be sent.
    let forget = pressable(
        label(
            if dialog.waiting.len() == 1 {
                "Forget this request"
            } else {
                "Forget these requests"
            },
            typography::LABEL.size(13.0, 18.0),
        )
        .color(theme::accent_soft()),
    )
    .padding(Padding::from([3.0, 8.0]))
    .on_press(Message::OfflineForget)
    .style(|status| {
        if status.hovered || status.pressed {
            Appearance::filled(over(6), 7.0)
        } else {
            Appearance::clear(7.0)
        }
    });
    rows = rows.push(
        container(forget)
            .height(LIST_ROW)
            .padding(Padding::from([0.0, 8.0]))
            .align_y(Vertical::Center),
    );
    rows.into()
}

/// The dialog on a surface of `screen`.
pub fn view(dialog: &OfflineDialog, screen: Size) -> Element<'_, Message> {
    let danger = theme::danger();
    let tile = container(icon(Icon::CloudSlash, 28.0, Color::from_rgb8(0xFC, 0xA5, 0xA5)))
        .width(HEADER)
        .height(HEADER)
        .align_x(Alignment::Center)
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..danger })),
            border: border::rounded(16.0),
            ..container::Style::default()
        });
    let header = row![
        tile,
        space().width(16),
        column![
            label(
                "Amity can’t reach Amity Cloud",
                typography::DIALOG_TITLE.size(24.0, 30.0)
            )
            .color(theme::text())
            .nudge(1.0),
            space().height(4),
            label(dialog.detail.clone(), typography::SMALL.size(14.0, 20.0))
                .color(theme::muted())
                .nudge(0.5),
        ],
    ]
    .align_y(Alignment::Center)
    .height(HEADER);

    let body = container(
        label(
            "Amity runs in the cloud, so it will be back when you reconnect. Everything else keeps \
             working offline:",
            typography::BODY.size(15.0, 23.25),
        )
        .color(theme::body())
        .wrapping(Wrapping::Word)
        .width(Length::Fill)
        .nudge(-0.5),
    )
    .height(BODY);

    // Whole pixels each, as the reference has them: 161, 160, 161.
    let tiles = row![
        works("Apps", 161.0),
        works("Files", 160.0),
        works("Terminal & builds", 161.0)
    ]
    .spacing(10);

    // The labels stand half a pixel higher than a large button's own, as measured.
    let retry = button_with(
        label(
            if dialog.trying { "Trying…" } else { "Try again" },
            typography::BUTTON_LARGE,
        )
        .wrapping(Wrapping::None)
        .nudge(-0.5),
        ButtonKind::Primary,
        ButtonSize::Large,
    )
    // Whole pixels wide, as in the reference: a width that follows the label is not, and
    // its corners then come out unlike each other. The label stands in the middle.
    .width(99)
    .height(BUTTONS)
    .padding(0)
    .align_x(Alignment::Center)
    .style(|status| button_appearance(ButtonKind::Primary, tokens::radius::FIELD, status))
    .on_press_maybe((!dialog.trying).then_some(Message::OfflineRetry));
    let buttons = row![
        space().width(Length::Fill),
        button_with(
            label("Network settings", typography::BUTTON_LARGE.weight(500))
                .wrapping(Wrapping::None)
                .nudge(-0.5),
            ButtonKind::Secondary,
            ButtonSize::Large
        )
        .width(152)
        .padding(0)
        .align_x(Alignment::Center)
        .style(|status| button_appearance(ButtonKind::Secondary, tokens::radius::FIELD, status))
        .on_press(Message::OfflineNetwork),
        space().width(10),
        retry,
    ]
    .align_y(Alignment::Center)
    .height(BUTTONS);

    let mut content = column![
        header,
        space().height(GAP),
        body,
        space().height(AFTER_BODY),
        tiles,
        space().height(GAP),
    ];
    if !dialog.waiting.is_empty() {
        content = content.push(waiting(dialog));
        if list_rows(dialog) > 0 {
            content = content.push(list(dialog));
        }
        content = content.push(space().height(GAP));
    }
    content = content.push(buttons);

    let (left, top, _, height) = place(dialog, screen);
    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let panel = container(content)
        .width(WIDTH)
        .height(height)
        .padding(PADDING)
        .style(move |_| panel(fill, over(10), CORNER));
    let panel = cast(panel, tokens::shadow::WINDOW, CORNER);

    // A press beside the dialog closes it; one on it does not reach what is behind.
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseOffline);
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

    fn dialog(waiting: usize, listed: bool) -> OfflineDialog {
        OfflineDialog {
            detail: "No internet connection".to_owned(),
            waiting: (0..waiting).map(|number| format!("request {number}")).collect(),
            listed,
            trying: false,
        }
    }

    #[test]
    fn the_dialog_stands_where_its_reference_has_it() {
        // Screenshot 15: two requests wait; the panel is at 440, 170 and 560 by 416.
        let screen = Size::new(1440.0, 900.0);
        assert_eq!(place(&dialog(2, false), screen), (440.0, 170.0, 560.0, 416.0));
        // Without waiting requests it is shorter, and still above the middle.
        let (_, top, _, height) = place(&dialog(0, false), screen);
        assert_eq!(height, 340.0);
        assert!(top > 170.0 && top + height / 2.0 < 450.0);
        // On a screen too small for it, it starts at the screen's edge.
        assert_eq!(place(&dialog(2, false), Size::new(400.0, 300.0)).0, 0.0);
        assert_eq!(place(&dialog(2, false), Size::new(400.0, 300.0)).1, 0.0);
    }

    #[test]
    fn the_list_adds_a_row_for_each_request_shown() {
        // The requests, and the row that offers to forget them.
        let closed = height(&dialog(3, false));
        assert_eq!(height(&dialog(3, true)), closed + LIST_TOP + 4.0 * LIST_ROW);
        // No more than five are listed, and one row says how many more there are.
        assert_eq!(list_rows(&dialog(9, true)), OfflineDialog::LISTED + 2);
        assert_eq!(list_rows(&dialog(9, false)), 0);
        assert_eq!(list_rows(&dialog(5, true)), 6);
        // Nothing waits: nothing is listed, whatever the dialog was told before.
        assert_eq!(list_rows(&dialog(0, true)), 0);
        assert_eq!(height(&dialog(0, true)), height(&dialog(0, false)));
    }
}
