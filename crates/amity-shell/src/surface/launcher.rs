//! The launcher (design screenshot 02): a request to Amity, a kind of workspace to
//! start, the recent projects and what can be done with them. Tab turns it into a
//! search of applications and files.
//!
//! The launcher covers the screen with a scrim; the compositor blurs the desktop behind
//! it.

use amity_ui::{
    controls::{button_appearance, button_with, dot, ButtonKind, ButtonSize},
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::{font, label, Label},
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    widget::{
        column, container, mouse_area, opaque, row, space, stack,
        text::{LineHeight, Wrapping},
        text_input, Column,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Pixels,
};

use super::taskbar::picture;
use crate::{
    app::{Message, SearchRow, Shell, QUERY_ID},
    logic::{commands_chip, ellipsize, initials},
    model::{
        AmityLink, LauncherAction, LauncherMode, LauncherState, Notice, Picture, Project, WorkspaceKind,
    },
};

const WIDTH: f32 = 802.0;
/// From the top of the screen to the panel.
const TOP: f32 = 96.0;
/// The two columns below the cards.
const COLUMN: f32 = 370.0;
const ROW: f32 = 52.0;
/// The veil over the blurred desktop: its colour and opacity are fitted on the
/// reference's backdrop.
const SCRIM: Color = Color::from_rgb(4.0 / 255.0, 3.0 / 255.0, 16.0 / 255.0);
const SCRIM_OPACITY: f32 = 0.542;
/// The panel's own colour and how much of what is behind it that covers: fitted on the
/// reference, whose panel is lighter where the backdrop glows.
const PANEL: Color = Color::from_rgb(15.6 / 255.0, 13.4 / 255.0, 38.0 / 255.0);
const PANEL_OPACITY: f32 = 0.88;

/// The panel's colour where nothing glows behind it: what opaque parts are mixed with.
fn ground() -> Color {
    Color::from_rgb8(0x0E, 0x0C, 0x24)
}

/// A wash of the text colour at `percent`. The parts of the panel are washes over it, so
/// that what glows behind the panel shows in them as it does in the panel.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

fn rgb(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// The colour that stands for a kind of workspace: of its card's symbol and of the
/// tiles of projects of that kind.
fn kind_color(kind: WorkspaceKind) -> Color {
    rgb(match kind {
        WorkspaceKind::Web => 0xA78BFA,
        WorkspaceKind::Game => 0x60A5FA,
        WorkspaceKind::Mobile => 0x67E8F9,
        WorkspaceKind::Design => 0xF0ABFC,
    })
}

/// A section's label. Unlike those of Settings, the launcher's are not spaced out;
/// `spacing` is what the reference's label differs from that by, in em.
fn section<'a>(title: &str, spacing: f32) -> Element<'a, Message> {
    let style = tokens::TypeStyle {
        letter_spacing: spacing,
        ..typography::OVERLINE
    };
    if spacing != 0.0 {
        return container(amity_ui::text::tracked(title, style).color(theme::muted()))
            .height(16)
            .align_y(Vertical::Center)
            .into();
    }
    container(label(title, style).color(theme::muted()))
        .height(16)
        .align_y(Vertical::Center)
        .into()
}

fn field<'a>(shell: &'a Shell) -> Element<'a, Message> {
    let state = &shell.prompt;
    let (placeholder, action) = match state.mode {
        LauncherMode::Amity => ("Ask Amity to build, fix or find something", "Run with Amity"),
        LauncherMode::Search => ("Search apps and files", "Open"),
        LauncherMode::Clone => ("Address of the repository to clone", "Clone"),
    };
    let style = typography::LABEL.size(18.0, 24.0);
    let input = text_input(placeholder, &shell.query)
        .id(QUERY_ID)
        .on_input(Message::Query)
        .on_submit(Message::Submit)
        .font(font(style))
        .size(style.size)
        .line_height(LineHeight::Absolute(Pixels(style.line_height)))
        .padding(Padding {
            top: 1.0,
            ..Padding::ZERO
        })
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: theme::muted(),
            placeholder: theme::muted(),
            value: theme::text(),
            selection: theme::selection_strong(),
        });
    let run = button_with(
        row![
            label(action, typography::BUTTON).color(Color::WHITE),
            icon(Icon::CornerDownLeft, 14.0, Color::WHITE),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
        ButtonKind::Primary,
        ButtonSize::Compact,
    )
    .padding(Padding {
        left: 11.5,
        right: 11.0,
        ..Padding::ZERO
    })
    .style(|status| button_appearance(ButtonKind::Primary, 7.5, status))
    .on_press_maybe((!state.busy).then_some(Message::Submit));

    let fill = over(5);
    let edge = theme::over(
        Color {
            a: 0.55,
            ..theme::accent_mid()
        },
        fill,
    );
    let inner = container(
        row![
            space().width(13),
            emblem(34.0),
            space().width(19),
            input,
            space().width(12),
            run,
            space().width(12),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(56)
    .align_y(Vertical::Center)
    .style(move |_| panel(fill, edge, 16.0));
    // The field always has the keyboard: it always wears the focus halo, a ring of 4 px
    // around it.
    container(inner)
        .padding(4)
        .style(|_| container::Style {
            border: Border {
                color: theme::focus_halo(),
                width: 4.0,
                radius: 20.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn chip<'a>(lead: impl Into<Element<'a, Message>>, gap: f32, text: Label<'a>) -> Element<'a, Message> {
    container(row![lead.into(), space().width(gap), text.color(theme::text())].align_y(Alignment::Center))
        .height(30)
        .padding(Padding {
            left: 11.5,
            right: 11.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .style(|_| panel(over(4), over(16), 8.0))
        .into()
}

fn chips<'a>(state: &'a LauncherState) -> Element<'a, Message> {
    let small = typography::SMALL.size(12.0, 16.0);
    let (color, link) = match state.link {
        AmityLink::Cloud => (theme::success(), "Amity · cloud"),
        AmityLink::StandIn => (theme::warning(), "Amity · stand-in"),
        AmityLink::Offline => (theme::danger(), "Amity · offline"),
        AmityLink::SignedOut => (theme::danger(), "Amity · signed out"),
    };
    // The symbols are of slightly different sizes, as in the reference.
    let symbol = |symbol: Icon, size: f32| icon(symbol, size, theme::accent_soft());
    let tools = if state.tools.is_empty() {
        "Tools: none".to_owned()
    } else {
        format!("Tools: {}", state.tools.join(", "))
    };
    row![
        chip(dot(color, 6.0), 7.5, label(link, small)),
        chip(
            symbol(Icon::Folder, 13.0),
            6.0,
            label(state.folder.clone(), typography::CODE.size(12.0, 16.0))
        ),
        chip(symbol(Icon::Tool, 12.0), 8.0, label(tools, small)),
        chip(
            symbol(Icon::Lock, 13.0),
            6.0,
            label(commands_chip(state.commands), small)
        ),
    ]
    .spacing(8)
    .into()
}

fn workspace_card<'a>(kind: WorkspaceKind, chosen: bool) -> Element<'a, Message> {
    let symbol = match kind {
        WorkspaceKind::Web => Icon::AppWindow,
        WorkspaceKind::Game => Icon::Gamepad,
        WorkspaceKind::Mobile => Icon::Phone,
        WorkspaceKind::Design => Icon::Palette,
    };
    pressable(column![
        icon(symbol, 28.0, kind_color(kind)),
        space().height(9),
        label(kind.title(), typography::LABEL.size(14.0, 20.0).weight(600)).color(theme::text()),
        space().height(7),
        label(kind.detail(), typography::SMALL.size(12.0, 17.0)).color(theme::muted()),
    ])
    .width(Length::Fill)
    .height(129)
    .padding(Padding {
        top: 15.0,
        right: 13.0,
        bottom: 0.0,
        left: 15.0,
    })
    .align_x(Horizontal::Left)
    .align_y(Vertical::Top)
    .on_press(Message::WorkspacePressed(kind))
    .style(move |status| {
        if chosen {
            let fill = Color {
                a: 0.145,
                ..theme::accent_color()
            };
            let edge = Color {
                a: 0.50,
                ..theme::accent_mid()
            };
            Appearance::filled(fill, 14.0).border(theme::over(edge, fill), 1.0)
        } else {
            let fill = over(if status.hovered || status.pressed { 6 } else { 3 });
            Appearance::filled(fill, 14.0).border(theme::over(over(13), fill), 1.0)
        }
    })
    .into()
}

/// The square with a project's initials, in the colour of its kind.
fn project_tile<'a>(project: &Project) -> Element<'a, Message> {
    let folder = project
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&project.name);
    let (fill, letters) = match project.kind {
        Some(WorkspaceKind::Web) => (rgb(0x322658), rgb(0xC4B5FD)),
        Some(WorkspaceKind::Game) => (rgb(0x1C274C), rgb(0x93C5FD)),
        Some(WorkspaceKind::Mobile) => (rgb(0x1C3048), rgb(0x67E8F9)),
        Some(WorkspaceKind::Design) => (rgb(0x342749), rgb(0xF0ABFC)),
        None => (over(10), theme::body()),
    };
    container(
        label(initials(folder), typography::CAPTION.size(12.0, 16.0).weight(600))
            .color(letters)
            .nudge(-1.2),
    )
    .width(32)
    .height(32)
    .align_x(Horizontal::Center)
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: border::rounded(8.0),
        ..container::Style::default()
    })
    .into()
}

/// A row of a list: highlighted when it is the chosen one or under the pointer.
fn list_row<'a>(
    content: impl Into<Element<'a, Message>>,
    highlighted: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    pressable(content)
        .width(Length::Fill)
        .height(ROW)
        .padding(Padding {
            left: 10.0,
            right: 10.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .on_press_maybe(on_press)
        .style(move |status| {
            if highlighted || status.hovered || status.pressed {
                Appearance::filled(over(6), 10.5)
            } else {
                Appearance::clear(10.5)
            }
        })
        .into()
}

/// Two lines of a row: a name, and where or what it is.
fn names<'a>(name: String, detail: Label<'a>) -> Column<'a, Message> {
    column![
        label(name, typography::LABEL.size(14.0, 19.0))
            .color(theme::text())
            .wrapping(Wrapping::None)
            .nudge(-1.5),
        detail.color(theme::muted()).wrapping(Wrapping::None),
    ]
}

fn project_row<'a>(project: &'a Project, index: usize, highlighted: bool) -> Element<'a, Message> {
    list_row(
        row![
            project_tile(project),
            space().width(12),
            names(
                ellipsize(&project.name, 30),
                label(
                    ellipsize(&project.location, 36),
                    typography::CODE.size(12.0, 17.0)
                )
            ),
            space().width(Length::Fill),
            label(project.when.clone(), typography::SMALL.size(12.0, 16.0))
                .color(theme::muted())
                .nudge(-1.0),
        ]
        .align_y(Alignment::Center),
        highlighted,
        Some(Message::ProjectPressed(index)),
    )
}

