//! The control centre and the notification centre beside it (design screenshot 09).
//!
//! The control centre stands above the taskbar at the right of the screen: Wi-Fi, Amity,
//! Bluetooth and the focus timer as tiles; four buttons; the screen's brightness and the
//! sound's volume; how busy the processor is and how much memory is used; the battery,
//! Settings, the lock and the power dialog. Left of it, the notifications that are kept,
//! the newest at the bottom, nearest to the taskbar. Both are glass; a press beside them
//! closes them. Everything shown is the system's.

use std::time::SystemTime;

use amity_config::TaskbarPosition;
use amity_ui::{
    icon::{icon, wifi_signal, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    slider::{meter, slider},
    surfaces::panel,
    text::label,
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, mouse_area, opaque, row, space, stack, text::Wrapping, Column},
    Alignment, Color, Element, Length, Padding, Size,
};

use crate::{
    app::Message,
    machine,
    model::{AmityLink, ControlCentre, Status, Toast, ToastKind},
};

/// The panel: its size, corners, inner margin, and how far it stands from the taskbar
/// and the screen's side.
pub const WIDTH: f32 = 414.0;
pub const HEIGHT: f32 = 449.0;
pub const CORNER: f32 = 18.0;
const PADDING: f32 = 18.0;
const GAP: f32 = 17.0;
/// The tiles, the buttons under them, the space between parts.
const TILE: Size = Size::new(184.0, 60.0);
const TILE_GAP: f32 = 10.0;
const BUTTON: Size = Size::new(87.0, 52.0);
const PART_GAP: f32 = 16.0;
const SLIDERS: f32 = 76.0;
const FIGURES: f32 = 50.0;
const BOTTOM: f32 = 38.0;
/// The notification column: its width, the heading's row, cards and the space between.
pub const COLUMN: f32 = 380.0;
const HEADING: f32 = 30.0;
const UNDER_HEADING: f32 = 11.0;
const CARD: f32 = 66.0;
const CARD_ACTIONS: f32 = 40.0;
const CARD_GAP: f32 = 10.0;
pub const CARD_CORNER: f32 = 14.0;
/// How many notifications the column shows; "Clear all" takes all of them.
pub const SHOWN: usize = 4;
/// The glass of the panels: the calendar's.
const PANEL: Color = Color::from_rgb(13.9 / 255.0, 11.5 / 255.0, 33.8 / 255.0);
const PANEL_OPACITY: f32 = 0.917;

/// What the control centre shows besides what it read itself.
pub struct Shown<'a> {
    pub centre: &'a ControlCentre,
    pub status: Status,
    pub amity: AmityLink,
    /// When the focus timer ends ("01:00"), while it runs.
    pub focus_until: Option<String>,
    /// The notifications that are kept, the newest first.
    pub notifications: &'a [Toast],
    pub now: SystemTime,
}

fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// Where the panel stands: its left and top.
pub fn place(screen: Size, taskbar: TaskbarPosition, reserved: f32) -> (f32, f32) {
    let left = (screen.width - GAP - WIDTH).max(0.0);
    let top = match taskbar {
        TaskbarPosition::Bottom => screen.height - reserved - GAP - HEIGHT,
        TaskbarPosition::Top => reserved + GAP,
    };
    (left.round(), top.round().max(0.0))
}

/// The actions a card shows: a notification that offers nothing but to be dismissed has
/// no buttons in the centre (screenshot 09's cards without actions); "Clear all" and the
/// application take it away.
fn shown_actions(toast: &Toast) -> impl Iterator<Item = &crate::model::ToastAction> {
    toast.actions.iter().filter(|action| action.key != "dismiss")
}

/// How high a notification's card is.
pub fn card_height(toast: &Toast) -> f32 {
    if shown_actions(toast).next().is_none() {
        CARD
    } else {
        CARD + CARD_ACTIONS
    }
}

