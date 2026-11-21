//! The AmityOS design language sheet (design screenshot 04), drawn with the tokens and
//! components of `amity-ui`. What this window shows is what the shell and the
//! applications are built from, so a change to the design system is visible here first.
//!
//! `--bare` shows the sheet alone, without a window frame, filling the screen; the design
//! verification captures it that way.

use amity_ui::{
    controls::{button, dot, ringed_dot, ButtonKind, ButtonSize},
    icon::emblem,
    pressable::draw_focus_ring,
    surfaces::{flat_card, separator},
    text::{label, tracked},
    theme,
    tokens::{accent, radius, state, text as ink, typography, Color as Token, TypeStyle},
};
use iced::{
    alignment::Vertical,
    widget::{column, container, pin, row, scrollable, space, stack, Column, Container},
    window, Alignment, Background, Border, Element, Length, Padding, Size, Task,
};

fn main() -> iced::Result {
    let bare = std::env::args().any(|argument| argument == "--bare");
    let mut application = iced::application(|| ((), Task::none()), update, view)
        .title("AmityOS design language")
        .theme(|_: &()| iced::Theme::Dark)
        .default_font(amity_ui::text::font(typography::BODY))
        .window(window::Settings {
            size: Size::new(SHEET_WIDTH, 900.0),
            fullscreen: bare,
            decorations: !bare,
            ..window::Settings::default()
        });
    for font in amity_ui::FONTS {
        application = application.font(font);
    }
    application.run()
}

#[derive(Clone, Debug)]
enum Message {
    Pressed,
}

fn update(_state: &mut (), _message: Message) -> Task<Message> {
    Task::none()
}

// The sheet is a fixed page; every section sits where the reference has it.
const SHEET_WIDTH: f32 = 1440.0;
const SHEET_HEIGHT: f32 = 1180.0;
const LEFT: f32 = 72.0;
const RIGHT: f32 = 740.0;
const COLUMN: f32 = 628.0;
const FULL: f32 = 1296.0;

/// The sheet's section label: 14 px and tighter than the 13 px label of the screens.
fn section<'a>(title: &str) -> Element<'a, Message> {
    let style = TypeStyle {
        letter_spacing: 0.028,
        ..typography::OVERLINE.size(14.0, 16.0)
    };
    tracked(title, style).color(theme::muted()).into()
}

fn mono<'a>(content: &str, size: f32) -> amity_ui::text::Label<'a> {
    label(content, typography::CODE.size(size, 16.0)).color(theme::muted())
}

fn swatch<'a>(
    name: &str,
    value: &str,
    fill: iced::Color,
    bordered: bool,
    height: f32,
) -> Column<'a, Message> {
    let tile = container("")
        .width(Length::Fill)
        .height(height)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: if bordered {
                    theme::over(theme::tinted(ink::TEXT, 11), fill)
                } else {
                    iced::Color::TRANSPARENT
                },
                width: if bordered { 1.0 } else { 0.0 },
                radius: 10.0.into(),
            },
            ..container::Style::default()
        });
    column![
        tile,
        space().height(5),
        label(name, typography::LABEL.size(13.0, 18.0)).color(theme::text()),
        space().height(4),
        mono(value, 12.0),
    ]
    .width(Length::Fill)
}