fn shortcut_tag<'a>(keys: &'static str) -> Element<'a, Message> {
    container(label(keys, typography::SMALL.size(12.0, 16.0)).color(theme::body()))
        .height(21)
        .padding(Padding::from([0.0, 7.0]))
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(over(9))),
            border: border::rounded(5.0),
            ..container::Style::default()
        })
        .into()
}

fn action_row<'a>(
    symbol: Icon,
    text: String,
    keys: Option<&'static str>,
    action: LauncherAction,
    enabled: bool,
) -> Element<'a, Message> {
    let (symbol_color, text_color) = if enabled {
        (theme::accent_soft(), theme::text())
    } else {
        (theme::muted(), theme::muted())
    };
    let mut content = row![
        space().width(2),
        icon(symbol, 16.0, symbol_color),
        space().width(12.4),
        label(text, typography::BODY.size(14.0, 20.0))
            .color(text_color)
            .wrapping(Wrapping::None)
            .nudge(-0.8),
        space().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if let Some(keys) = keys {
        content = content.push(shortcut_tag(keys));
    }
    list_row(content, false, enabled.then_some(Message::LauncherAction(action)))
}

fn key<'a>(name: &'static str, does: &'static str) -> Element<'a, Message> {
    let cap = container(label(name, typography::SMALL.size(12.0, 16.0)).color(rgb(0xE4E1F7)))
        .height(19)
        .padding(Padding::from([0.0, 7.0]))
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(over(8))),
            border: border::rounded(5.0),
            ..container::Style::default()
        });
    row![
        cap,
        space().width(5),
        label(does, typography::SMALL.size(12.0, 16.0)).color(theme::muted()),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn footer<'a>(mode: LauncherMode) -> Element<'a, Message> {
    let keys = match mode {
        LauncherMode::Amity => [
            key("Enter", "Run with Amity"),
            key("Tab", "Search apps and files"),
            key("Esc", "Close"),
        ],
        LauncherMode::Search => [key("Enter", "Open"), key("Tab", "Ask Amity"), key("Esc", "Close")],
        LauncherMode::Clone => [
            key("Enter", "Clone into the projects folder"),
            key("Tab", "Search apps and files"),
            key("Esc", "Close"),
        ],
    };
    // The footer is a shade lighter than the panel, down to the panel's round corners.
    container(row(keys).spacing(18).align_y(Alignment::Center))
        .width(Length::Fill)
        .height(44)
        .padding(Padding {
            left: 20.0,
            bottom: 1.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.015,
                ..theme::text()
            })),
            border: Border {
                radius: border::Radius {
                    bottom_left: tokens::radius::LAUNCHER - 1.0,
                    bottom_right: tokens::radius::LAUNCHER - 1.0,
                    ..border::Radius::default()
                },
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn divider<'a>() -> Element<'a, Message> {
    container(space())
        .width(Length::Fill)
        .height(1)
        .style(|_| container::Style {
            background: Some(Background::Color(over(10))),
            ..container::Style::default()
        })
        .into()
}

/// What is below the field while Amity is asked: the kinds of workspace, the recent
/// projects and the actions.
fn amity_sections<'a>(state: &'a LauncherState) -> Element<'a, Message> {
    // Whole pixels each, as the reference has them: 183, 182, 183, 182.
    let mut cards = row![].spacing(10);
    for (index, kind) in WorkspaceKind::ALL.into_iter().enumerate() {
        let width = if index % 2 == 0 { 183.0 } else { 182.0 };
        cards = cards.push(container(workspace_card(kind, state.workspace == Some(kind))).width(width));
    }

    let mut projects = column![].spacing(4).width(COLUMN);
    for (index, project) in state.projects.iter().enumerate() {
        projects = projects.push(project_row(project, index, index == state.project));
    }
    if state.projects.is_empty() {
        projects = projects.push(
            container(label("No projects yet", typography::SMALL.size(13.0, 19.0)).color(theme::muted()))
                .height(ROW)
                .padding(Padding::from([0.0, 10.0]))
                .align_y(Vertical::Center),
        );
    }

    let chosen = state.projects.get(state.project);
    let terminal_label = match chosen {
        Some(project) => format!("Open terminal in {}", ellipsize(&project.name, 24)),
        None => "Open terminal".to_owned(),
    };
    let has_terminal = state.tools.contains(&"Terminal");
    let actions = column![
        // Builds are not remembered yet: outside a design fixture there is no last one
        // to run.
        action_row(
            Icon::Play,
            "Run last build".to_owned(),
            Some("Ctrl R"),
            LauncherAction::RunLastBuild,
            state.has_build
        ),
        action_row(
            Icon::CommandLine,
            terminal_label,
            Some("Ctrl `"),
            LauncherAction::OpenTerminal,
            has_terminal
        ),
        action_row(
            Icon::GitBranch,
            "Clone repository…".to_owned(),
            None,
            LauncherAction::CloneRepository,
            !state.busy
        ),
    ]
    .spacing(4)
    .width(COLUMN);

    let indented = |title: &str| {
        container(section(title, 0.0)).padding(Padding {
            left: 10.0,
            ..Padding::ZERO
        })
    };
    container(column![
        space().height(17.5),
        section("Start a workspace", 0.0),
        space().height(11.5),
        cards,
        space().height(19.5),
        row![
            indented("Recent projects").width(COLUMN + 20.0),
            indented("Actions"),
        ],
        space().height(9.5),
        row![projects, space().width(20), actions],
        space().height(18),
    ])
    .padding(Padding::from([0.0, 20.0]))
    .into()
}

