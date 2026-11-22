//! The capture tool (design screenshot 26), on a surface that covers the screen: the
//! region veiled around, its outline, corners and size; the tool bar at the bottom; and the
//! card of the last capture at the top right, which also stands alone after a capture.
//! Measured on screenshot 26 (`.cache/tmp/specs/26.md`).

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{
        column, container, image, mouse_area, opaque, row, space, stack, text::Wrapping, Column, Stack,
    },
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Point, Rectangle, Size,
};

use crate::{
    app::Message,
    capture::{corners, timer_words, Mode},
};

const VEIL: Color = Color::from_rgba8(0x05, 0x03, 0x12, 0.6);
const OUTLINE: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const VIOLET: Color = Color::from_rgb8(0x8B, 0x5C, 0xF6);
const PANEL_FILL: Color = Color::from_rgba8(0x0D, 0x0B, 0x21, 0.93);
const PANEL_EDGE: Color = Color::from_rgb8(0x2A, 0x28, 0x3C);
const ACTIVE_FILL: Color = Color::from_rgb8(0x33, 0x23, 0x61);
const BUTTON_EDGE: Color = Color::from_rgb8(0x33, 0x32, 0x45);
const DANGER: Color = Color::from_rgb8(0xF8, 0x71, 0x71);
const BRIGHT: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);

/// The tool bar: its size, how far above the screen's bottom, and its corners.
pub const BAR: Size = Size::new(1073.0, 60.0);
const BAR_BELOW: f32 = 40.0;
const BAR_CORNER: f32 = 17.0;
/// The card of the last capture.
pub const CARD: Size = Size::new(300.0, 254.0);
const CARD_MARGIN: f32 = 24.0;
const HANDLE: f32 = 14.0;

/// The card of the last capture.
#[derive(Clone, Debug)]
pub struct Card {
    pub title: &'static str,
    /// The file, as the user reads it.
    pub path: String,
    pub picture: Option<image::Handle>,
    /// A picture can be annotated; a recording is opened.
    pub recording: bool,
}

/// The tool as it is open.
#[derive(Clone, Debug)]
pub struct Tool {
    pub mode: Mode,
    pub region: Rectangle,
    /// A window under the pointer in the window mode, and where it is.
    pub window: Option<(u64, Rectangle)>,
    pub timer: u8,
    pub folder: String,
    /// The folders offered, open above "Save to".
    pub folders_open: bool,
}

/// Where the tool bar stands on a screen of `screen`.
pub fn bar_place(screen: Size) -> Point {
    Point::new(
        ((screen.width - BAR.width) / 2.0).floor(),
        screen.height - BAR_BELOW - BAR.height,
    )
}

/// Where the card stands on a screen of `screen`.
pub fn card_place(screen: Size) -> Point {
    Point::new(screen.width - CARD_MARGIN - CARD.width, CARD_MARGIN)
}

/// Something placed at `at` in the surface.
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