/// The places of the notification column's cards (left, top, width, height), the
/// newest at the bottom, nearest to the taskbar; one card that says there are none when
/// none are kept.
pub fn cards(
    screen: Size,
    taskbar: TaskbarPosition,
    reserved: f32,
    notifications: &[Toast],
) -> Vec<(f32, f32, f32, f32)> {
    let (panel_left, panel_top) = place(screen, taskbar, reserved);
    let left = (panel_left - GAP - COLUMN).max(0.0);
    let heights: Vec<f32> = if notifications.is_empty() {
        vec![CARD]
    } else {
        notifications.iter().take(SHOWN).map(card_height).collect()
    };
    let mut places = Vec::new();
    match taskbar {
        // Upwards from the panel's lower edge.
        TaskbarPosition::Bottom => {
            let mut bottom = panel_top + HEIGHT;
            for height in heights {
                places.push((left, bottom - height, COLUMN, height));
                bottom -= height + CARD_GAP;
            }
        }
        // Downwards from the panel's top, under the heading.
        TaskbarPosition::Top => {
            let mut top = panel_top + HEADING + UNDER_HEADING;
            for height in heights {
                places.push((left, top, COLUMN, height));
                top += height + CARD_GAP;
            }
        }
    }
    places
}

/// "now", "2m", "1h", "3d".
pub fn age(at: Option<SystemTime>, now: SystemTime) -> String {
    let Some(seconds) = at
        .and_then(|at| now.duration_since(at).ok())
        .map(|age| age.as_secs())
    else {
        return "now".to_owned();
    };
    match seconds {
        0..=59 => "now".to_owned(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// A tile: a symbol, a title and a line under it; filled with the accent while what it
/// stands for is on.
fn tile<'a>(
    symbol: (Element<'a, Message>, f32),
    title: &str,
    line: String,
    on: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let (title_colour, line_colour) = if on {
        (Color::WHITE, Color::from_rgb8(0xED, 0xE6, 0xFD))
    } else {
        (theme::text(), theme::muted())
    };
    let enabled = press.is_some();
    pressable(
        row![
            container(symbol.0).width(symbol.1).center_x(symbol.1),
            space().width(13.5),
            column![
                label(title.to_owned(), typography::LABEL_STRONG.size(14.0, 18.0))
                    .color(title_colour)
                    .wrapping(Wrapping::None),
                label(line, typography::SMALL.size(12.0, 16.0))
                    .color(line_colour)
                    .wrapping(Wrapping::None),
            ]
            .width(Length::Fill)
            .clip(true),
        ]
        .align_y(Alignment::Center),
    )
    .width(TILE.width)
    .height(TILE.height)
    .padding(Padding {
        left: 15.0,
        right: 12.0,
        ..Padding::ZERO
    })
    .on_press_maybe(press)
    .style(move |status| {
        let fill = match (on, status.hovered || status.pressed) {
            (true, false) => theme::accent_color(),
            (true, true) => theme::shade(theme::accent_color(), 0.06),
            (false, false) => over(6),
            (false, true) => over(10),
        };
        let appearance = Appearance::filled(fill, 14.0);
        if enabled {
            appearance
        } else {
            Appearance {
                opacity: 0.55,
                ..appearance
            }
        }
    })
    .into()
}

/// One of the four buttons under the tiles.
fn small_button<'a>(symbol: Icon, size: f32, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(icon(symbol, size, theme::text()))
        .width(BUTTON.width)
        .height(BUTTON.height)
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let fill = if status.hovered || status.pressed {
                over(10)
            } else {
                over(6)
            };
            let appearance = Appearance::filled(fill, 14.0);
            if enabled {
                appearance
            } else {
                Appearance {
                    opacity: 0.45,
                    ..appearance
                }
            }
        })
        .into()
}

/// A round-cornered button of the bottom row.
fn bottom_button<'a>(
    symbol: Icon,
    colour: Color,
    fill: Color,
    press: Option<Message>,
) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(icon(symbol, 17.0, colour))
        .width(BOTTOM)
        .height(BOTTOM)
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let fill = if status.hovered || status.pressed {
                theme::over(over(6), fill)
            } else {
                fill
            };
            let appearance = Appearance::filled(fill, 10.0);
            if enabled {
                appearance
            } else {
                Appearance {
                    opacity: 0.45,
                    ..appearance
                }
            }
        })
        .into()
}

