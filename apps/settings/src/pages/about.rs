//! Settings > About AmityOS (design screenshot 38): what this computer is, its name,
//! and the licences of what AmityOS is built from.

use amity_ui::{
    controls::{button, dot, ButtonKind, ButtonSize},
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    rows::field_style,
    surfaces::{avatar, card, panel},
    text::{font, label, tracked},
    theme,
    tokens::{radius, text as ink, typography, TypeStyle},
};
use iced::{
    alignment::Vertical,
    mouse,
    widget::{canvas, column, container, row, space, text_input},
    Alignment, Element, Length, Padding, Point, Rectangle, Renderer, Task, Theme,
};

use crate::system::{self, Facts};

/// The licences of the components AmityOS is built from, as kept in the repository.
const LICENSES: &str = include_str!("../../../../docs/licensing.md");

#[derive(Clone, Debug)]
pub struct Model {
    facts: Facts,
    /// The update channel, shown after the version.
    channel: String,
    /// The Amity Cloud account: (user, plan), when signed in.
    account: Option<(String, String)>,
    cloud: super::CloudState,
    /// The name being typed while the device name is edited.
    editing: Option<String>,
    error: Option<String>,
    copied: bool,
    showing_licenses: bool,
    /// Whether changes reach the system: not in a design fixture.
    live: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    EditName,
    NameChanged(String),
    ApplyName,
    CopyInfo,
    ShowLicenses(bool),
    ManageAccount,
}

impl Model {
    pub fn load(fixture: Option<&str>) -> Model {
        if fixture == Some("38") {
            return Model {
                facts: Facts {
                    os_version: "[VERSION]".into(),
                    device_name: "amity-studio".into(),
                    processor: "[PROCESSOR]".into(),
                    cores: 16,
                    memory_bytes: 32 << 30,
                    storage_bytes: 1_000_000_000_000,
                    storage_free_bytes: 412_000_000_000,
                    graphics: "[GRAPHICS]".into(),
                    // The reference names a kernel that does not exist; AmityOS runs Linux.
                    kernel: "Linux [VERSION]".into(),
                },
                channel: "Stable".into(),
                account: Some(("Amity User".into(), "[PLAN]".into())),
                cloud: super::CloudState::Connected,
                editing: None,
                error: None,
                copied: false,
                showing_licenses: false,
                live: false,
            };
        }
        let cloud = amityd::provider().status();
        Model {
            facts: system::facts(),
            channel: "Stable".into(),
            // Amity Cloud does not exist yet: this is what its stand-in reports.
            cloud: super::CloudState::of(&cloud),
            account: cloud.account.map(|account| (account.user, account.plan)),
            editing: None,
            error: None,
            copied: false,
            showing_licenses: false,
            live: true,
        }
    }