fn text_chip<'a>(name: &str, value: &str, color: Token) -> Container<'a, Message> {
    container(
        row![
            label("Aa", typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::color(color)),
            mono(&format!("{name} · {value}"), 12.0),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(39)
    .padding(Padding::from([0.0, 12.0]))
    .align_y(Vertical::Center)
    .style(|_| container::Style {
        background: Some(Background::Color(theme::raised())),
        border: iced::border::rounded(10.0),
        ..container::Style::default()
    })
}

fn color_section<'a>() -> Column<'a, Message> {
    // Glass as the sheet shows it: the tint over the sheet's own backdrop.
    let glass_sample = theme::color(Token::rgb(0x130F2C));
    column![
        section("Color"),
        space().height(16),
        row![
            swatch("Ground", "#07071A", theme::ground(), true, 66.0),
            swatch("Surface", "#0E0D22", theme::surface(), true, 66.0),
            swatch("Raised", "#131230", theme::raised(), true, 66.0),
            swatch("Glass", "#0E0C22 · 74%", glass_sample, true, 66.0),
        ]
        .spacing(10),
        space().height(11),
        row![
            swatch(
                "Violet · primary",
                "#8B5CF6",
                theme::color(accent::VIOLET),
                false,
                64.0
            ),
            swatch(
                "Violet · soft",
                "#C4B5FD",
                theme::color(accent::VIOLET_SOFT),
                false,
                64.0
            ),
            swatch("Blue", "#60A5FA", theme::color(accent::BLUE), false, 64.0),
            swatch("Orchid", "#F0ABFC", theme::color(accent::ORCHID), false, 64.0),
        ]
        .spacing(10),
        space().height(23),
        row![
            text_chip("Text", "#F4F2FF", ink::TEXT),
            text_chip("Body", "#C9C6E4", ink::BODY),
            text_chip("Muted", "#A9A6C8", ink::MUTED),
        ]
        .spacing(10),
    ]
    .width(COLUMN)
}

/// One row of the type table: a sample on the left and its specification on the right,
/// `spec_top` below the row's top so that both sit on the same baseline.
fn type_row<'a>(
    sample: amity_ui::text::Label<'a>,
    spec: &str,
    height: f32,
    spec_top: f32,
) -> Container<'a, Message> {
    container(row![
        container(sample).height(Length::Fill).align_y(Vertical::Center),
        space().width(Length::Fill),
        column![space().height(spec_top), mono(spec, 12.0)],
    ])
    .height(height)
    .padding(Padding::from([0.0, 20.0]))
}

fn type_section<'a>() -> Column<'a, Message> {
    let table = flat_card(column![
        type_row(
            label("Display", typography::DISPLAY).color(theme::text()),
            "Space Grotesk 600 · 32/40",
            72.0,
            35.2,
        ),
        separator(),
        type_row(
            label("Window title", typography::HEADING).color(theme::text()),
            "Inter 600 · 20/28",
            56.0,
            23.2,
        ),
        separator(),
        type_row(
            label("Body and controls", typography::BODY).color(theme::body()),
            "Inter 400/500 · 14/22",
            50.0,
            18.2,
        ),
        separator(),
        type_row(
            label("Caption and meta", typography::CAPTION).color(theme::muted()),
            "Inter 500 · 12/16",
            48.0,
            16.2,
        ),
        separator(),
        type_row(
            label("const amity = await boot()", typography::CODE).color(theme::accent_soft()),
            "JetBrains Mono · 13/22",
            49.0,
            17.2,
        ),
    ])
    .width(COLUMN);
    column![section("Type"), space().height(16), table].width(COLUMN)
}

fn state_card<'a>(marker: Element<'a, Message>, title: &str, detail: &str) -> Container<'a, Message> {
    container(
        row![
            container(marker)
                .width(18)
                .align_x(iced::alignment::Horizontal::Center),
            column![
                label(title, typography::LABEL_STRONG.size(14.0, 19.0)).color(theme::text()),
                label(detail, typography::CAPTION.weight(400).size(12.0, 18.0)).color(theme::muted()),
            ],
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(64)
    .padding(Padding::from([0.0, 11.0]))
    .align_y(Vertical::Center)
    .style(|_| amity_ui::surfaces::panel(theme::surface(), theme::hairline(), 12.0))
}

fn states_section<'a>() -> Column<'a, Message> {
    column![
        section("Amity agent states"),
        space().height(17),
        label(
            "Amity is a system service. Its state always shows in the taskbar tray, so you know what it is \
             doing without opening anything.",
            typography::BODY.size(14.0, 21.0),
        )
        .color(theme::body())
        .width(620),
        space().height(15),
        row![
            state_card(
                dot(theme::success(), 10.0).into(),
                "Ready",
                "Connected to Amity Cloud, idle"
            ),
            state_card(
                ringed_dot(theme::color(state::WORKING), 10.0).into(),
                "Working",
                "Reading, editing, running"
            ),
        ]
        .spacing(10),
        space().height(10),
        row![
            state_card(
                dot(theme::warning(), 10.0).into(),
                "Waiting on you",
                "Needs approval to act"
            ),
            state_card(
                dot(theme::danger(), 10.0).into(),
                "Stopped",
                "Error or no connection"
            ),
        ]
        .spacing(10),
    ]
    .width(COLUMN)
}

fn shape<'a>(corner: f32, caption: &str) -> Column<'a, Message> {
    let tile = container("")
        .width(Length::Fill)
        .height(74)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::raised())),
            border: Border {
                color: theme::over(theme::tinted(ink::TEXT, 11), theme::raised()),
                width: 1.0,
                radius: corner.into(),
            },
            ..container::Style::default()
        });
    column![
        tile,
        space().height(6.5),
        label(caption, typography::CAPTION.weight(400).size(12.0, 18.0)).color(theme::muted()),
    ]
    .width(Length::Fill)
}