/// A card inside the panel: `text` at 5%.
fn inner_card<'a>(content: impl Into<Element<'a, Message>>, height: f32) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(height)
        .style(|_| panel(over(5), Color::TRANSPARENT, 14.0))
        .into()
}

/// The control centre's panel.
fn panel_view<'a>(shown: &Shown<'a>) -> Element<'a, Message> {
    let centre = shown.centre;
    let wifi = centre.wifi.as_ref();
    let busy = centre.busy.is_some();
    // Wi-Fi: on with the network's name, off, or not there.
    let wifi_tile = match wifi {
        Some(wifi) if wifi.device.is_some() => {
            let line = match (&wifi.connected, wifi.enabled) {
                (Some(network), _) => network.ssid.clone(),
                (None, true) => "Not connected".to_owned(),
                (None, false) => "Off".to_owned(),
            };
            let arcs = wifi.connected.as_ref().map_or(3, |network| network.arcs());
            let colour = if wifi.enabled { Color::WHITE } else { theme::text() };
            tile(
                (wifi_signal(arcs, false, 18.0, colour).into(), 18.0),
                "Wi-Fi",
                line,
                wifi.enabled,
                (!busy).then_some(Message::ControlWifi),
            )
        }
        Some(_) => tile(
            (icon(Icon::WifiOff, 18.0, theme::muted()).into(), 18.0),
            "Wi-Fi",
            "No Wi-Fi".to_owned(),
            false,
            None,
        ),
        None => tile(
            (wifi_signal(3, false, 18.0, theme::text()).into(), 18.0),
            "Wi-Fi",
            "Reading…".to_owned(),
            false,
            None,
        ),
    };
    let (amity_line, amity_on) = match shown.amity {
        AmityLink::Cloud => ("Cloud · connected", true),
        AmityLink::StandIn => ("Stand-in · connected", true),
        AmityLink::Offline => ("Offline", false),
        AmityLink::SignedOut => ("Signed out", false),
    };
    let amity_tile = tile(
        (amity_ui::icon::emblem(18.0).into(), 20.0),
        "Amity",
        amity_line.to_owned(),
        amity_on,
        Some(Message::ControlAmity),
    );
    let bluetooth_tile = match centre.bluetooth {
        Some(Some(on)) => tile(
            (
                icon(
                    Icon::Bluetooth,
                    18.0,
                    if on { Color::WHITE } else { theme::text() },
                )
                .into(),
                18.0,
            ),
            "Bluetooth",
            if on { "On" } else { "Off" }.to_owned(),
            on,
            (!busy).then_some(Message::ControlBluetooth),
        ),
        Some(None) => tile(
            (icon(Icon::Bluetooth, 18.0, theme::muted()).into(), 18.0),
            "Bluetooth",
            "Not there".to_owned(),
            false,
            None,
        ),
        None => tile(
            (icon(Icon::Bluetooth, 18.0, theme::text()).into(), 18.0),
            "Bluetooth",
            "Reading…".to_owned(),
            false,
            None,
        ),
    };
    let focusing = shown.focus_until.is_some();
    let focus_tile = tile(
        (
            icon(
                Icon::Moon,
                18.0,
                if focusing { Color::WHITE } else { theme::text() },
            )
            .into(),
            18.0,
        ),
        "Focus",
        match &shown.focus_until {
            Some(until) => format!("Silence until {until}"),
            None => "Off".to_owned(),
        },
        focusing,
        Some(Message::FocusToggle),
    );

    // Night light needs the compositor's colour control; recording and the screenshot
    // need their tool (screen 26); editing the panel is not designed: none can be pressed.
    let buttons = row![
        small_button(Icon::Sun, 18.0, None),
        small_button(Icon::Record, 18.0, None),
        small_button(Icon::Maximize, 18.0, None),
        small_button(Icon::Edit2, 15.0, None),
    ]
    .spacing(TILE_GAP);

    let volume = shown.status.volume;
    let mut sliders: Column<'a, Message> = column![].spacing(12).padding(Padding::from([0.0, 14.0]));
    if let Some(light) = &centre.backlight {
        sliders = sliders.push(
            row![
                container(icon(Icon::Sun, 15.0, theme::body()))
                    .width(18)
                    .center_x(18),
                space().width(12),
                slider(light.fraction(), Message::Brightness)
                    .fill(theme::accent_soft())
                    .knob(Color::TRANSPARENT),
            ]
            .align_y(Alignment::Center),
        );
    }
    if let Some(volume) = volume {
        let symbol = if volume <= 0.0 {
            Icon::VolumeX
        } else {
            // The loudspeaker without its waves (screenshot 09).
            Icon::Volume
        };
        sliders = sliders.push(
            row![
                pressable(icon(symbol, 15.0, theme::body()))
                    .width(18)
                    .height(18)
                    .center()
                    .on_press(Message::Mute),
                space().width(12),
                slider(volume, Message::Volume)
                    .fill(theme::accent_soft())
                    .knob(Color::TRANSPARENT),
            ]
            .align_y(Alignment::Center),
        );
    }
    let sliders = inner_card(
        container(sliders).height(Length::Fill).align_y(Vertical::Center),
        SLIDERS,
    );

    let figure = |caption: &'static str, value: Option<f32>, colour: Color| -> Element<'a, Message> {
        let percent = value.map_or("–".to_owned(), |value| {
            format!("{}%", (value * 100.0).round() as u32)
        });
        column![
            row![
                label(caption, typography::SMALL.size(12.0, 16.0)).color(theme::muted()),
                space().width(Length::Fill),
                label(percent, typography::LABEL.size(12.0, 16.0)).color(theme::text()),
            ],
            space().height(7),
            meter(value.unwrap_or(0.0), colour, 4.0),
        ]
        .width(Length::Fill)
        .into()
    };
    let figures = inner_card(
        container(
            row![
                figure("CPU", centre.cpu, theme::color(tokens::accent::VIOLET_MID)),
                space().width(13),
                figure("Memory", centre.memory, Color::from_rgb8(0x60, 0xA5, 0xFA)),
            ]
            .padding(Padding::from([0.0, 14.0])),
        )
        .height(Length::Fill)
        .align_y(Vertical::Center),
        FIGURES,
    );

    let battery: Element<'a, Message> = match &centre.battery {
        Some(battery) => row![
            icon(
                if battery.charging {
                    Icon::BatteryCharging
                } else {
                    Icon::BatteryFull
                },
                16.0,
                Color::from_rgb8(0xE4, 0xE1, 0xF7)
            ),
            space().width(11),
            label(machine::battery_line(battery), typography::SMALL.size(13.0, 18.0)).color(theme::body()),
        ]
        .align_y(Alignment::Center)
        .into(),
        None => space().into(),
    };
    let bottom = row![
        battery,
        space().width(Length::Fill),
        bottom_button(
            Icon::Settings,
            theme::body(),
            over(6),
            Some(Message::ControlSettings)
        ),
        space().width(6),
        // The lock screen is screen 05, not built yet.
        bottom_button(Icon::Lock, theme::body(), over(6), None),
        space().width(6),
        bottom_button(
            Icon::Power,
            theme::danger(),
            Color {
                a: 0.16,
                ..theme::danger()
            },
            Some(Message::ControlPower)
        ),
    ]
    .align_y(Alignment::Center)
    .height(BOTTOM);

    let mut parts = column![
        row![wifi_tile, space().width(TILE_GAP), amity_tile],
        space().height(TILE_GAP),
        row![bluetooth_tile, space().width(TILE_GAP), focus_tile],
        space().height(PART_GAP),
        buttons,
        space().height(PART_GAP),
        sliders,
        space().height(PART_GAP),
        figures,
        space().height(19),
        bottom,
    ];
    if let Some(problem) = centre.problem.as_ref().or(centre.busy.as_ref()) {
        parts = parts.push(
            label(problem.clone(), typography::SMALL.size(12.0, 16.0))
                .color(if centre.problem.is_some() {
                    theme::warning()
                } else {
                    theme::muted()
                })
                .wrapping(Wrapping::None),
        );
    }
    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    cast(
        container(parts)
            .width(WIDTH)
            .height(HEIGHT)
            .padding(PADDING)
            .clip(true)
            .style(move |_| panel(fill, over(12), CORNER)),
        tokens::shadow::POPUP,
        CORNER,
    )
    .into()
}