    /// The facts as plain text, for a support request.
    fn summary(&self) -> String {
        let facts = &self.facts;
        format!(
            "AmityOS {} ({} channel)\nDevice name: {}\nProcessor: {} · {} cores\nMemory: {}\nStorage: {} · {} free\nGraphics: {}\nKernel: {}\n",
            facts.os_version,
            self.channel,
            facts.device_name,
            facts.processor,
            facts.cores,
            system::memory_label(facts.memory_bytes),
            system::storage_label(facts.storage_bytes),
            system::storage_label(facts.storage_free_bytes),
            facts.graphics,
            facts.kernel,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.copied = false;
        match message {
            Message::EditName => {
                self.error = None;
                self.editing = Some(self.facts.device_name.clone());
                return iced::widget::operation::focus(NAME_FIELD);
            }
            Message::NameChanged(name) => self.editing = Some(name),
            Message::ApplyName => {
                let Some(name) = self.editing.take() else {
                    return Task::none();
                };
                let name = name.trim().to_owned();
                if name == self.facts.device_name {
                    return Task::none();
                }
                let result = if self.live {
                    system::set_device_name(&name)
                } else {
                    Ok(())
                };
                match result {
                    Ok(()) => {
                        self.facts.device_name = name;
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Message::CopyInfo => {
                self.copied = true;
                return iced::clipboard::write(self.summary());
            }
            Message::ShowLicenses(show) => self.showing_licenses = show,
            // Needs the Amity Cloud service, which is not connected yet.
            Message::ManageAccount => {}
        }
        Task::none()
    }
}

const NAME_FIELD: &str = "device-name";

/// A dashed line under the device name: it can be edited.
struct Dashed;

impl<Message> canvas::Program<Message> for Dashed {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.stroke(
            &canvas::Path::line(Point::new(0.0, 0.5), Point::new(bounds.width, 0.5)),
            canvas::Stroke {
                width: 1.0,
                style: canvas::Style::Solid(theme::tinted(ink::MUTED, 55)),
                line_dash: canvas::LineDash {
                    segments: &[3.0, 2.0],
                    offset: 0,
                },
                ..canvas::Stroke::default()
            },
        );
        vec![frame.into_geometry()]
    }
}

/// A value of a tile: one line; what does not fit is cut off at the tile's edge.
fn value<'a>(text: impl Into<String>) -> amity_ui::text::Label<'a> {
    label(text, typography::LABEL_STRONG.size(15.0, 22.0))
        .color(theme::text())
        .wrapping(iced::widget::text::Wrapping::None)
}

/// A tile with a caption and a value. `right` is the inset at the right edge.
fn fact<'a>(
    caption: &str,
    content: impl Into<Element<'a, Message>>,
    height: f32,
    right: f32,
) -> Element<'a, Message> {
    card(column![
        label(caption, typography::CAPTION.weight(400).size(12.0, 18.0)).color(theme::muted()),
        space().height(3.5),
        content.into(),
    ])
    .width(Length::Fill)
    .height(height)
    .clip(true)
    .padding(Padding {
        top: 13.5,
        right,
        bottom: 0.0,
        left: 17.0,
    })
    .into()
}

fn device_name<'a>(model: &'a Model) -> Element<'a, Message> {
    let name: Element<'a, Message> = match &model.editing {
        Some(typed) => text_input("", typed)
            .id(NAME_FIELD)
            .on_input(Message::NameChanged)
            .on_submit(Message::ApplyName)
            .size(15)
            .font(font(typography::LABEL_STRONG))
            .padding(Padding::from([1.0, 4.0]))
            .style(|_, status| text_input::Style {
                border: iced::Border {
                    radius: radius::KEY.into(),
                    ..field_style(status).border
                },
                ..field_style(status)
            })
            .into(),
        None => column![
            value(model.facts.device_name.clone()).nudge(1.2),
            space().height(2.5),
            canvas(Dashed).width(Length::Fill).height(1),
        ]
        .into(),
    };
    let pencil = pressable(icon(Icon::Edit2, 11.0, theme::accent_soft()))
        .width(20)
        .height(26)
        .center()
        .on_press(if model.editing.is_some() {
            Message::ApplyName
        } else {
            Message::EditName
        })
        .style(|status| {
            if status.hovered {
                Appearance::filled(theme::hover_fill(), radius::KEY)
            } else {
                Appearance::clear(radius::KEY)
            }
        });
    row![container(name).width(Length::Fill), space().width(6.5), pencil]
        .align_y(Alignment::Start)
        .into()
}