fn sample_button<'a>(text: &str, kind: ButtonKind) -> Element<'a, Message> {
    button(text, kind, ButtonSize::Default)
        .on_press(Message::Pressed)
        .into()
}

/// A secondary button that always shows the focus ring, as the sheet's sample does.
fn focus_sample<'a>() -> Element<'a, Message> {
    stack![
        sample_button("Focus ring", ButtonKind::Secondary),
        Element::new(Ring)
    ]
    .into()
}

/// Draws the focus ring around the element it is stacked on.
struct Ring;

impl<Message> iced::advanced::Widget<Message, iced::Theme, iced::Renderer> for Ring {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut iced::advanced::widget::Tree,
        _renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        iced::advanced::layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        _cursor: iced::mouse::Cursor,
        _viewport: &iced::Rectangle,
    ) {
        draw_focus_ring(renderer, layout.bounds(), radius::CONTROL.into());
    }
}

fn shape_section<'a>() -> Column<'a, Message> {
    column![
        section("Shape and depth"),
        space().height(16),
        row![
            shape(radius::KEY, "6 · keys, tags"),
            shape(radius::CONTROL, "9 · buttons"),
            shape(radius::CARD, "14 · windows"),
            shape(radius::TASKBAR, "20 · taskbar"),
            shape(radius::LAUNCHER, "24 · launcher"),
        ]
        .spacing(12),
        space().height(20.5),
        row![
            // The outlined samples are 2 px taller; the filled ones sit on the same top.
            sample_button("Primary", ButtonKind::Primary),
            sample_button("Secondary", ButtonKind::Secondary),
            sample_button("Quiet", ButtonKind::Quiet),
            focus_sample(),
        ]
        .spacing(10)
        .align_y(Alignment::Start),
    ]
    .width(COLUMN)
}

fn principle<'a>(title: &str, body: &str) -> Container<'a, Message> {
    flat_card(
        column![
            label(title, typography::POPUP_TITLE.size(18.0, 24.0)).color(theme::text()),
            space().height(7.5),
            label(body, typography::BODY.size(14.0, 21.5)).color(theme::body()),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(137)
    .padding(Padding {
        top: 20.5,
        right: 20.0,
        bottom: 12.0,
        left: 21.0,
    })
}

fn principles_section<'a>() -> Column<'a, Message> {
    column![
        section("Principles"),
        space().height(16),
        row![
            principle(
                "Amity is the OS, not an app",
                "One prompt in the taskbar and launcher reaches files, terminals, windows and settings."
            ),
            principle(
                "Ask before acting",
                "Commands, commits and installs show the exact action and wait for approval."
            ),
            principle(
                "A workspace per project",
                "Each workspace keeps its windows, terminal, branch and Amity context together."
            ),
            principle(
                "Keyboard first",
                "Super + Space opens Amity. Every surface shows its shortcuts."
            ),
        ]
        .spacing(14),
    ]
    .width(FULL)
}

fn title_block<'a>() -> Column<'a, Message> {
    column![
        tracked("AmityOS shell", typography::DISPLAY_XL).color(theme::text()),
        space().height(3),
        label(
            "Design language for the desktop, launcher, windows and the Amity agent",
            typography::BODY.size(16.0, 24.0),
        )
        .color(theme::muted()),
    ]
}

fn view(_state: &()) -> Element<'_, Message> {
    let version =
        container(label("v1 · dark theme", typography::CODE.size(13.0, 22.0)).color(theme::muted()))
            .width(FULL)
            .align_x(iced::alignment::Horizontal::Right);

    let sheet = stack![
        space().width(SHEET_WIDTH).height(SHEET_HEIGHT),
        pin(emblem(64.0)).x(76).y(68),
        pin(title_block()).x(164).y(62),
        pin(version).x(LEFT).y(117),
        pin(color_section()).x(LEFT).y(184),
        pin(type_section()).x(RIGHT).y(184),
        pin(states_section()).x(LEFT).y(553),
        pin(shape_section()).x(RIGHT).y(553),
        pin(principles_section()).x(LEFT).y(829),
    ];

    container(scrollable(container(sheet).center_x(Length::Fill)))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::sunken())),
            text_color: Some(theme::text()),
            ..container::Style::default()
        })
        .into()
}
