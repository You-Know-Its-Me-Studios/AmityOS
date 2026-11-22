//! The taskbar (design screenshot 01; system.md 8.6).
//!
//! All positions are measured on the reference. The bar is the whole surface: 64 high,
//! 16 from the sides and 12 from the bottom of the screen.

use amity_ui::{
    controls::{dot, key_cap, ringed_dot},
    dashed::dashed_outline,
    icon::{art, emblem, icon, icon_stroked, wifi_signal, Icon},
    pressable::{pressable, Appearance},
    surfaces::{divider, panel},
    text::{font, label},
    theme,
    tokens::{metric, radius, state, tint, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{column, container, image, row, space, stack, svg, text::Wrapping, Row},
    Alignment, Background, Color, Element, Length, Padding,
};

use crate::{
    app::Message,
    model::{AgentKind, AppButton, Mark, Picture, Sections, Taskbar},
};

/// Height of the bar in logical pixels.
pub const HEIGHT: u32 = metric::TASKBAR_HEIGHT as u32;
/// Icons at the right: Wi-Fi, volume, battery. Brighter than body text (#E4E1F7).
fn status_color() -> Color {
    Color::from_rgb8(0xE4, 0xE1, 0xF7)
}

/// The picture of an application or desktop item in a square of `size`.
pub fn picture<'a, Message: 'a>(picture: &Picture, size: f32) -> Element<'a, Message> {
    match picture {
        Picture::Art(drawing) => art(*drawing, size).into(),
        Picture::File(path) => {
            let is_svg = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
            if is_svg {
                svg(svg::Handle::from_path(path)).width(size).height(size).into()
            } else {
                image(image::Handle::from_path(path))
                    .width(size)
                    .height(size)
                    .into()
            }
        }
        Picture::Initials(letters) => container(
            label(
                letters.clone(),
                typography::LABEL_STRONG.size((size * 0.38).round(), size * 0.5),
            )
            .color(theme::text()),
        )
        .width(size)
        .height(size)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::selection_strong())),
            border: border::rounded(size * 0.25),
            ..container::Style::default()
        })
        .into(),
    }
}

/// The Amity button: opens the launcher.
fn amity_button<'a>() -> Element<'a, Message> {
    pressable(emblem(30.0))
        .width(metric::TASKBAR_BUTTON)
        .height(metric::TASKBAR_BUTTON)
        .center()
        .on_press(Message::ToggleLauncher)
        .style(|status| {
            let strength = if status.pressed {
                26
            } else if status.hovered {
                22
            } else {
                18
            };
            Appearance::filled(theme::tinted(theme::accent().color(), strength), radius::CARD)
        })
        .into()
}

fn app_button<'a>(button: &'a AppButton, index: usize, icon_scale: f32) -> Element<'a, Message> {
    let mark: Element<'a, Message> = match button.mark {
        Mark::None => space().into(),
        Mark::Running => container("")
            .width(5.5)
            .height(3)
            .style(|_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.78,
                    ..theme::muted()
                })),
                border: border::rounded(1.5),
                ..container::Style::default()
            })
            .into(),
        Mark::Active => container("")
            .width(16)
            .height(3)
            .style(|_| container::Style {
                background: Some(Background::Color(theme::accent_mid())),
                border: border::rounded(1.5),
                ..container::Style::default()
            })
            .into(),
    };
    let active = button.mark == Mark::Active;
    pressable(stack![
        container(picture(&button.picture, (32.0 * icon_scale).round().min(40.0))).center(Length::Fill),
        container(mark)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Bottom)
            .padding(Padding {
                bottom: 3.0,
                ..Padding::ZERO
            }),
    ])
    .width(metric::TASKBAR_BUTTON)
    .height(metric::TASKBAR_BUTTON)
    .on_press(Message::AppPressed(index))
    .on_secondary_press_at(move |bounds, _| Message::AppMenu(index, bounds))
    .style(move |status| {
        if status.pressed {
            Appearance::filled(theme::pressed_fill(), radius::CARD)
        } else if active || status.hovered {
            Appearance::filled(theme::hover_fill(), radius::CARD)
        } else {
            Appearance::clear(radius::CARD)
        }
    })
    .into()
}

