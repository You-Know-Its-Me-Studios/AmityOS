//! The taskbar (design screenshot 01; system.md 8.6).
//!
//! All positions are measured on the reference. The bar is the whole surface: 64 high,
//! 16 from the sides and 12 from the bottom of the screen.

use amity_ui::{
    controls::{dot, key_cap, ringed_dot},
    icon::{art, emblem, icon, icon_stroked, Icon},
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

/// The agent's state: a dot in the state colour and "amity ·" over the detail.
fn agent<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let marker: Element<'a, Message> = match bar.agent.kind {
        AgentKind::Ready => dot(theme::success(), 7.0).into(),
        AgentKind::Working => ringed_dot(theme::color(state::WORKING), 7.0).into(),
        AgentKind::Waiting => dot(theme::warning(), 7.0).into(),
        AgentKind::Stopped => dot(theme::danger(), 7.0).into(),
    };
    let line = |content: String| label(content, typography::CODE.size(12.0, 16.5)).color(theme::body());
    row![
        marker,
        space().width(27),
        column![line("amity ·".to_owned()), line(bar.agent.detail.clone())].align_x(Alignment::Center),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// Stroke of the status icons on the 24 unit grid.
const STATUS_STROKE: f32 = 2.4;

fn status<'a>(bar: &'a Taskbar) -> Row<'a, Message> {
    let mut icons = row![].align_y(Alignment::Center);
    let mut gap = 0.0;
    if let Some(connected) = bar.status.wifi {
        let symbol = if connected { Icon::WifiOn } else { Icon::WifiOff };
        icons = icons.push(icon_stroked(symbol, 18.0, status_color(), STATUS_STROKE));
        gap = 24.0;
    }
    if let Some(volume) = bar.status.volume {
        let symbol = if volume <= 0.0 {
            Icon::VolumeX
        } else if volume < 0.5 {
            Icon::Volume1
        } else {
            // Feather's loud speaker is wider than the reference's.
            Icon::VolumeLoud
        };
        icons =
            icons
                .push(space().width(gap))
                .push(icon_stroked(symbol, 18.0, status_color(), STATUS_STROKE));
        gap = 21.0;
    }
    if let Some((_, charging)) = bar.status.battery {
        let symbol = if charging {
            Icon::BatteryCharging
        } else {
            Icon::BatteryFull
        };
        icons =
            icons
                .push(space().width(gap))
                .push(icon_stroked(symbol, 18.0, status_color(), STATUS_STROKE));
    }
    icons
}

fn workspace<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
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
    .align_y(Alignment::Center)
    .into()
}

/// The clock. In the full taskbar its column is narrow and the date takes two centred
/// lines (screenshot 01); otherwise the date is one line, right-aligned (screenshot 07).
fn clock<'a>(bar: &'a Taskbar) -> Element<'a, Message> {
    let time = label(bar.time.clone(), typography::CLOCK).color(theme::text());
    let date = label(bar.date.clone(), typography::MICRO.size(11.0, 13.5)).color(theme::muted());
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
        column![time.nudge(-1.0), date].align_x(Alignment::End).into()
    }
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
    if sections.agent {
        right = right.push(agent(bar)).push(space().width(43));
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
    right = right.push(clock(bar));

    let right_inset = if sections.workspace { 22.5 } else { 20.5 };
    // The full taskbar centres the prompt in the bar; the other forms centre it in the
    // space between the two sides, as their references do.
    let centred_in_bar = sections.prompt && sections.apps;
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