fn account<'a>(model: &'a Model) -> Element<'a, Message> {
    let (state_color, state_text) = model.cloud.colors();
    let state = model.cloud.label();
    let (detail, initial) = match (&model.account, model.cloud) {
        (Some((user, plan)), super::CloudState::Connected) => (
            format!("Signed in as {user} · Plan: {plan}"),
            user.chars().next().unwrap_or('A'),
        ),
        (_, cloud) => (cloud.explanation().to_owned(), 'A'),
    };
    let heading = row![
        label("Amity Cloud account", typography::LABEL_STRONG.size(15.0, 20.0))
            .color(theme::text())
            .nudge(1.2),
        space().width(10),
        column![space().height(2.4), dot(state_color, 7.0)],
        space().width(6),
        label(state, typography::CAPTION).color(state_text).nudge(1.2),
    ]
    .align_y(Alignment::Center);
    container(
        row![
            avatar(initial, 48.0),
            space().width(14.5),
            column![
                heading,
                label(detail, typography::SMALL.size(13.0, 19.5)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            // There is an account to manage only when somebody is signed in.
            super::outlined("Manage account", 36.0)
                .on_press_maybe(model.account.is_some().then_some(Message::ManageAccount)),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(78)
    .padding(Padding {
        left: 17.0,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .style(|_| panel(theme::raised(), theme::accent_card_border(), radius::CARD))
    .into()
}

fn licenses<'a>() -> Element<'a, Message> {
    column![
        row![
            button("Back", ButtonKind::Secondary, ButtonSize::Default).on_press(Message::ShowLicenses(false)),
            space().width(16),
            crate::page_title("Licenses"),
        ]
        .align_y(Alignment::Center),
        space().height(20),
        card(amity_ui::scroll::scroll(
            container(label(LICENSES, typography::CODE.size(12.0, 18.0)).color(theme::body())).padding(18)
        ))
        .width(Length::Fill)
        .height(560),
    ]
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    if model.showing_licenses {
        return licenses();
    }
    let facts = &model.facts;
    let header = row![
        space().width(5),
        column![space().height(13.5), emblem(93.0)],
        space().width(29.5),
        column![
            space().height(22),
            tracked(
                "AmityOS",
                TypeStyle {
                    letter_spacing: 0.005,
                    ..typography::DISPLAY_XL
                }
            )
            .color(theme::text()),
            space().height(4),
            // Words of two fonts on one line: the spaces between them are set by hand.
            row![
                label("Version", typography::BODY.size(15.0, 22.0)).color(theme::body()),
                space().width(4.2),
                label(facts.os_version.clone(), typography::CODE.size(15.0, 22.0)).color(theme::body()),
                space().width(4.2),
                label(
                    format!("· {} channel", model.channel),
                    typography::BODY.size(15.0, 22.0)
                )
                .color(theme::body()),
            ]
            .align_y(Alignment::End),
        ],
    ]
    .height(138);

    let first = row![
        fact("Device name", device_name(model), 75.0, 13.5),
        fact(
            "Processor",
            value(format!("{} · {} cores", facts.processor, facts.cores)),
            75.0,
            17.0
        ),
        fact(
            "Memory",
            value(system::memory_label(facts.memory_bytes)),
            75.0,
            17.0
        ),
    ]
    .spacing(12);
    let second = row![
        fact(
            "Storage",
            value(format!(
                "{} · {} free",
                system::storage_label(facts.storage_bytes),
                system::storage_label(facts.storage_free_bytes)
            )),
            70.0,
            17.0
        ),
        fact("Graphics", value(facts.graphics.clone()), 70.0, 17.0),
        fact("Kernel", value(facts.kernel.clone()), 70.0, 17.0),
    ]
    .spacing(12);

    let copy_label = if model.copied {
        "Copied"
    } else {
        "Copy system info"
    };
    let link = |text: &'static str| {
        amity_ui::controls::button_with(
            label(text, typography::BUTTON.weight(400))
                .color(theme::accent_soft())
                .nudge(1.2),
            ButtonKind::Secondary,
            ButtonSize::Default,
        )
    };
    let actions = row![
        amity_ui::controls::button_with(
            row![
                space().width(1.5),
                icon(Icon::Copy, 13.0, theme::accent_soft()),
                space().width(7.5),
                label(copy_label, typography::BUTTON.weight(400)).color(theme::text()),
            ]
            .align_y(Alignment::Center),
            ButtonKind::Secondary,
            ButtonSize::Default,
        )
        .on_press(Message::CopyInfo),
        // Reporting needs the diagnostics service, which does not exist yet.
        link("Report a problem"),
        link("Licenses").on_press(Message::ShowLicenses(true)),
    ]
    .spacing(10);

    let mut page = column![header, first, space().height(12), second];
    if let Some(error) = &model.error {
        page = page
            .push(space().height(8))
            .push(label(error.clone(), typography::SMALL).color(theme::danger()));
    }
    page = page
        .push(space().height(26))
        .push(account(model))
        .push(space().height(26))
        .push(actions);
    // This page is set in by 8 px on both sides.
    container(page)
        .padding(Padding {
            left: 8.0,
            right: 8.0,
            ..Padding::ZERO
        })
        .into()
}