fn filled<'a>(size: Size, color: Color) -> Element<'a, Message> {
    container(space())
        .width(size.width.max(0.0))
        .height(size.height.max(0.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .into()
}

/// The screen veiled around `region`.
fn veil<'a>(region: Rectangle, screen: Size) -> Vec<Element<'a, Message>> {
    let right = region.x + region.width;
    let bottom = region.y + region.height;
    vec![
        at(filled(Size::new(screen.width, region.y), VEIL), Point::ORIGIN),
        at(
            filled(Size::new(screen.width, screen.height - bottom), VEIL),
            Point::new(0.0, bottom),
        ),
        at(
            filled(Size::new(region.x, region.height), VEIL),
            Point::new(0.0, region.y),
        ),
        at(
            filled(Size::new(screen.width - right, region.height), VEIL),
            Point::new(right, region.y),
        ),
    ]
}

/// The region's outline, corners and size.
fn region_marks<'a>(region: Rectangle, size_words: String) -> Vec<Element<'a, Message>> {
    let mut marks = vec![at(
        container(space())
            .width(region.width)
            .height(region.height)
            .style(|_| container::Style {
                border: Border {
                    color: OUTLINE,
                    width: 2.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            }),
        Point::new(region.x, region.y),
    )];
    let inward = [(3.0, 3.0), (-3.0, 3.0), (-3.0, -3.0), (3.0, -3.0)];
    for (corner, (dx, dy)) in corners(region).into_iter().zip(inward) {
        let centre = Point::new(corner.x + dx, corner.y + dy);
        marks.push(at(
            container(space())
                .width(HANDLE)
                .height(HANDLE)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::WHITE)),
                    border: Border {
                        color: VIOLET,
                        width: 2.0,
                        radius: 2.5.into(),
                    },
                    ..container::Style::default()
                }),
            Point::new(centre.x - HANDLE / 2.0, centre.y - HANDLE / 2.0),
        ));
    }
    // The size above the region, or inside it when there is no room above.
    let tag_top = if region.y >= 32.0 {
        region.y - 6.0 - 26.0
    } else {
        region.y + 8.0
    };
    marks.push(at(
        container(
            label(size_words, typography::CODE.size(12.0, 16.0))
                .color(Color::WHITE)
                .wrapping(Wrapping::None),
        )
        .height(26.0)
        .padding(Padding::from([0.0, 9.0]))
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(VIOLET)),
            border: border::rounded(6.0),
            ..container::Style::default()
        }),
        Point::new(region.x + 2.0, tag_top),
    ));
    marks
}

/// Two centred lines of a tool bar label.
fn two_lines<'a>(first: String, second: &'static str, color: Color) -> Element<'a, Message> {
    column![
        label(first, typography::BODY.size(13.0, 16.0))
            .color(color)
            .wrapping(Wrapping::None),
        label(second, typography::BODY.size(13.0, 16.0))
            .color(color)
            .wrapping(Wrapping::None),
    ]
    .align_x(Alignment::Center)
    .into()
}

/// An item of the tool bar: `content` from `inset` inside a box `width` by 44.
fn item<'a>(
    content: Element<'a, Message>,
    inset: f32,
    width: f32,
    lit: bool,
    press: Message,
) -> Element<'a, Message> {
    pressable(container(content).padding(Padding {
        left: inset,
        ..Padding::ZERO
    }))
    .width(width)
    .height(44.0)
    .on_press(press)
    .style(move |status| {
        if lit {
            Appearance::filled(ACTIVE_FILL, 10.0)
        } else if status.hovered {
            Appearance::filled(theme::hover_fill(), 10.5)
        } else {
            Appearance::clear(10.5)
        }
    })
    .into()
}

/// A mark with a red dot: recording.
fn recording_mark<'a>(region: bool) -> Element<'a, Message> {
    let dot = container(space())
        .width(4.0)
        .height(4.0)
        .style(|_| container::Style {
            background: Some(Background::Color(DANGER)),
            border: border::rounded(2.0),
            ..container::Style::default()
        });
    let ring: Element<'a, Message> = if region {
        icon(Icon::Region, 10.0, theme::body()).into()
    } else {
        icon(Icon::Circle, 11.0, theme::body()).into()
    };
    stack![
        container(ring).width(11.0).height(11.0).center(11.0),
        container(dot).width(11.0).height(11.0).center(11.0),
    ]
    .into()
}

fn divider<'a>() -> Element<'a, Message> {
    filled(Size::new(1.0, 28.0), PANEL_EDGE)
}

