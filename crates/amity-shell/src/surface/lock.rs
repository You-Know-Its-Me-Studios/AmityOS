//! The lock screen (design screenshot 05): the time and the date, what came while the
//! session was locked, the user with the password field, and the Wi-Fi, accessibility and
//! power buttons, over the wallpaper veiled more on the left. On a surface that covers the
//! screen; the compositor draws nothing else while the session is locked. Measured on
//! screenshot 05.

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::{typography, TypeStyle},
};
use iced::{
    alignment::{Horizontal, Vertical},
    gradient,
    widget::{column, container, image, row, space, text::Wrapping, text_input, Column, Stack},
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Radians, Size,
};

use crate::{app::Message, model::Picture, surface::background::Backdrop, surface::taskbar::picture};

const VEIL: Color = Color::from_rgb8(0x05, 0x03, 0x12);
const CARD_FILL: Color = Color::from_rgba8(0x0B, 0x0A, 0x20, 0.96);
const CARD_EDGE: Color = Color::from_rgb8(0x23, 0x23, 0x36);
const AVATAR_FILL: Color = Color::from_rgb8(0x4C, 0x1D, 0x95);
const AVATAR_RING: Color = Color::from_rgb8(0x94, 0x78, 0xD3);
const AVATAR_INK: Color = Color::from_rgb8(0xED, 0xE9, 0xFE);
const FIELD_FILL: Color = Color::from_rgba8(0x0B, 0x0E, 0x29, 0.88);
const FIELD_EDGE: Color = Color::from_rgb8(0x55, 0x50, 0x7E);
const PLACEHOLDER: Color = Color::from_rgb8(0x75, 0x75, 0x75);
const VIOLET: Color = Color::from_rgb8(0x8B, 0x5C, 0xF6);
const BUTTON_FILL: Color = Color::from_rgba8(0x0A, 0x07, 0x1F, 0.9);
const BRIGHT: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
const DANGER: Color = Color::from_rgb8(0xF8, 0x71, 0x71);

/// The time, in Space Grotesk.
const CLOCK: TypeStyle = typography::DISPLAY_XL.weight(400).size(148.0, 148.0);
const LEFT: f32 = 96.0;
const CARD_WIDTH: f32 = 379.0;
const AVATAR: f32 = 94.0;
const FIELD: Size = Size::new(340.0, 48.0);
/// The password field, which has the keyboard when the lock screen opens.
pub const PASSWORD_ID: &str = "lock-password";

/// Something that came while the session was locked.
#[derive(Clone, Debug)]
pub struct Away {
    pub picture: Picture,
    pub amity: bool,
    pub title: String,
    pub body: String,
}

/// The lock screen as it is shown.
#[derive(Clone, Debug)]
pub struct Lock {
    pub time: String,
    pub date: String,
    pub user: String,
    pub initial: String,
    pub avatar: Option<std::path::PathBuf>,
    pub away: Vec<Away>,
    pub password: String,
    pub checking: bool,
    /// What PAM or the check said: a wrong password, a security key to touch.
    pub said: Option<(String, bool)>,
}