/// A notification's card in the column.
fn notification_card<'a>(toast: &'a Toast, now: SystemTime) -> Element<'a, Message> {
    let (symbol, colour) = match toast.kind {
        ToastKind::Success => (Icon::Check, theme::success()),
        ToastKind::Warning => (Icon::AlertTriangle, theme::warning()),
        ToastKind::Failure => (Icon::X, theme::danger()),
        ToastKind::Information => (Icon::Info, theme::accent_soft()),
    };
    let symbol_tile = container(icon(symbol, 16.0, colour))
        .width(32)
        .height(32)
        .center_x(32)
        .center_y(32)
        .style(move |_| panel(Color { a: 0.16, ..colour }, Color::TRANSPARENT, 9.0));
    let symbol_tile = container(symbol_tile).padding(Padding {
        top: 2.0,
        ..Padding::ZERO
    });
    let title = match &toast.source {
        Some((app, _)) if !app.is_empty() && !toast.title.is_empty() => toast.title.clone(),
        Some((app, _)) if toast.title.is_empty() => app.clone(),
        _ => toast.title.clone(),
    };
    let mut text = column![
        row![
            label(title, typography::LABEL_STRONG.size(14.0, 19.0))
                .color(theme::text())
                .wrapping(Wrapping::None)
                .width(Length::Fill),
            label(age(toast.at, now), typography::SMALL.size(12.0, 16.0))
                .color(theme::muted())
                .nudge(-1.5),
        ]
        .align_y(Alignment::Start),
        label(toast.detail.clone(), typography::SMALL.size(13.0, 18.0))
            .color(theme::body())
            .wrapping(Wrapping::None),
    ]
    .width(Length::Fill)
    .clip(true);
    if shown_actions(toast).next().is_some() {
        let mut buttons = row![].spacing(8);
        for (index, action) in shown_actions(toast).enumerate() {
            let primary = index == 0;
            buttons = buttons.push(
                pressable(
                    label(action.label.clone(), typography::LABEL.size(13.0, 18.0)).color(if primary {
                        Color::from_rgb8(0x12, 0x0F, 0x24)
                    } else {
                        theme::text()
                    }),
                )
                .height(30)
                .padding(Padding::from([0.0, 12.0]))
                .align_y(Vertical::Center)
                .on_press(Message::ToastAction(toast.id, action.key.clone()))
                .style(move |status| {
                    let hovered = status.hovered || status.pressed;
                    if primary {
                        Appearance::filled(if hovered { over(85) } else { Color::WHITE }, 8.0)
                    } else {
                        Appearance::filled(if hovered { over(8) } else { Color::TRANSPARENT }, 8.0)
                            .border(over(18), 1.0)
                    }
                }),
            );
        }
        text = text.push(space().height(10)).push(buttons);
    }
    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    container(row![symbol_tile, space().width(12), text].align_y(Alignment::Start))
        .width(COLUMN)
        .height(card_height(toast))
        .padding(Padding {
            top: 15.0,
            right: 15.0,
            bottom: 0.0,
            left: 15.0,
        })
        .style(move |_| panel(fill, over(10), CARD_CORNER))
        .into()
}