/// The prompt: opens the launcher. With key caps the placeholder takes two lines, as in
/// screenshot 01.
fn prompt<'a>(sections: Sections) -> Element<'a, Message> {
    let placeholder = label(
        "Ask Amity, open an app, or run a command",
        typography::BODY.size(14.0, 17.0),
    )
    .color(theme::muted())
    .wrapping(Wrapping::Word)
    .width(Length::Fill);
    let mut content = row![].align_y(Alignment::Center);
    if sections.key_caps {
        content = content
            .push(icon(Icon::Loader, 16.0, theme::accent_soft()))
            .push(space().width(11))
            .push(placeholder)
            .push(space().width(10))
            .push(key_cap("Super"))
            .push(space().width(4))
            .push(key_cap("Space"));
    } else {
        content = content.push(placeholder);
    }
    let fill = theme::tinted(amity_ui::tokens::text::TEXT, 6);
    let edge = theme::tinted(theme::accent().soft(), tint::PROMPT_BORDER);
    pressable(content)
        .width(metric::PROMPT_WIDTH)
        .height(metric::PROMPT_HEIGHT)
        .padding(Padding {
            left: if sections.key_caps { 16.0 } else { 15.0 },
            right: 9.0,
            ..Padding::ZERO
        })
        .on_press(Message::ToggleLauncher)
        .style(move |status| {
            let fill = if status.hovered {
                theme::tinted(amity_ui::tokens::text::TEXT, 8)
            } else {
                fill
            };
            Appearance::filled(fill, radius::CARD).border(theme::over(edge, fill), 1.0)
        })
        .into()
}

/// The prompt's place while Amity cannot be reached (screenshot 15): a field with a
/// dashed outline that says so. A press opens the dialog that explains it.
fn offline_field<'a>() -> Element<'a, Message> {
    let fill = theme::tinted(amity_ui::tokens::text::TEXT, 3);
    let edge = theme::tinted(amity_ui::tokens::text::TEXT, 18);
    let content = row![
        icon(Icon::CloudCut, 16.0, theme::muted()),
        space().width(10),
        label(
            "Amity is offline · apps and commands still work",
            typography::BODY.size(14.0, 17.0)
        )
        .color(theme::muted())
        .wrapping(Wrapping::None),
    ]
    .align_y(Alignment::Center);
    stack![
        pressable(content)
            .width(metric::PROMPT_WIDTH)
            .height(metric::PROMPT_HEIGHT)
            .padding(Padding {
                left: 15.0,
                right: 9.0,
                ..Padding::ZERO
            })
            .on_press(Message::OpenOffline)
            .style(move |status| {
                let fill = if status.hovered {
                    theme::tinted(amity_ui::tokens::text::TEXT, 5)
                } else {
                    fill
                };
                Appearance::filled(fill, radius::CARD)
            }),
        dashed_outline(metric::PROMPT_WIDTH, metric::PROMPT_HEIGHT, radius::CARD, edge),
    ]
    .into()
}

/// The dot of the agent's state, and the colour of the words beside it.
fn agent_marker<'a>(kind: AgentKind) -> (Element<'a, Message>, Color) {
    match kind {
        AgentKind::Ready => (dot(theme::success(), 7.0).into(), theme::body()),
        AgentKind::Working => (
            ringed_dot(theme::color(state::WORKING), 7.0).into(),
            theme::body(),
        ),
        AgentKind::Waiting | AgentKind::StandIn => (dot(theme::warning(), 7.0).into(), theme::body()),
        AgentKind::Stopped => (dot(theme::danger(), 7.0).into(), theme::body()),
        // Lighter than the dot, as in screenshot 15.
        AgentKind::Offline => (
            dot(theme::danger(), 7.0).into(),
            Color::from_rgb8(0xFC, 0xA5, 0xA5),
        ),
    }
}

