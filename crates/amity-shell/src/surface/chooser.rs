//! The dialog that opens and saves files (design screenshot 21), over the veiled desktop:
//! the name and format, where such a file is usually kept, the places and workspaces, the
//! folder's files, and the buttons. Measured on screenshot 21.

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, scrollable, space, stack, text::Wrapping, text_input, Column},
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Shadow, Size, Vector,
};

use crate::{
    app::Message,
    chooser::{modified_label, Chooser, Mode},
};

/// The name field and the new folder's field, which take the keyboard.
pub const NAME_ID: &str = "chooser-name";
pub const FOLDER_ID: &str = "chooser-folder";

const VEIL: Color = Color::from_rgba8(0x04, 0x03, 0x12, 0.6);
const PANEL_EDGE: Color = Color::from_rgb8(0x2B, 0x2A, 0x3C);
const SIDEBAR_EDGE: Color = Color::from_rgb8(0x19, 0x18, 0x29);
const SEPARATOR: Color = Color::from_rgb8(0x1F, 0x1E, 0x31);
const HEADER_LINE: Color = Color::from_rgb8(0x1C, 0x1B, 0x2F);
const FIELD: Color = Color::from_rgb8(0x1A, 0x19, 0x2D);
const FIELD_EDGE: Color = Color::from_rgb8(0x34, 0x33, 0x45);
const FOCUS_EDGE: Color = Color::from_rgb8(0x67, 0x56, 0x9C);
const HALO: Color = Color::from_rgb8(0x21, 0x19, 0x44);
const CHIP: Color = Color::from_rgb8(0x1D, 0x16, 0x3B);
const CHIP_EDGE: Color = Color::from_rgb8(0x4C, 0x3A, 0x8A);
const CHIP_PATH: Color = Color::from_rgb8(0xDD, 0xD6, 0xFE);
const SELECTED: Color = Color::from_rgb8(0x24, 0x1A, 0x47);
const FOLDER_INK: Color = Color::from_rgb8(0x63, 0x66, 0xF1);
const FILE_INK: Color = Color::from_rgb8(0x86, 0x82, 0xA8);
const CONTROL_EDGE: Color = Color::from_rgb8(0x34, 0x33, 0x45);

const WIDTH: f32 = 881.0;
const HEIGHT: f32 = 643.0;
const TOP: f32 = 110.0;
const INSET: f32 = 20.0;
const SIDEBAR: f32 = 199.0;
const FOOTER: f32 = 68.0;
const ROW: f32 = 35.0;
const PLACE_ROW: f32 = 34.0;
const KIND_X: f32 = 403.0;
const MODIFIED_X: f32 = 540.0;

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn line<'a>(color: Color, vertical: bool) -> Element<'a, Message> {
    let (width, height) = if vertical {
        (Length::Fixed(1.0), Length::Fill)
    } else {
        (Length::Fill, Length::Fixed(1.0))
    };
    container(space())
        .width(width)
        .height(height)
        .style(move |_| filled(color))
        .into()
}

/// The dialog over the veiled desktop, on a surface of `screen`; the taskbar (`reserved`
/// at the bottom) is not veiled.
pub fn view<'a>(chooser: &'a Chooser, screen: Size, reserved: f32) -> Element<'a, Message> {
    let veil = container(
        container(space())
            .width(Length::Fill)
            .height((screen.height - reserved).max(0.0))
            .style(|_| filled(VEIL)),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    let left = ((screen.width - WIDTH) / 2.0).ceil().max(0.0);
    let top = TOP.min((screen.height - reserved - HEIGHT).max(0.0));
    let mut layers = stack![
        veil,
        at(iced::widget::opaque(panel(chooser)), Point::new(left, top))
    ];
    if chooser.formats_open && chooser.request.mode == Mode::Save {
        layers = layers.push(at(
            formats(chooser),
            Point::new(left + WIDTH - INSET - 1.0 - 200.0, top + 133.0),
        ));
    }
    layers.into()
}