/// The control centre and the notification column on a surface of `screen`.
pub fn view<'a>(
    shown: Shown<'a>,
    screen: Size,
    taskbar: TaskbarPosition,
    reserved: f32,
) -> Element<'a, Message> {
    let (left, top) = place(screen, taskbar, reserved);
    let places = cards(screen, taskbar, reserved, shown.notifications);
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseControl);

    let mut layers: Vec<Element<'a, Message>> = vec![beside.into()];
    // The panel.
    layers.push(
        container(opaque(panel_view(&shown)))
            .padding(Padding {
                top,
                left,
                ..Padding::ZERO
            })
            .into(),
    );
    // The heading of the column, above its last card.
    let column_left = places.first().map_or(0.0, |place| place.0);
    let column_top = places.iter().map(|place| place.1).fold(f32::INFINITY, f32::min);
    let heading_top = match taskbar {
        TaskbarPosition::Bottom => column_top - UNDER_HEADING - HEADING,
        TaskbarPosition::Top => top,
    };
    let clear = pressable(label("Clear all", typography::SMALL.size(12.5, 18.0)).color(theme::text()))
        .height(HEADING)
        .padding(Padding::from([0.0, 10.0]))
        .align_y(Vertical::Center)
        .on_press_maybe((!shown.notifications.is_empty()).then_some(Message::ClearNotifications))
        .style(|status| {
            // Grey and nearly opaque, whatever the wallpaper behind it (screenshot 09).
            let grey: u8 = if status.hovered || status.pressed {
                0x63
            } else {
                0x53
            };
            Appearance::filled(Color::from_rgba8(grey, grey - 1, grey + 13, 0.92), 8.0)
        });
    layers.push(
        container(opaque(
            row![
                label("Notifications", typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::text()),
                space().width(Length::Fill),
                clear,
            ]
            .align_y(Alignment::Center)
            .width(COLUMN - 4.0)
            .height(HEADING),
        ))
        .padding(Padding {
            top: heading_top.max(0.0),
            left: column_left + 4.0,
            ..Padding::ZERO
        })
        .into(),
    );
    // The cards, the newest nearest to the taskbar.
    if shown.notifications.is_empty() {
        let (x, y, _, _) = places[0];
        let fill = Color {
            a: PANEL_OPACITY,
            ..PANEL
        };
        layers.push(
            container(opaque(
                container(
                    label("No notifications", typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
                )
                .width(COLUMN)
                .height(CARD)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(move |_| panel(fill, over(10), CARD_CORNER)),
            ))
            .padding(Padding {
                top: y,
                left: x,
                ..Padding::ZERO
            })
            .into(),
        );
    } else {
        for (toast, (x, y, _, _)) in shown.notifications.iter().take(SHOWN).zip(places) {
            layers.push(
                container(opaque(notification_card(toast, shown.now)))
                    .padding(Padding {
                        top: y,
                        left: x,
                        ..Padding::ZERO
                    })
                    .into(),
            );
        }
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(id: u32, actions: usize) -> Toast {
        Toast {
            id,
            kind: ToastKind::Information,
            title: format!("t{id}"),
            detail: String::new(),
            age: String::new(),
            actions: (0..actions)
                .map(|n| crate::model::ToastAction {
                    label: format!("a{n}"),
                    key: format!("k{n}"),
                })
                .collect(),
            source: None,
            at: None,
            resident: false,
            until: None,
        }
    }

    #[test]
    fn the_panel_and_the_column_stand_as_in_the_screenshot() {
        let screen = Size::new(1440.0, 900.0);
        // Screenshot 09: 1009..1423 by 358..807 above a taskbar of 76.
        assert_eq!(place(screen, TaskbarPosition::Bottom, 76.0), (1009.0, 358.0));
        // Its three cards: 160, 66 and 64 high, the newest at the bottom, 17 left of it.
        let shown = [toast(3, 0), toast(2, 0), toast(1, 2)];
        let places = cards(screen, TaskbarPosition::Bottom, 76.0, &shown);
        assert_eq!(places[0], (612.0, 741.0, 380.0, 66.0));
        assert_eq!(places[1], (612.0, 665.0, 380.0, 66.0));
        assert_eq!(places[2].1 + places[2].3, 655.0);
        // No more than four; one that says there are none.
        let many: Vec<Toast> = (0..9).map(|n| toast(n, 0)).collect();
        assert_eq!(cards(screen, TaskbarPosition::Bottom, 76.0, &many).len(), SHOWN);
        assert_eq!(cards(screen, TaskbarPosition::Bottom, 76.0, &[]).len(), 1);
    }

    #[test]
    fn ages() {
        let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let ago = |seconds: u64| age(Some(now - std::time::Duration::from_secs(seconds)), now);
        assert_eq!(ago(5), "now");
        assert_eq!(ago(130), "2m");
        assert_eq!(ago(3700), "1h");
        assert_eq!(ago(200_000), "2d");
        assert_eq!(age(None, now), "now");
    }
}