/// The tool bar.
fn bar<'a>(tool: &Tool) -> Element<'a, Message> {
    let mut items: Stack<'a, Message> = Stack::new().width(BAR.width).height(BAR.height);
    let body = theme::body();
    let mode_item = |mode: Mode, mark: Icon, size: f32, words: Element<'a, Message>, gap: f32| {
        let lit = tool.mode == mode;
        row![icon(mark, size, if lit { BRIGHT } else { body }), words]
            .spacing(gap)
            .align_y(Alignment::Center)
            .height(44.0)
            .into()
    };
    let region_words: Element<'a, Message> = label(
        "Region",
        if tool.mode == Mode::Region {
            typography::LABEL.size(13.0, 16.0)
        } else {
            typography::BODY.size(13.0, 16.0)
        },
    )
    .color(if tool.mode == Mode::Region {
        theme::text()
    } else {
        body
    })
    .into();
    let window_words: Element<'a, Message> = label(
        "Window",
        if tool.mode == Mode::Window {
            typography::LABEL.size(13.0, 16.0)
        } else {
            typography::BODY.size(13.0, 16.0)
        },
    )
    .color(if tool.mode == Mode::Window {
        theme::text()
    } else {
        body
    })
    .into();
    let full_words = two_lines(
        "Full".to_owned(),
        "screen",
        if tool.mode == Mode::FullScreen {
            theme::text()
        } else {
            body
        },
    );
    let (timer_first, timer_second) = timer_words(tool.timer);
    let placed: Vec<(f32, Element<'a, Message>)> = vec![
        (
            9.0,
            item(
                mode_item(Mode::Region, Icon::Region, 16.0, region_words, 9.0),
                13.0,
                93.0,
                tool.mode == Mode::Region,
                Message::CaptureMode(Mode::Region),
            ),
        ),
        (
            102.0,
            item(
                mode_item(Mode::Window, Icon::AppWindow, 16.0, window_words, 9.5),
                17.0,
                106.0,
                tool.mode == Mode::Window,
                Message::CaptureMode(Mode::Window),
            ),
        ),
        (
            208.0,
            item(
                mode_item(Mode::FullScreen, Icon::Maximize, 11.0, full_words, 12.0),
                14.5,
                91.0,
                tool.mode == Mode::FullScreen,
                Message::CaptureMode(Mode::FullScreen),
            ),
        ),
        (
            316.0,
            item(
                row![
                    recording_mark(false),
                    two_lines("Record".to_owned(), "screen", body)
                ]
                .spacing(14.5)
                .align_y(Alignment::Center)
                .height(44.0)
                .into(),
                14.5,
                96.0,
                false,
                Message::CaptureRecord(false),
            ),
        ),
        (
            421.0,
            item(
                row![
                    recording_mark(true),
                    two_lines("Record".to_owned(), "region", body)
                ]
                .spacing(13.5)
                .align_y(Alignment::Center)
                .height(44.0)
                .into(),
                14.5,
                96.0,
                false,
                Message::CaptureRecord(true),
            ),
        ),
        (
            537.0,
            item(
                row![
                    icon(Icon::Clock, 11.5, body),
                    two_lines(timer_first, timer_second, body)
                ]
                .spacing(7.5)
                .align_y(Alignment::Center)
                .height(44.0)
                .into(),
                14.5,
                75.0,
                false,
                Message::CaptureTimer,
            ),
        ),
        (
            621.0,
            item(
                row![
                    two_lines("Save".to_owned(), "to", body),
                    space().width(8.5),
                    label(tool.folder.clone(), typography::CODE.size(13.0, 16.0))
                        .color(BRIGHT)
                        .wrapping(Wrapping::None),
                    space().width(5.5),
                    icon(Icon::ChevronDown, 11.0, body),
                ]
                .align_y(Alignment::Center)
                .height(44.0)
                .into(),
                12.5,
                154.0,
                tool.folders_open,
                Message::CaptureFolders,
            ),
        ),
        (
            793.0,
            item(
                row![emblem(16.5), two_lines("Ask".to_owned(), "Amity", theme::text())]
                    .spacing(8.0)
                    .align_y(Alignment::Center)
                    .height(44.0)
                    .into(),
                13.5,
                84.0,
                false,
                Message::CaptureAskAmity,
            ),
        ),
        (
            883.0,
            pressable(
                container(label("Copy", typography::LABEL.size(13.0, 16.0)).color(theme::text()))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
            )
            .width(58.0)
            .height(44.0)
            .on_press(Message::CaptureCopy)
            .style(|status| Appearance {
                background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                border: Border {
                    color: BUTTON_EDGE,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Appearance::clear(10.0)
            })
            .into(),
        ),
        (
            946.0,
            pressable(
                container(label("Capture", typography::LABEL_STRONG.size(13.0, 16.0)).color(Color::WHITE))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
            )
            .width(82.0)
            .height(44.0)
            .on_press(Message::CaptureTake)
            .style(|status| {
                Appearance::filled(
                    if status.hovered {
                        Color::from_rgb8(0x9A, 0x70, 0xF8)
                    } else {
                        VIOLET
                    },
                    10.0,
                )
            })
            .into(),
        ),
        (
            1032.0,
            pressable(container(icon(Icon::X, 19.0, body)).center(44.0))
                .width(33.0)
                .height(44.0)
                .on_press(Message::CloseCapture)
                .style(|status| {
                    if status.hovered {
                        Appearance::filled(theme::hover_fill(), 10.5)
                    } else {
                        Appearance::clear(10.5)
                    }
                })
                .into(),
        ),
    ];
    for (x, element) in placed {
        items = items.push(at(element, Point::new(x, 8.0)));
    }
    for x in [310.0, 529.0, 785.0] {
        items = items.push(at(divider(), Point::new(x, 16.0)));
    }
    container(items)
        .width(BAR.width)
        .height(BAR.height)
        .style(|_| container::Style {
            background: Some(Background::Color(PANEL_FILL)),
            border: Border {
                color: PANEL_EDGE,
                width: 1.0,
                radius: BAR_CORNER.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The folders offered for saving, above "Save to".
fn folders<'a>(tool: &Tool) -> Element<'a, Message> {
    let mut list: Column<'a, Message> = column![].spacing(2.0);
    for folder in amity_config::Screenshots::FOLDERS {
        let chosen = tool.folder == folder;
        let mut line = row![
            label(folder, typography::CODE.size(13.0, 16.0))
                .color(BRIGHT)
                .wrapping(Wrapping::None),
            space().width(Length::Fill),
        ]
        .align_y(Alignment::Center);
        if chosen {
            line = line.push(icon(Icon::Check, 12.0, theme::text()));
        }
        list = list.push(
            pressable(
                container(line)
                    .padding(Padding::from([0.0, 10.0]))
                    .height(32.0)
                    .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .on_press(Message::CaptureFolder(folder.to_owned()))
            .style(move |status| {
                if status.hovered || chosen {
                    Appearance::filled(theme::hover_fill(), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            }),
        );
    }
    container(list)
        .width(170.0)
        .padding(5.0)
        .style(|_| container::Style {
            background: Some(Background::Color(PANEL_FILL)),
            border: Border {
                color: PANEL_EDGE,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The card of the last capture.
pub fn card<'a>(card: &Card) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match &card.picture {
        Some(handle) => image(handle.clone())
            .content_fit(ContentFit::Cover)
            .filter_method(image::FilterMethod::Linear)
            .border_radius(10.5)
            .width(274.0)
            .height(140.0)
            .into(),
        None => container(icon(Icon::Video, 28.0, theme::body()))
            .width(274.0)
            .height(140.0)
            .center(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0x16, 0x14, 0x2C))),
                border: border::rounded(10.5),
                ..container::Style::default()
            })
            .into(),
    };
    let first_words = if card.recording { "Open" } else { "Annotate" };
    let first = pressable(
        container(label(first_words, typography::LABEL.size(13.0, 16.0)).color(Color::WHITE))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(132.0)
    .height(34.0)
    .on_press(Message::CardOpen)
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
    let share = pressable(
        container(label("Share", typography::LABEL.size(13.0, 16.0)).color(theme::text()))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(134.0)
    .height(34.0)
    .on_press(Message::CardShare)
    .style(|status| Appearance {
        background: status.hovered.then_some(Background::Color(theme::hover_fill())),
        border: Border {
            color: BUTTON_EDGE,
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Appearance::clear(9.0)
    });
    container(
        column![
            picture,
            space().height(9.0),
            label(card.title, typography::LABEL_STRONG)
                .color(theme::text())
                .wrapping(Wrapping::None),
            label(card.path.clone(), typography::CODE.size(12.0, 16.0))
                .color(theme::muted())
                .wrapping(Wrapping::None),
            space().height(10.0),
            row![first, share].spacing(8.0),
        ]
        .width(274.0),
    )
    .width(CARD.width)
    .height(CARD.height)
    .padding(13.0)
    .style(|_| container::Style {
        background: Some(Background::Color(PANEL_FILL)),
        border: Border {
            color: PANEL_EDGE,
            width: 1.0,
            radius: 16.0.into(),
        },
        ..container::Style::default()
    })
    .clip(true)
    .into()
}

/// The tool on a surface of `screen`, with the card of the last capture when there is one.
pub fn view<'a>(tool: &Tool, last: Option<&Card>, size_words: String, screen: Size) -> Element<'a, Message> {
    let mut layers: Stack<'a, Message> = Stack::new().width(Length::Fill).height(Length::Fill);
    let shown = match (tool.mode, tool.window) {
        (Mode::Window, Some((_, place))) => Some(place),
        (Mode::Window, None) => None,
        (Mode::FullScreen, _) => Some(Rectangle::new(Point::ORIGIN, screen)),
        (Mode::Region, _) => Some(tool.region),
    };
    // Where the pointer moves and presses: choosing the region, or a window.
    layers = layers.push(
        mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
            .on_move(Message::CapturePointer)
            .on_press(Message::CapturePress)
            .on_release(Message::CaptureRelease),
    );
    match shown {
        Some(region) => {
            for element in veil(region, screen) {
                layers = layers.push(element);
            }
            if tool.mode != Mode::FullScreen {
                for element in region_marks(region, size_words) {
                    layers = layers.push(element);
                }
            }
        }
        None => layers = layers.push(at(filled(screen, VEIL), Point::ORIGIN)),
    }
    let bar_at = bar_place(screen);
    layers = layers.push(at(opaque(bar(tool)), bar_at));
    if tool.folders_open {
        let list_height = 4.0 * 32.0 + 3.0 * 2.0 + 10.0 + 2.0;
        layers = layers.push(at(
            opaque(folders(tool)),
            Point::new(bar_at.x + 621.0, bar_at.y - 8.0 - list_height),
        ));
    }
    if let Some(last) = last {
        layers = layers.push(at(opaque(card(last)), card_place(screen)));
    }
    layers.into()
}

/// The card alone, after a capture, on a surface of its own size.
pub fn card_alone<'a>(last: &Card) -> Element<'a, Message> {
    card(last)
}

/// While recording or waiting for the timer: a pill at the top of the screen.
pub fn pill<'a>(words: String, recording: bool) -> Element<'a, Message> {
    let dot = container(space())
        .width(8.0)
        .height(8.0)
        .style(|_| container::Style {
            background: Some(Background::Color(DANGER)),
            border: border::rounded(4.0),
            ..container::Style::default()
        });
    let mut content = row![].spacing(10.0).align_y(Alignment::Center);
    if recording {
        content = content.push(dot);
    }
    content = content.push(
        label(words, typography::LABEL.size(13.0, 16.0))
            .color(theme::text())
            .wrapping(Wrapping::None),
    );
    if recording {
        content = content.push(
            pressable(
                container(label("Stop", typography::LABEL.size(13.0, 16.0)).color(Color::WHITE))
                    .padding(Padding::from([0.0, 12.0]))
                    .height(28.0)
                    .align_y(Vertical::Center),
            )
            .on_press(Message::StopRecording)
            .style(|status| {
                Appearance::filled(
                    if status.hovered {
                        Color::from_rgb8(0xF9, 0x85, 0x85)
                    } else {
                        Color::from_rgb8(0xDC, 0x4A, 0x4A)
                    },
                    8.0,
                )
            }),
        );
    }
    container(content)
        .padding(Padding::from([0.0, 14.0]))
        .height(44.0)
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(PANEL_FILL)),
            border: Border {
                color: PANEL_EDGE,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