fn at<'a>(element: impl Into<Element<'a, Message>>, at: Point) -> Element<'a, Message> {
    container(element)
        .padding(Padding {
            left: at.x,
            top: at.y,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn panel(chooser: &Chooser) -> Element<'_, Message> {
    let save = chooser.request.mode == Mode::Save;
    let title = if chooser.request.title.is_empty() {
        match chooser.request.mode {
            Mode::Save => "Save as".to_owned(),
            Mode::SaveFiles => "Save files".to_owned(),
            Mode::Open { directory: true, .. } => "Choose a folder".to_owned(),
            Mode::Open { .. } => "Open".to_owned(),
        }
    } else {
        chooser.request.title.clone()
    };
    let close = pressable(icon(Icon::X, 15.0, theme::body()))
        .width(28)
        .height(28)
        .center()
        .on_press(Message::ChooserCancel)
        .style(|status| {
            if status.hovered || status.pressed {
                Appearance::filled(theme::hover_fill(), 8.0)
            } else {
                Appearance::clear(8.0)
            }
        });
    let heading = row![
        label(title, typography::LABEL_STRONG.size(20.0, 28.0))
            .color(theme::text())
            .wrapping(Wrapping::None),
        space().width(Length::Fill),
        close,
    ]
    .align_y(Alignment::Center);

    // The header's parts stand 4 in from its edges: the name field's halo reaches there.
    let inset = |element: Element<'static, Message>| {
        container(element).padding(Padding {
            left: 4.0,
            right: 4.0,
            ..Padding::ZERO
        })
    };
    let mut top: Column<'_, Message> = column![container(heading).padding(Padding {
        left: 2.0,
        right: 4.0,
        ..Padding::ZERO
    })]
    .spacing(0);
    if matches!(
        chooser.request.mode,
        Mode::Save | Mode::Open { directory: false, .. }
    ) {
        top = top.push(space().height(14.7)).push(name_row(chooser));
    }
    if save {
        if let Some(suggestion) = &chooser.suggestion {
            let path = amity_fs::usage::tilde(&suggestion.folder, &chooser.home);
            let chip = pressable(
                row![
                    emblem(15.0),
                    label("Suggested:", typography::LABEL_STRONG.size(14.0, 20.0))
                        .color(theme::text())
                        .wrapping(Wrapping::None),
                    label(path, typography::CODE.size(14.0, 20.0))
                        .color(CHIP_PATH)
                        .wrapping(Wrapping::None),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .height(32)
            .padding(Padding::from([0.0, 12.5]))
            .center()
            .on_press(Message::ChooserGo(suggestion.folder.clone()))
            .style(|status| Appearance {
                background: Some(Background::Color(if status.hovered {
                    theme::over(
                        Color {
                            a: 0.08,
                            ..Color::WHITE
                        },
                        CHIP,
                    )
                } else {
                    CHIP
                })),
                border: Border {
                    color: CHIP_EDGE,
                    width: 1.0,
                    radius: 9.0.into(),
                },
                ..Appearance::clear(9.0)
            });
            top = top.push(space().height(10)).push(inset(
                row![
                    chip,
                    label(suggestion.reason.clone(), typography::BODY.size(14.0, 20.0))
                        .color(theme::muted())
                        .wrapping(Wrapping::None)
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
            ));
        }
    }
    let header = container(top).padding(Padding {
        top: 20.0,
        right: INSET - 4.0,
        bottom: 18.0,
        left: INSET - 4.0,
    });

    let body = row![
        container(sidebar(chooser))
            .width(SIDEBAR)
            .height(Length::Fill)
            .style(|_| filled(theme::sunken())),
        line(SIDEBAR_EDGE, true),
        container(files(chooser)).width(Length::Fill).height(Length::Fill),
    ]
    .height(Length::Fill);

    let mut footer = row![].spacing(10).align_y(Alignment::Center);
    if let Some(problem) = &chooser.problem {
        footer =
            footer.push(label(problem.clone(), typography::BODY.size(14.0, 20.0)).color(theme::warning()));
    }
    footer = footer
        .push(space().width(Length::Fill))
        .push(cancel_button())
        .push(accept_button(chooser.accept_label()));
    let footer = container(footer)
        .height(FOOTER)
        .padding(Padding {
            left: INSET,
            right: INSET,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center);

    container(column![
        header,
        line(SEPARATOR, false),
        body,
        line(SEPARATOR, false),
        footer
    ])
    .width(WIDTH)
    .height(HEIGHT)
    .padding(1)
    .style(|_| container::Style {
        background: Some(Background::Color(theme::surface())),
        border: Border {
            color: PANEL_EDGE,
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.8),
            offset: Vector::new(0.0, 24.0),
            blur_radius: 120.0,
        },
        ..container::Style::default()
    })
    .into()
}

/// "File name" and "Format".
fn name_row(chooser: &Chooser) -> Element<'_, Message> {
    let small = typography::SMALL.weight(500).size(13.0, 18.0);
    let field = text_input(
        if chooser.request.mode == Mode::Save {
            "Name of the file"
        } else {
            "Name or path of a file"
        },
        &chooser.name,
    )
    .id(NAME_ID)
    .on_input(Message::ChooserName)
    .on_submit(Message::ChooserConfirm)
    .font(amity_ui::text::font(typography::BODY))
    .size(15.0)
    .padding(Padding {
        top: 11.25,
        right: 12.0,
        bottom: 11.25,
        left: 12.0,
    })
    .width(Length::Fill)
    .style(|_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(FIELD),
            border: Border {
                color: if focused { FOCUS_EDGE } else { FIELD_EDGE },
                width: 1.0,
                radius: 9.0.into(),
            },
            icon: theme::muted(),
            placeholder: theme::muted(),
            value: theme::text(),
            selection: Color {
                a: 0.35,
                ..theme::accent_color()
            },
        }
    });
    // The focused field's halo, 4 px around it.
    let field = container(field).padding(4).style(|_| container::Style {
        background: Some(Background::Color(HALO)),
        border: Border {
            radius: 13.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    let mut parts = row![column![
        container(label("File name", small).color(theme::muted())).padding(Padding {
            left: 2.0,
            ..Padding::ZERO
        }),
        field
    ]
    .width(Length::Fill)]
    .spacing(3);
    if !chooser.request.filters.is_empty() {
        let chosen = chooser
            .filter
            .and_then(|index| chooser.request.filters.get(index))
            .map_or_else(String::new, |filter| filter.name.clone());
        let format = pressable(
            row![
                label(chosen, typography::BODY.size(15.0, 20.0))
                    .color(theme::muted())
                    .wrapping(Wrapping::None),
                space().width(Length::Fill),
                icon(Icon::ChevronDown, 13.0, theme::body()),
            ]
            .align_y(Alignment::Center),
        )
        .width(200)
        .height(42)
        .padding(Padding {
            left: 12.0,
            right: 14.0,
            ..Padding::ZERO
        })
        .on_press(Message::ChooserFormats)
        .style(|status| Appearance {
            background: Some(Background::Color(if status.hovered {
                theme::over(
                    Color {
                        a: 0.04,
                        ..Color::WHITE
                    },
                    FIELD,
                )
            } else {
                FIELD
            })),
            border: Border {
                color: FIELD_EDGE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Appearance::clear(9.0)
        });
        parts = parts.push(
            container(
                column![
                    label("Format", small).color(theme::muted()),
                    space().height(4),
                    format
                ]
                .width(200),
            )
            .padding(Padding {
                right: 4.0,
                ..Padding::ZERO
            }),
        );
    }
    parts.into()
}

/// The list of formats, under the Format button.
fn formats(chooser: &Chooser) -> Element<'_, Message> {
    let mut list = column![].spacing(2);
    for (index, filter) in chooser.request.filters.iter().enumerate() {
        let chosen = chooser.filter == Some(index);
        list = list.push(
            pressable(
                label(filter.name.clone(), typography::BODY.size(14.0, 20.0))
                    .color(if chosen { theme::text() } else { theme::body() })
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .height(32)
            .padding(Padding::from([0.0, 10.0]))
            .align_y(Vertical::Center)
            .on_press(Message::ChooserFormat(index))
            .style(move |status| {
                if chosen {
                    Appearance::filled(SELECTED, 6.0)
                } else if status.hovered {
                    Appearance::filled(theme::hover_fill(), 6.0)
                } else {
                    Appearance::clear(6.0)
                }
            }),
        );
    }
    container(list)
        .width(200)
        .padding(4)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::raised())),
            border: Border {
                color: PANEL_EDGE,
                width: 1.0,
                radius: 10.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.6),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 30.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn sidebar(chooser: &Chooser) -> Element<'_, Message> {
    let current = chooser.current_place();
    let heading = |words: &str| {
        container(
            label(
                words.to_uppercase(),
                typography::CAPTION.weight(600).size(11.5, 16.0),
            )
            .color(theme::muted()),
        )
        .padding(Padding {
            left: 11.0,
            ..Padding::ZERO
        })
    };
    let place = |place: &crate::chooser::Place| {
        let chosen = current.as_ref() == Some(&place.path);
        pressable(label(place.name.clone(), typography::BODY.size(15.0, 20.0)).wrapping(Wrapping::None))
            .width(Length::Fill)
            .height(PLACE_ROW)
            .padding(Padding::from([0.0, 9.0]))
            .align_y(Vertical::Center)
            .on_press(Message::ChooserGo(place.path.clone()))
            .style(move |status| {
                if chosen {
                    Appearance::filled(SELECTED, 8.0).text(theme::text())
                } else if status.hovered {
                    Appearance::filled(theme::hover_fill(), 8.0).text(theme::text())
                } else {
                    Appearance::clear(8.0).text(theme::body())
                }
            })
    };
    let mut list = column![heading("Places"), space().height(8)].spacing(0);
    for item in &chooser.places {
        list = list.push(place(item)).push(space().height(2));
    }
    if !chooser.workspaces.is_empty() {
        list = list
            .push(space().height(12))
            .push(heading("Workspaces"))
            .push(space().height(8));
        for item in &chooser.workspaces {
            list = list.push(place(item)).push(space().height(2));
        }
    }
    scrollable(container(list).padding(Padding {
        top: 15.0,
        right: 10.0,
        bottom: 12.0,
        left: 10.0,
    }))
    .style(amity_ui::scroll::style)
    .height(Length::Fill)
    .into()
}

fn files(chooser: &Chooser) -> Element<'_, Message> {
    // The way here: each step goes back to its folder.
    let crumbs = chooser.crumbs();
    let count = crumbs.len();
    let mut way = row![].spacing(8).align_y(Alignment::Center);
    for (index, (name, path)) in crumbs.into_iter().enumerate() {
        let last = index + 1 == count;
        if index > 0 {
            way = way.push(label("/", typography::BODY.size(15.0, 20.0)).color(Color {
                a: 0.5,
                ..theme::muted()
            }));
        }
        let style = if last {
            typography::LABEL_STRONG.size(15.0, 20.0)
        } else {
            typography::BODY.size(15.0, 20.0)
        };
        way = way.push(
            pressable(
                label(name, style)
                    .color(if last { theme::text() } else { theme::muted() })
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::ChooserGo(path))
            .style(|_| Appearance::clear(4.0)),
        );
    }
    let mut top = row![scrollable(way)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0)
        ))
        .width(Length::Fill)]
    .align_y(Alignment::Center);
    if matches!(
        chooser.request.mode,
        Mode::Save | Mode::SaveFiles | Mode::Open { directory: true, .. }
    ) {
        let new = pressable(
            row![
                icon(Icon::FolderAdd, 15.0, theme::body()),
                label("New folder", typography::BODY.size(14.0, 20.0)).color(theme::text())
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .height(30)
        .padding(Padding::from([0.0, 10.0]))
        .center()
        .on_press(Message::ChooserNewFolder)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: CONTROL_EDGE,
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Appearance::clear(7.0)
        });
        top = top.push(new);
    }
    let top = container(top)
        .height(44)
        .padding(Padding {
            left: 17.0,
            right: 17.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center);

    let column_title =
        |words: &'static str| label(words, typography::LABEL_STRONG.size(13.0, 18.0)).color(theme::muted());
    let titles = container(
        row![
            container(column_title("Name")).width(KIND_X - 17.0),
            container(column_title("Kind")).width(MODIFIED_X - KIND_X),
            column_title("Modified"),
        ]
        .align_y(Alignment::Center),
    )
    .height(ROW)
    .padding(Padding {
        left: 15.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center);

    let now = chrono::Local::now();
    let save = chooser.request.mode == Mode::Save;
    let mut rows = column![].spacing(0);
    if let Some(name) = &chooser.new_folder {
        let field = text_input("Name of the new folder", name)
            .id(FOLDER_ID)
            .on_input(Message::ChooserFolderName)
            .on_submit(Message::ChooserMakeFolder)
            .font(amity_ui::text::font(typography::BODY))
            .size(15.0)
            .padding(Padding::from([4.0, 8.0]))
            .width(300)
            .style(|_, _| text_input::Style {
                background: Background::Color(FIELD),
                border: Border {
                    color: FOCUS_EDGE,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                icon: theme::muted(),
                placeholder: theme::muted(),
                value: theme::text(),
                selection: Color {
                    a: 0.35,
                    ..theme::accent_color()
                },
            });
        rows = rows.push(
            container(
                row![icon(Icon::FolderFill, 14.0, FOLDER_INK), field]
                    .spacing(11.5)
                    .align_y(Alignment::Center),
            )
            .height(ROW)
            .padding(Padding {
                left: 17.0,
                ..Padding::ZERO
            })
            .align_y(Vertical::Center),
        );
    }
    for (index, entry) in chooser.entries.iter().enumerate() {
        let selected = chooser.selected == Some(index);
        // Saving, the folders are where it can go: files are shown dimmer.
        let ink = if entry.folder || !save || selected {
            theme::text()
        } else {
            theme::muted()
        };
        let symbol = if entry.folder {
            icon(Icon::FolderFill, 14.0, FOLDER_INK)
        } else {
            icon(Icon::File, 14.0, FILE_INK)
        };
        let line = row![
            container(
                row![
                    container(symbol).width(14),
                    label(entry.name.clone(), typography::BODY.size(15.0, 20.0))
                        .color(ink)
                        .wrapping(Wrapping::None)
                ]
                .spacing(11.5)
                .align_y(Alignment::Center)
            )
            .width(KIND_X - 17.0)
            .clip(true),
            container(
                label(entry.kind.clone(), typography::BODY.size(15.0, 20.0))
                    .color(theme::muted())
                    .wrapping(Wrapping::None)
            )
            .width(MODIFIED_X - KIND_X),
            label(
                modified_label(entry.modified, now),
                typography::BODY.size(15.0, 20.0)
            )
            .color(theme::muted())
            .wrapping(Wrapping::None),
        ]
        .align_y(Alignment::Center);
        rows = rows.push(
            container(
                pressable(line)
                    .width(Length::Fill)
                    .height(ROW)
                    .padding(Padding {
                        left: 9.0,
                        ..Padding::ZERO
                    })
                    .align_y(Vertical::Center)
                    .on_press(Message::ChooserRow(index))
                    .style(move |status| {
                        if selected {
                            Appearance::filled(SELECTED, 8.0)
                        } else if status.hovered {
                            Appearance::filled(theme::hover_fill(), 8.0)
                        } else {
                            Appearance::clear(8.0)
                        }
                    }),
            )
            .padding(Padding {
                left: 8.0,
                right: 8.0,
                ..Padding::ZERO
            }),
        );
    }
    let list: Element<'_, Message> = if chooser.entries.is_empty() && chooser.new_folder.is_none() {
        container(label("This folder is empty.", typography::BODY.size(14.0, 20.0)).color(theme::muted()))
            .width(Length::Fill)
            .padding(Padding {
                top: 24.0,
                left: 17.0,
                ..Padding::ZERO
            })
            .into()
    } else {
        scrollable(rows)
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into()
    };
    column![top, line(HEADER_LINE, false), titles, list].into()
}

fn cancel_button<'a>() -> Element<'a, Message> {
    pressable(label("Cancel", typography::BODY.weight(500).size(15.0, 20.0)).color(theme::text()))
        .height(40)
        .padding(Padding::from([0.0, 18.0]))
        .center()
        .on_press(Message::ChooserCancel)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: CONTROL_EDGE,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Appearance::clear(10.0)
        })
        .into()
}

fn accept_button<'a>(words: String) -> Element<'a, Message> {
    pressable(label(words, typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::on_accent()))
        .height(40)
        .padding(Padding::from([0.0, 21.5]))
        .center()
        .on_press(Message::ChooserConfirm)
        .style(|status| {
            Appearance::filled(
                if status.hovered {
                    theme::accent_mid()
                } else {
                    theme::accent_action()
                },
                10.0,
            )
        })
        .into()
}