/// The agent's state: a dot in the state colour and "amity ·" over the detail.
fn agent<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let (marker, color) = agent_marker(bar.agent.kind);
    let line = move |content: String| label(content, typography::CODE.size(12.0, 16.5)).color(color);
    row![
        marker,
        space().width(27),
        column![line("amity ·".to_owned()), line(bar.agent.detail.clone())].align_x(Alignment::Center),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// The agent's state in one line, as the taskbar without status icons and workspace
/// has it (screenshot 15).
fn agent_line<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let (marker, color) = agent_marker(bar.agent.kind);
    row![
        marker,
        space().width(8.5),
        label(
            format!("amity · {}", bar.agent.detail),
            typography::CODE.size(12.0, 16.5)
        )
        .color(color),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// The corners of the Wi-Fi symbol's button (screenshot 24).
const WIFI_BUTTON_CORNER: f32 = 10.0;

/// Stroke of the status icons on the 24 unit grid.
const STATUS_STROKE: f32 = 2.4;

fn status<'a>(bar: &'a Taskbar) -> Row<'a, Message> {
    let mut icons = row![].align_y(Alignment::Center);
    let mut gap = 0.0;
    if let Some(connected) = bar.status.wifi {
        // Connected, the symbol of screenshot 01: three arcs and the dot, 17 across in the
        // place of 18; otherwise the symbol with a line through it.
        let symbol: Element<'a, Message> = if connected {
            wifi_signal(3, true, 17.0, status_color()).into()
        } else {
            icon_stroked(Icon::WifiOff, 18.0, status_color(), STATUS_STROKE).into()
        };
        // The symbol is a button of 40 by 40 around it, which opens the Wi-Fi picker above
        // it (screenshot 24) and is filled while the picker is open, as the clock is for
        // the calendar. A press says where the button stands: the picker stands by it.
        let open = bar.wifi_open;
        icons = icons.push(
            pressable(symbol)
                .width(18)
                .height(18)
                .center()
                .outset(Padding::new(11.0))
                .on_press_at(Message::ToggleWifi)
                .style(move |status| {
                    if open {
                        Appearance::filled(theme::tinted(theme::accent().color(), 29), WIFI_BUTTON_CORNER)
                    } else if status.hovered || status.pressed {
                        Appearance::filled(theme::tinted(amity_ui::tokens::text::TEXT, 6), WIFI_BUTTON_CORNER)
                    } else {
                        Appearance::clear(WIFI_BUTTON_CORNER)
                    }
                }),
        );
        gap = 24.0;
    }
    // The sound and the battery are one button, which opens the control centre (screen
    // 09) and is filled while it is open.
    let mut sound_power = row![].align_y(Alignment::Center);
    let mut inner_gap = 0.0;
    if let Some(volume) = bar.status.volume {
        let symbol = if volume <= 0.0 {
            Icon::VolumeX
        } else if volume < 0.5 {
            Icon::Volume1
        } else {
            // Feather's loud speaker is wider than the reference's.
            Icon::VolumeLoud
        };
        sound_power = sound_power.push(icon_stroked(symbol, 18.0, status_color(), STATUS_STROKE));
        inner_gap = 21.0;
    }
    if let Some((_, charging)) = bar.status.battery {
        let symbol = if charging {
            Icon::BatteryCharging
        } else {
            Icon::BatteryFull
        };
        sound_power = sound_power.push(space().width(inner_gap)).push(icon_stroked(
            symbol,
            18.0,
            status_color(),
            STATUS_STROKE,
        ));
    }
    if bar.status.volume.is_some() || bar.status.battery.is_some() {
        let open = bar.control_open;
        icons = icons.push(space().width(gap)).push(
            pressable(sound_power)
                .height(18)
                .center()
                .outset(Padding::new(11.0))
                .on_press(Message::ToggleControl)
                .style(move |status| {
                    if open {
                        Appearance::filled(theme::tinted(theme::accent().color(), 29), WIFI_BUTTON_CORNER)
                    } else if status.hovered || status.pressed {
                        Appearance::filled(theme::tinted(amity_ui::tokens::text::TEXT, 6), WIFI_BUTTON_CORNER)
                    } else {
                        Appearance::clear(WIFI_BUTTON_CORNER)
                    }
                }),
        );
    }
    icons
}

fn workspace<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    // A press shows the workspaces to switch to.
    pressable(
        row![
            icon(Icon::GridPlus, 18.0, theme::accent_soft()),
            space().width(10),
            column![
                label("Workspace", typography::MICRO.size(11.0, 13.0)).color(theme::muted()),
                label(bar.workspace.clone(), typography::LABEL.size(14.0, 17.0))
                    .color(theme::text())
                    .nudge(-1.5),
            ],
        ]
        .align_y(Alignment::Center),
    )
    .on_press_at(Message::WorkspaceMenu)
    .style(|status| {
        if status.pressed || status.hovered {
            Appearance::filled(theme::hover_fill(), radius::CARD)
        } else {
            Appearance::clear(radius::CARD)
        }
    })
    .into()
}