/// What is below the field while applications and files are searched.
fn search_sections<'a>(shell: &'a Shell) -> Element<'a, Message> {
    let mut list = column![].spacing(4);
    // The page of the list that has the highlighted row.
    let (rows, total) = shell.search_page();
    for (index, found) in &rows {
        let index = *index;
        let highlighted = index == shell.selected;
        let content = match found {
            SearchRow::App(entry) => {
                let detail = entry
                    .generic_name
                    .as_ref()
                    .or(entry.comment.as_ref())
                    .map(|text| ellipsize(text, 80))
                    .unwrap_or_else(|| "Application".to_owned());
                row![
                    picture(&shell.picture_of(entry), 32.0),
                    space().width(12),
                    names(
                        ellipsize(&entry.name, 60),
                        label(detail, typography::SMALL.size(12.0, 17.0))
                    ),
                ]
            }
            SearchRow::File(file) => row![
                picture(&Picture::Art(amity_ui::icon::Art::Document), 32.0),
                space().width(12),
                names(
                    ellipsize(&file.name, 60),
                    label(ellipsize(&file.location, 80), typography::CODE.size(12.0, 17.0))
                ),
            ],
        };
        list = list.push(list_row(
            content.align_y(Alignment::Center),
            highlighted,
            Some(Message::Activate(index)),
        ));
    }
    if rows.is_empty() {
        let nothing = if shell.query.trim().is_empty() {
            "No applications are installed"
        } else {
            "Nothing matches"
        };
        list = list.push(
            container(label(nothing, typography::SMALL.size(13.0, 19.0)).color(theme::muted()))
                .height(ROW)
                .padding(Padding::from([0.0, 10.0]))
                .align_y(Vertical::Center),
        );
    }
    // More rows than fit: which of them these are. Down goes on to the next page.
    if let (Some((first, _)), Some((last, _)), true) = (rows.first(), rows.last(), total > rows.len()) {
        list = list.push(
            container(
                label(
                    format!("{}–{} of {total}", first + 1, last + 1),
                    typography::SMALL.size(12.0, 16.0),
                )
                .color(theme::muted()),
            )
            .width(Length::Fill)
            .height(20)
            .padding(Padding::from([0.0, 10.0]))
            .align_x(Horizontal::Right)
            .align_y(Vertical::Center),
        );
    }
    container(column![space().height(16), list, space().height(18)])
        .padding(Padding::from([0.0, 20.0]))
        .into()
}