fn at<'a>(element: impl Into<Element<'a, Message>>, at: Point) -> Element<'a, Message> {
    container(element)
        .padding(Padding {
            left: at.x.max(0.0),
            top: at.y.max(0.0),
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn away_card<'a>(away: &Away) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if away.amity {
        container(emblem(30.0))
            .width(32.0)
            .height(32.0)
            .center(32.0)
            .into()
    } else {
        container(picture(&away.picture, 32.0))
            .width(32.0)
            .height(32.0)
            .into()
    };
    let mut text: Column<'a, Message> =
        column![label(away.title.clone(), typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::text())];
    if !away.body.is_empty() {
        text = text.push(label(away.body.clone(), typography::SMALL.size(13.0, 17.0)).color(theme::muted()));
    }
    container(
        row![mark, text.width(Length::Fill)]
            .spacing(12.5)
            .align_y(Alignment::Center),
    )
    .width(CARD_WIDTH)
    .padding(Padding {
        top: 14.0,
        bottom: 13.0,
        left: 15.0,
        right: 18.0,
    })
    .style(|_| container::Style {
        background: Some(Background::Color(CARD_FILL)),
        border: Border {
            color: CARD_EDGE,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn avatar<'a>(lock: &Lock) -> Element<'a, Message> {
    let inside: Element<'a, Message> = match &lock.avatar {
        Some(path) => image(image::Handle::from_path(path))
            .content_fit(ContentFit::Cover)
            .border_radius(AVATAR / 2.0 - 3.0)
            .width(AVATAR - 6.0)
            .height(AVATAR - 6.0)
            .into(),
        None => label(lock.initial.clone(), typography::LABEL_STRONG.size(44.0, 48.0))
            .color(AVATAR_INK)
            .into(),
    };
    container(inside)
        .width(AVATAR)
        .height(AVATAR)
        .center(AVATAR)
        .style(|_| container::Style {
            background: Some(Background::Color(AVATAR_FILL)),
            border: Border {
                color: AVATAR_RING,
                width: 3.0,
                radius: (AVATAR / 2.0).into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn password_field<'a>(lock: &Lock) -> Element<'a, Message> {
    let mut input = text_input("Password", &lock.password)
        .id(PASSWORD_ID)
        .secure(true)
        .size(15.0)
        .padding(Padding {
            left: 20.0,
            right: 8.0,
            top: 0.0,
            bottom: 0.0,
        })
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: theme::muted(),
            placeholder: PLACEHOLDER,
            value: theme::text(),
            selection: Color::from_rgba8(0x8B, 0x5C, 0xF6, 0.4),
        });
    if !lock.checking {
        input = input
            .on_input(Message::LockPassword)
            .on_submit(Message::LockSubmit);
    }
    let submit = pressable(container(icon(Icon::ArrowRight, 16.0, Color::WHITE)).center(36.0))
        .width(36.0)
        .height(36.0)
        .style(|status| {
            Appearance::filled(
                if status.hovered {
                    Color::from_rgb8(0x9A, 0x70, 0xF8)
                } else {
                    VIOLET
                },
                8.0,
            )
        });
    let submit = if lock.checking {
        submit
    } else {
        submit.on_press(Message::LockSubmit)
    };
    container(row![input, submit].align_y(Alignment::Center).padding(Padding {
        right: 7.0,
        ..Padding::ZERO
    }))
    .width(FIELD.width)
    .height(FIELD.height)
    .align_y(Vertical::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(FIELD_FILL)),
        border: Border {
            color: FIELD_EDGE,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn corner_button<'a>(mark: Icon, press: Option<Message>) -> Element<'a, Message> {
    let button = pressable(container(icon(mark, 18.0, BRIGHT)).center(44.0))
        .width(44.0)
        .height(44.0)
        .style(|status| {
            Appearance::filled(
                if status.hovered {
                    Color::from_rgba8(0x1C, 0x19, 0x3A, 0.95)
                } else {
                    BUTTON_FILL
                },
                12.0,
            )
        });
    match press {
        Some(message) => button.on_press(message).into(),
        None => button.into(),
    }
}

/// The lock screen on a surface of `screen`.
pub fn view<'a>(lock: &Lock, backdrop: &'a Backdrop, screen: Size) -> Element<'a, Message> {
    let mut layers: Stack<'a, Message> = Stack::new().width(Length::Fill).height(Length::Fill);
    // The wallpaper itself (the desktop's items are not shown), veiled more on the left.
    layers = layers.push(match backdrop {
        Backdrop::Image(handle) => Element::from(
            image(handle.clone())
                .content_fit(ContentFit::Cover)
                .filter_method(image::FilterMethod::Linear)
                .width(Length::Fill)
                .height(Length::Fill),
        ),
        Backdrop::Color(color) => {
            let color = *color;
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    ..container::Style::default()
                })
                .into()
        }
    });
    let veil = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
        .add_stop(0.0, Color { a: 0.88, ..VEIL })
        .add_stop(0.2, Color { a: 0.63, ..VEIL })
        .add_stop(0.5, Color { a: 0.40, ..VEIL })
        .add_stop(0.75, Color { a: 0.23, ..VEIL })
        .add_stop(1.0, Color { a: 0.12, ..VEIL });
    // A press anywhere else gives the password field the keyboard back.
    layers = layers.push(
        iced::widget::mouse_area(container(space()).width(Length::Fill).height(Length::Fill).style(
            move |_| container::Style {
                background: Some(Background::Gradient(veil.into())),
                ..container::Style::default()
            },
        ))
        .on_press(Message::LockFocus),
    );
    // The time and the date.
    layers = layers.push(at(
        column![
            label(lock.time.clone(), CLOCK)
                .color(theme::text())
                .wrapping(Wrapping::None),
            container(
                label(lock.date.clone(), typography::BODY.size(24.0, 30.0))
                    .color(theme::body())
                    .wrapping(Wrapping::None)
            )
            .padding(Padding {
                left: 5.0,
                ..Padding::ZERO
            }),
        ]
        .spacing(3.5),
        Point::new(LEFT + 1.0, 119.5),
    ));
    // What came while the session was locked. The layer is there when nothing came too,
    // so that the password field keeps its place among the widgets (and its keyboard).
    let mut cards: Column<'a, Message> = column![].spacing(10.0);
    if !lock.away.is_empty() {
        cards = cards.push(label("While you were away", typography::OVERLINE).color(theme::muted()));
        for away in &lock.away {
            cards = cards.push(away_card(away));
        }
    }
    layers = layers.push(at(cards, Point::new(LEFT, 419.0)));
    // The user and the password.
    let mut sign_in: Column<'a, Message> = column![
        avatar(lock),
        container(
            label(lock.user.clone(), typography::LABEL_STRONG.size(22.0, 28.0))
                .color(theme::text())
                .wrapping(Wrapping::None)
        )
        .padding(Padding {
            top: 10.0,
            bottom: 14.0,
            ..Padding::ZERO
        }),
        password_field(lock),
    ]
    .align_x(Alignment::Center);
    // What the check said (a wrong password, a security key to touch), under the field.
    if let Some((words, failed)) = &lock.said {
        sign_in = sign_in.push(
            container(
                label(words.clone(), typography::SMALL)
                    .color(if *failed { DANGER } else { theme::body() })
                    .wrapping(Wrapping::None),
            )
            .padding(Padding {
                top: 10.0,
                ..Padding::ZERO
            }),
        );
    }
    let link = pressable(
        container(
            label("Use security key instead", typography::BODY.size(14.0, 20.0))
                .color(theme::body())
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([2.0, 6.0])),
    )
    .style(|status| {
        if status.hovered {
            Appearance::filled(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.06), 6.0)
        } else {
            Appearance::clear(6.0)
        }
    });
    let link = if lock.checking {
        link
    } else {
        link.on_press(Message::LockKey)
    };
    sign_in = sign_in.push(container(link).padding(Padding {
        top: if lock.said.is_some() { 8.0 } else { 22.0 },
        ..Padding::ZERO
    }));
    layers = layers.push(
        container(sign_in)
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .padding(Padding {
                top: 536.0,
                ..Padding::ZERO
            }),
    );
    // Wi-Fi, accessibility, power.
    layers = layers.push(at(
        row![
            corner_button(Icon::Wifi, Some(Message::LockWifi)),
            // No accessibility settings are built yet: the button does nothing.
            corner_button(Icon::Accessibility, None),
            corner_button(Icon::Power, Some(Message::LockPower)),
        ]
        .spacing(6.0),
        Point::new(
            screen.width - 24.0 - 3.0 * 44.0 - 12.0,
            screen.height - 24.0 - 44.0,
        ),
    ));
    layers.into()
}