/// The clock. In the full taskbar its column is narrow and the date takes two centred
/// lines (screenshot 01); otherwise the date is one line, right-aligned (screenshot 07).
fn clock<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let time = label(bar.time.clone(), typography::CLOCK).color(theme::text());
    // On the filled button of the open calendar the date is a step lighter (screenshot 25).
    let date = label(bar.date.clone(), typography::MICRO.size(11.0, 13.5)).color(if bar.calendar_open {
        theme::body()
    } else {
        theme::muted()
    });
    if bar.sections.workspace {
        column![
            container(time).width(50.5).align_x(Horizontal::Right),
            // The date's two lines are centred 1.5 px left of the column's centre.
            container(
                date.width(49)
                    .align_x(Horizontal::Center)
                    .wrapping(Wrapping::Word)
            )
            .padding(Padding {
                right: 1.5,
                ..Padding::ZERO
            }),
        ]
        .into()
    } else {
        // Both lines a pixel above where the column would put them (screenshots 07, 15).
        column![time.nudge(-1.0), date.nudge(-1.0)]
            .align_x(Alignment::End)
            .into()
    }
}

/// The clock as the button that opens the calendar above it (screenshot 25): filled
/// while the calendar is open. The clock takes the room it took before it was a button:
/// the button reaches beyond it, 18 at the left and 10 at the right, and is 48 high.
///
/// While the calendar is open the clock's text stands 4 further left, in the middle of
/// the button: screenshot 25 has it there, and 07 and 15, where nothing is open, 4
/// further right.
fn clock_button<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let open = bar.calendar_open;
    let text = if open {
        amity_ui::text::shifted(clock(bar), -4.0, 0.0)
    } else {
        clock(bar)
    };
    pressable(text)
        .height(48)
        .align_y(Vertical::Center)
        .outset(Padding {
            left: 18.0,
            right: 10.0,
            ..Padding::ZERO
        })
        .on_press(Message::ToggleCalendar)
        .style(move |status| {
            if open {
                // The accent at 29 %: over the bar's glass that is the reference's fill.
                Appearance::filled(theme::tinted(theme::accent().color(), 29), 12.0)
            } else if status.hovered || status.pressed {
                Appearance::filled(theme::tinted(amity_ui::tokens::text::TEXT, 6), 12.0)
            } else {
                Appearance::clear(12.0)
            }
        })
        .into()
}

pub fn view(bar: &Taskbar) -> Element<'_, Message> {
    let sections = bar.sections;

    let mut left = row![amity_button()].align_y(Alignment::Center);
    if sections.apps && !bar.apps.is_empty() {
        left = left
            .push(space().width(12))
            .push(divider(28.0))
            .push(space().width(12));
        left = left.push(
            row(bar
                .apps
                .iter()
                .enumerate()
                .map(|(index, button)| app_button(button, index, bar.icon_scale)))
            .spacing(4),
        );
    }

    let mut right = row![].align_y(Alignment::Center);
    if sections.agent && sections.workspace {
        right = right.push(agent(bar)).push(space().width(43));
    } else if sections.agent {
        right = right
            .push(agent_line(bar))
            .push(space().width(14))
            .push(divider(28.0))
            .push(space().width(14.5));
    }
    let any_status = bar.status.wifi.is_some() || bar.status.volume.is_some() || bar.status.battery.is_some();
    if sections.status && any_status {
        right = right.push(status(bar)).push(space().width(21));
    }
    if sections.workspace {
        right = right
            .push(divider(28.0))
            .push(space().width(22))
            .push(workspace(bar))
            .push(space().width(27.5));
    }
    right = right.push(clock_button(bar));

    let right_inset = if sections.workspace { 22.5 } else { 21.0 };
    // What stands in the prompt's place while Amity cannot be reached.
    let prompt = |sections: Sections| -> Element<'_, Message> {
        if bar.offline {
            offline_field()
        } else {
            prompt(sections)
        }
    };
    // The full taskbar centres the prompt in the bar, and so does every form while Amity
    // is offline (screenshot 15); otherwise the other forms centre it in the space
    // between the two sides, as their references do.
    let centred_in_bar = sections.prompt && (sections.apps || bar.offline);
    let middle: Element<'_, Message> = if sections.prompt && !centred_in_bar {
        container(prompt(sections)).center_x(Length::Fill).into()
    } else {
        space().width(Length::Fill).into()
    };
    let sides = row![left, middle, right]
        .align_y(Alignment::Center)
        .padding(Padding {
            left: 10.0,
            right: right_inset - 1.0,
            ..Padding::ZERO
        })
        .height(Length::Fill);
    let content: Element<'_, Message> = if centred_in_bar {
        stack![sides, container(prompt(sections)).center(Length::Fill)].into()
    } else {
        sides.into()
    };

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(|_| container::Style {
            text_color: Some(theme::body()),
            ..panel(theme::glass(), theme::hairline(), radius::TASKBAR)
        })
        .into()
}

/// The font the shell uses when a widget names none.
pub fn default_font() -> iced::Font {
    font(typography::BODY)
}