pub fn view(shell: &Shell) -> Element<'_, Message> {
    let state = &shell.prompt;
    let mut top = column![field(shell)];
    if state.mode != LauncherMode::Search {
        top = top
            .push(space().height(10))
            .push(container(chips(state)).padding(Padding::from([0.0, 4.0])));
    }
    let said = match (&state.notice, &shell.launch_error) {
        (Some(said), _) => Some(said.clone()),
        (None, Some(error)) => Some(Notice {
            text: error.clone(),
            failed: true,
        }),
        (None, None) if state.busy => Some(Notice {
            text: String::new(),
            failed: false,
        }),
        (None, None) => None,
    };
    let mut content = column![container(top).padding(16)];
    if let Some(said) = said {
        content = content.push(container(notice(said, state.busy)).padding(Padding {
            top: 0.0,
            right: 20.0,
            bottom: 16.0,
            left: 20.0,
        }));
    }
    content = content.push(divider());
    content = content.push(match state.mode {
        LauncherMode::Search => search_sections(shell),
        LauncherMode::Amity | LauncherMode::Clone => amity_sections(state),
    });
    content = content.push(divider()).push(footer(state.mode));

    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let edge = over(10);
    let launcher = container(content)
        .width(WIDTH)
        .padding(1)
        .style(move |_| container::Style {
            text_color: Some(theme::body()),
            ..panel(fill, edge, tokens::radius::LAUNCHER)
        });
    let launcher = cast(launcher, tokens::shadow::DIALOG, tokens::radius::LAUNCHER);

    let scrim = mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color {
                    a: SCRIM_OPACITY,
                    ..SCRIM
                })),
                ..container::Style::default()
            }),
    )
    .on_press(Message::CloseLauncher);
    stack![
        scrim,
        container(opaque(launcher))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .padding(Padding {
                top: TOP,
                // The panel is one pixel right of the middle, as in the reference.
                left: 2.0,
                ..Padding::ZERO
            }),
    ]
    .into()
}

/// What came back from Amity or from an action; "Working…" while one is under way.
fn notice<'a>(said: Notice, busy: bool) -> Element<'a, Message> {
    let failed = said.failed;
    let text = if busy { "Working…".to_owned() } else { said.text };
    let (tint, edge) = if failed {
        (theme::danger(), theme::danger())
    } else {
        (theme::accent_color(), theme::accent_soft())
    };
    let fill = theme::over(Color { a: 0.10, ..tint }, ground());
    let edge = theme::over(Color { a: 0.26, ..edge }, ground());
    container(
        row![
            column![space().height(2), emblem(16.0)],
            space().width(10),
            label(text, typography::SMALL.size(13.0, 19.0)).color(theme::body()),
        ]
        .align_y(Alignment::Start),
    )
    .width(Length::Fill)
    .padding(Padding::from([11.0, 13.0]))
    .style(move |_| panel(fill, edge, 12.0))
    .into()
}
