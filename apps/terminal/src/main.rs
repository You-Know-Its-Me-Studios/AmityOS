//! The Terminal (design screenshot 17): tabs of shells, split side by side into panes,
//! drawn on alacritty_terminal's state, with a status bar. The shell's integration tells
//! the Terminal when a command fails; Amity then offers to explain it.
//!
//! `amity-terminal [--working-directory FOLDER]`

use amity_terminal::{grid, pane};

use std::path::PathBuf;

use alacritty_terminal::{
    grid::Scroll,
    index::Side,
    selection::{Selection, SelectionType},
    term::TermMode,
};
use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, WindowAction},
};
use iced::{
    keyboard::{self, key::Named, Key, Modifiers},
    widget::{canvas, column, container, mouse_area, row, scrollable, space, stack, text::Wrapping},
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Size, Subscription, Task,
};

use pane::{Pane, CELL_HEIGHT, CELL_WIDTH};

const APP_ID: &str = "org.amityos.Terminal";
// Measured on screenshot 17.
const WIDTH: f32 = 1320.0;
const HEIGHT: f32 = 776.0;
const TITLE_BAR: f32 = 44.0;
const STATUS_BAR: f32 = 28.0;
const TAB_TOP: f32 = 8.0;
/// Amity's card: its height offering to explain, and with an answer.
const CARD: f32 = 67.0;
const ANSWER_CARD: f32 = 176.0;
const CARD_MARGIN: f32 = 14.0;
const MOST_PANES: usize = 4;

/// What the pointer did on a pane, as the window's message.
fn pointer_message(id: u64, pointer: grid::Pointer) -> Message {
    match pointer {
        grid::Pointer::Scroll(lines) => Message::Scroll(id, lines),
        grid::Pointer::SelectFrom(column, row, side) => Message::SelectFrom(id, column, row, side),
        grid::Pointer::SelectTo(column, row, side) => Message::SelectTo(id, column, row, side),
        grid::Pointer::SelectDone => Message::SelectDone(id),
    }
}

fn main() -> iced::Result {
    let arguments: Vec<String> = std::env::args().collect();
    let folder = arguments
        .iter()
        .position(|argument| argument == "--working-directory")
        .and_then(|at| arguments.get(at + 1))
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(
        move || Terminal::new(folder.clone()),
        Terminal::update,
        Terminal::view,
    )
    .title(Terminal::title)
    .subscription(Terminal::subscription)
    .theme(|_: &Terminal| iced::Theme::Dark)
    .style(|_, _| window::style())
    .default_font(font(typography::BODY))
    .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// Amity's card on a failed command.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Card {
    Offer,
    Waiting,
    Answer(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Failure {
    command: String,
    code: i32,
    card: Card,
}

struct PaneView {
    pane: Pane,
    cache: canvas::Cache,
    failure: Option<Failure>,
}

struct Tab {
    panes: Vec<PaneView>,
    focused: usize,
    /// The share of the width of the first of two panes.
    split: f32,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Pane(u64, pane::Event),
    Key(Key, Modifiers, Option<String>),
    Scroll(u64, i32),
    SelectFrom(u64, usize, usize, Side),
    SelectTo(u64, usize, usize, Side),
    SelectDone(u64),
    Pasted(Option<String>),
    NewTab,
    SelectTab(usize),
    CloseTab(usize),
    Split,
    Resized(Size),
    DividerPress,
    DividerMove(Point),
    DividerRelease,
    Explain(u64),
    Answered(u64, Result<amityd::Reply, amityd::Error>),
    Dismiss(u64),
}

struct Terminal {
    tabs: Vec<Tab>,
    active: usize,
    size: Size,
    next_id: u64,
    dragging: bool,
    start: Option<PathBuf>,
    problem: Option<String>,
}

impl Terminal {
    fn new(folder: Option<PathBuf>) -> (Terminal, Task<Message>) {
        let mut terminal = Terminal {
            tabs: Vec::new(),
            active: 0,
            size: Size::new(WIDTH, HEIGHT),
            next_id: 1,
            dragging: false,
            start: folder.clone(),
            problem: None,
        };
        terminal.open_tab(folder);
        terminal.write_state();
        (terminal, Task::none())
    }

    fn title(&self) -> String {
        match self.tabs.get(self.active) {
            Some(tab) => format!("{} — Terminal", tab_name(tab)),
            None => "Terminal".to_owned(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(pane::events).map(|(id, event)| Message::Pane(id, event)),
            iced::event::listen_with(keys),
            iced::window::resize_events().map(|(_, size)| Message::Resized(size)),
        ])
    }

    /// The panes' area: under the title bar, above the status bar, inside the frame.
    fn body(&self) -> Size {
        Size::new(
            (self.size.width - 2.0).max(0.0),
            (self.size.height - 2.0 - TITLE_BAR - 1.0 - 1.0 - STATUS_BAR).max(0.0),
        )
    }

    /// The widths of a tab's panes.
    fn widths(&self, tab: &Tab) -> Vec<f32> {
        let count = tab.panes.len().max(1);
        let available = self.body().width - (count - 1) as f32;
        if count == 2 {
            let first = (available * tab.split).round();
            vec![first, available - first]
        } else {
            vec![(available / count as f32).floor(); count]
        }
    }

    fn cells(width: f32, height: f32) -> (usize, usize) {
        (
            ((width - 2.0 * grid::PAD_X) / CELL_WIDTH).floor().max(2.0) as usize,
            ((height - 2.0 * grid::PAD_Y) / CELL_HEIGHT).floor().max(1.0) as usize,
        )
    }

    /// Gives every pane the size its place has.
    fn resize_all(&mut self) {
        let height = self.body().height;
        for index in 0..self.tabs.len() {
            let widths = self.widths(&self.tabs[index]);
            for (view, width) in self.tabs[index].panes.iter_mut().zip(widths) {
                let (columns, lines) = Self::cells(width, height);
                view.pane.resize(columns, lines);
                view.cache.clear();
            }
        }
    }

    fn spawn(&mut self, folder: Option<PathBuf>, width: f32) -> Option<PaneView> {
        let (columns, lines) = Self::cells(width, self.body().height);
        let id = self.next_id;
        self.next_id += 1;
        match Pane::spawn(id, folder, columns, lines) {
            Ok(pane) => Some(PaneView {
                pane,
                cache: canvas::Cache::new(),
                failure: None,
            }),
            Err(error) => {
                self.problem = Some(format!("The shell could not be started: {error}"));
                None
            }
        }
    }

    fn open_tab(&mut self, folder: Option<PathBuf>) {
        let width = self.body().width;
        if let Some(view) = self.spawn(folder, width) {
            self.tabs.push(Tab {
                panes: vec![view],
                focused: 0,
                split: 0.5,
            });
            self.active = self.tabs.len() - 1;
        }
    }

    /// The folder of the pane with the keyboard, where new shells start.
    fn current_folder(&self) -> Option<PathBuf> {
        self.tabs
            .get(self.active)
            .and_then(|tab| tab.panes.get(tab.focused))
            .and_then(|view| view.pane.folder.clone())
            .or_else(|| self.start.clone())
    }

    fn find(&mut self, id: u64) -> Option<(usize, usize)> {
        self.tabs.iter().enumerate().find_map(|(tab_index, tab)| {
            tab.panes
                .iter()
                .position(|view| view.pane.id == id)
                .map(|pane_index| (tab_index, pane_index))
        })
    }

    fn view_mut(&mut self, id: u64) -> Option<&mut PaneView> {
        let (tab, pane) = self.find(id)?;
        Some(&mut self.tabs[tab].panes[pane])
    }

    fn focused_mut(&mut self) -> Option<&mut PaneView> {
        let tab = self.tabs.get_mut(self.active)?;
        tab.panes.get_mut(tab.focused)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Pane(id, event) => self.pane_event(id, event),
            Message::Key(key, modifiers, text) => self.key(key, modifiers, text),
            Message::Scroll(id, lines) => {
                if let Some(view) = self.view_mut(id) {
                    let mode = *view.pane.term.lock().mode();
                    if mode.contains(TermMode::ALT_SCREEN) {
                        // A full-screen program scrolls with arrow keys.
                        let key = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                        for _ in 0..lines.unsigned_abs() {
                            view.pane.write(key);
                        }
                    } else {
                        view.pane.term.lock().scroll_display(Scroll::Delta(lines));
                        view.cache.clear();
                    }
                }
                Task::none()
            }
            Message::SelectFrom(id, column, row, side) => {
                if let Some((tab, index)) = self.find(id) {
                    self.tabs[tab].focused = index;
                    let view = &mut self.tabs[tab].panes[index];
                    let (columns, lines) = (view.pane.columns, view.pane.lines);
                    let mut term = view.pane.term.lock();
                    let offset = term.grid().display_offset();
                    term.selection = Some(Selection::new(
                        SelectionType::Simple,
                        grid::grid_point(column, row, offset, columns, lines),
                        side,
                    ));
                    drop(term);
                    view.cache.clear();
                }
                Task::none()
            }
            Message::SelectTo(id, column, row, side) => {
                if let Some(view) = self.view_mut(id) {
                    let (columns, lines) = (view.pane.columns, view.pane.lines);
                    let mut term = view.pane.term.lock();
                    let offset = term.grid().display_offset();
                    if let Some(selection) = term.selection.as_mut() {
                        selection.update(grid::grid_point(column, row, offset, columns, lines), side);
                    }
                    drop(term);
                    view.cache.clear();
                }
                Task::none()
            }
            Message::SelectDone(id) => {
                // A press without a drag selects nothing.
                if let Some(view) = self.view_mut(id) {
                    let mut term = view.pane.term.lock();
                    if term
                        .selection
                        .as_ref()
                        .is_some_and(|selection| selection.is_empty())
                    {
                        term.selection = None;
                    }
                    drop(term);
                    view.cache.clear();
                }
                Task::none()
            }
            Message::Pasted(Some(text)) => {
                if let Some(view) = self.focused_mut() {
                    let bracketed = view.pane.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
                    // Escape characters in what is pasted cannot end the bracket early.
                    let text = text.replace('\x1b', "");
                    if bracketed {
                        view.pane.write(format!("\x1b[200~{text}\x1b[201~").as_bytes());
                    } else {
                        view.pane
                            .write(text.replace("\r\n", "\r").replace('\n', "\r").as_bytes());
                    }
                }
                Task::none()
            }
            Message::Pasted(None) => Task::none(),
            Message::NewTab => {
                let folder = self.current_folder();
                self.open_tab(folder);
                Task::none()
            }
            Message::SelectTab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                }
                Task::none()
            }
            Message::CloseTab(index) => {
                if index < self.tabs.len() {
                    self.tabs.remove(index);
                    if self.tabs.is_empty() {
                        return iced::exit();
                    }
                    self.active = self.active.min(self.tabs.len() - 1);
                }
                Task::none()
            }
            Message::Split => {
                let folder = self.current_folder();
                let Some(tab) = self.tabs.get(self.active) else {
                    return Task::none();
                };
                if tab.panes.len() >= MOST_PANES {
                    return Task::none();
                }
                let width = self.body().width / (tab.panes.len() + 1) as f32;
                if let Some(view) = self.spawn(folder, width) {
                    let tab = &mut self.tabs[self.active];
                    tab.panes.push(view);
                    tab.focused = tab.panes.len() - 1;
                    tab.split = 0.5;
                    self.resize_all();
                }
                Task::none()
            }
            Message::Resized(size) => {
                self.size = size;
                self.resize_all();
                Task::none()
            }
            Message::DividerPress => {
                self.dragging = true;
                Task::none()
            }
            Message::DividerMove(point) => {
                if self.dragging {
                    let width = self.body().width;
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        tab.split = (point.x / width).clamp(0.2, 0.8);
                    }
                }
                Task::none()
            }
            Message::DividerRelease => {
                // The shells hear of their new size once, when the divider is let go.
                self.dragging = false;
                self.resize_all();
                Task::none()
            }
            Message::Explain(id) => self.explain(id),
            Message::Answered(id, result) => {
                if let Some(failure) = self.view_mut(id).and_then(|view| view.failure.as_mut()) {
                    if failure.card == Card::Waiting {
                        failure.card = match result {
                            Ok(reply) => Card::Answer(reply.text),
                            Err(error) => Card::Failed(error.to_string()),
                        };
                    }
                }
                if let Some(view) = self.view_mut(id) {
                    view.cache.clear();
                }
                Task::none()
            }
            Message::Dismiss(id) => {
                if let Some(view) = self.view_mut(id) {
                    view.failure = None;
                    view.cache.clear();
                }
                Task::none()
            }
        }
    }

    fn pane_event(&mut self, id: u64, event: pane::Event) -> Task<Message> {
        if event == pane::Event::Exited {
            let Some((tab, index)) = self.find(id) else {
                return Task::none();
            };
            self.tabs[tab].panes.remove(index);
            if self.tabs[tab].panes.is_empty() {
                self.tabs.remove(tab);
                if self.tabs.is_empty() {
                    return iced::exit();
                }
                self.active = self.active.min(self.tabs.len() - 1);
            } else {
                let last = self.tabs[tab].panes.len() - 1;
                let focused = &mut self.tabs[tab].focused;
                *focused = (*focused).min(last);
            }
            self.resize_all();
            return Task::none();
        }
        let Some(view) = self.view_mut(id) else {
            return Task::none();
        };
        match event {
            pane::Event::Output => {
                view.pane
                    .pending
                    .store(false, std::sync::atomic::Ordering::Release);
                view.cache.clear();
            }
            pane::Event::Title(title) => view.pane.title = title.chars().take(80).collect(),
            pane::Event::Started => {
                view.pane.integrated = true;
                view.pane.running = true;
                view.failure = None;
                view.cache.clear();
            }
            pane::Event::Finished { command, code } => {
                view.pane.integrated = true;
                // A command interrupted with Ctrl+C (130) did not fail.
                if view.pane.running && code != 0 && code != 130 {
                    view.failure = Some(Failure {
                        command,
                        code,
                        card: Card::Offer,
                    });
                }
                view.pane.running = false;
                view.cache.clear();
            }
            pane::Event::Folder(folder) => {
                view.pane.integrated = true;
                view.pane.folder = Some(folder);
            }
            pane::Event::Bell | pane::Event::Exited => {}
        }
        Task::none()
    }

    /// A key: the Terminal's shortcuts, else the bytes the key sends to the shell.
    fn key(&mut self, key: Key, modifiers: Modifiers, text: Option<String>) -> Task<Message> {
        let letter = match key.as_ref() {
            Key::Character(letter) => letter.to_lowercase(),
            _ => String::new(),
        };
        let both = modifiers.control() && modifiers.shift();
        match (key.as_ref(), letter.as_str()) {
            (_, "t") if both => return self.perform(Message::NewTab),
            (_, "d") if both => return self.perform(Message::Split),
            (_, "w") if both => return self.close_focused(),
            (_, "c") if both => {
                let text = self
                    .focused_mut()
                    .and_then(|view| view.pane.term.lock().selection_to_string());
                return match text {
                    Some(text) if !text.is_empty() => iced::clipboard::write(text),
                    _ => Task::none(),
                };
            }
            (_, "v") if both => return iced::clipboard::read().map(Message::Pasted),
            // Amity explains the failed command of the pane with the keyboard.
            (_, "e") if both => {
                let id = self
                    .focused_mut()
                    .filter(|view| view.failure.is_some())
                    .map(|view| view.pane.id);
                return id.map_or_else(Task::none, |id| self.explain(id));
            }
            (Key::Named(Named::Tab), _) if modifiers.control() || modifiers.command() => {
                let count = self.tabs.len().max(1);
                self.active = if modifiers.shift() {
                    (self.active + count - 1) % count
                } else {
                    (self.active + 1) % count
                };
                return Task::none();
            }
            (Key::Named(Named::PageDown), _) if modifiers.control() => {
                self.active = (self.active + 1) % self.tabs.len().max(1);
                return Task::none();
            }
            (Key::Named(Named::PageUp), _) if modifiers.control() => {
                let count = self.tabs.len().max(1);
                self.active = (self.active + count - 1) % count;
                return Task::none();
            }
            (Key::Named(named @ (Named::ArrowLeft | Named::ArrowRight)), _)
                if modifiers.alt() && modifiers.shift() =>
            {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let count = tab.panes.len();
                    tab.focused = if named == Named::ArrowLeft {
                        (tab.focused + count - 1) % count
                    } else {
                        (tab.focused + 1) % count
                    };
                }
                return Task::none();
            }
            (Key::Named(named @ (Named::PageUp | Named::PageDown)), _) if modifiers.shift() => {
                if let Some(view) = self.focused_mut() {
                    let page = view.pane.lines as i32 - 1;
                    view.pane
                        .term
                        .lock()
                        .scroll_display(Scroll::Delta(if named == Named::PageUp { page } else { -page }));
                    view.cache.clear();
                }
                return Task::none();
            }
            _ => {}
        }
        let Some(view) = self.focused_mut() else {
            return Task::none();
        };
        let application_cursor = view.pane.term.lock().mode().contains(TermMode::APP_CURSOR);
        if let Some(bytes) = pane::encode_key(&key, modifiers, text.as_deref(), application_cursor) {
            {
                // Typing shows the newest lines and lets go of the selection.
                let mut term = view.pane.term.lock();
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            }
            view.pane.write(&bytes);
            view.cache.clear();
        }
        Task::none()
    }

    fn close_focused(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return Task::none();
        };
        if tab.panes.len() > 1 {
            tab.panes.remove(tab.focused);
            tab.focused = tab.focused.min(tab.panes.len() - 1);
            self.resize_all();
            Task::none()
        } else {
            self.perform(Message::CloseTab(self.active))
        }
    }

    /// Sends the failed command, its status, folder and the screen's last lines to Amity.
    fn explain(&mut self, id: u64) -> Task<Message> {
        let Some(view) = self.view_mut(id) else {
            return Task::none();
        };
        let Some(failure) = view.failure.as_mut() else {
            return Task::none();
        };
        failure.card = Card::Waiting;
        let mut lines = view.pane.screen_text();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        let tail = lines[lines.len().saturating_sub(40)..].join("\n");
        let folder = view.pane.folder.clone();
        let mut request = amityd::Request::new(format!(
            "A command failed in a terminal with exit status {}{}. Explain why, and how to fix it.\n\n$ {}\n{}",
            failure.code,
            folder.as_ref().map(|folder| format!(" in {}", folder.display())).unwrap_or_default(),
            failure.command,
            tail
        ));
        request.folder = folder;
        view.cache.clear();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(amityd::provider().ask(&request));
                });
                receiver.await.unwrap_or(Err(amityd::Error::Offline))
            },
            move |result| Message::Answered(id, result),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let content = column![
            self.title_bar(),
            separator_line(),
            self.panes(),
            status_line(),
            self.status()
        ];
        window::frame(content, Message::Window)
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(0).align_y(Alignment::End);
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = index == self.active;
            let mut inside = row![
                icon(
                    Icon::Terminal,
                    12.0,
                    if active {
                        theme::accent_mid()
                    } else {
                        Color::from_rgb8(0x93, 0xC5, 0xFD)
                    }
                ),
                label(tab_name(tab), typography::BODY.size(15.0, 20.0))
                    .color(if active { theme::text() } else { theme::body() })
                    .wrapping(Wrapping::None),
            ]
            .spacing(8.5)
            .align_y(Alignment::Center);
            if active {
                inside = inside.push(
                    pressable(icon(Icon::X, 11.0, theme::body()))
                        .width(20)
                        .height(20)
                        .center()
                        .on_press(Message::CloseTab(index))
                        .style(|status| {
                            if status.hovered {
                                Appearance::filled(theme::hover_fill(), 5.0)
                            } else {
                                Appearance::clear(5.0)
                            }
                        }),
                );
            }
            tabs = tabs.push(
                pressable(inside)
                    .height(TITLE_BAR - TAB_TOP)
                    .padding(Padding {
                        left: 14.5,
                        right: if active { 12.0 } else { 16.0 },
                        ..Padding::ZERO
                    })
                    .align_y(iced::alignment::Vertical::Center)
                    .on_press(Message::SelectTab(index))
                    .style(move |status| {
                        let mut look = if active {
                            Appearance::filled(grid::BACKGROUND, 0.0)
                        } else if status.hovered {
                            Appearance::filled(theme::hover_fill(), 0.0)
                        } else {
                            Appearance::clear(0.0)
                        };
                        look.border.radius = iced::border::Radius {
                            top_left: 9.0,
                            top_right: 9.0,
                            bottom_right: 0.0,
                            bottom_left: 0.0,
                        };
                        look
                    }),
            );
        }
        let plus = pressable(icon(Icon::Plus, 15.0, theme::body()))
            .width(32)
            .height(32)
            .center()
            .on_press(Message::NewTab)
            .style(|status| {
                if status.hovered {
                    Appearance::filled(theme::hover_fill(), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            });
        // Split, minimize and close, 34 apart (screenshot 17).
        let control = |symbol: Icon, size: f32, press: Message, danger: bool| {
            pressable(icon(symbol, size, theme::body()))
                .width(34)
                .height(28)
                .center()
                .on_press(press)
                .style(move |status| {
                    if status.hovered || status.pressed {
                        let wash = if danger {
                            Color {
                                a: 0.22,
                                ..theme::danger()
                            }
                        } else {
                            theme::hover_fill()
                        };
                        Appearance::filled(wash, 6.0)
                    } else {
                        Appearance::clear(6.0)
                    }
                })
        };
        let bar = row![
            container(tabs)
                .padding(Padding {
                    left: 10.0,
                    ..Padding::ZERO
                })
                .height(TITLE_BAR)
                .align_y(iced::alignment::Vertical::Bottom),
            container(plus).padding(Padding {
                left: 6.0,
                ..Padding::ZERO
            }),
            mouse_area(container(space()).width(Length::Fill).height(TITLE_BAR))
                .on_press(Message::Window(WindowAction::Move))
                .on_double_click(Message::Window(WindowAction::ToggleMaximize)),
            control(Icon::Columns, 13.5, Message::Split, false),
            control(Icon::Minus, 14.0, Message::Window(WindowAction::Minimize), false),
            control(Icon::X, 15.0, Message::Window(WindowAction::Close), true),
        ]
        .align_y(Alignment::Center)
        .padding(Padding {
            right: 7.0,
            ..Padding::ZERO
        });
        container(bar)
            .width(Length::Fill)
            .height(TITLE_BAR)
            .style(|_| container::Style {
                background: Some(Background::Color(theme::raised())),
                border: Border {
                    radius: window::top_radius(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    fn panes(&self) -> Element<'_, Message> {
        let Some(tab) = self.tabs.get(self.active) else {
            let words = self
                .problem
                .clone()
                .unwrap_or_else(|| "No shell is running.".to_owned());
            return container(label(words, typography::BODY).color(theme::muted()))
                .center(Length::Fill)
                .style(|_| filled(grid::BACKGROUND))
                .into();
        };
        let height = self.body().height;
        let widths = self.widths(tab);
        let mut panes = row![].height(height);
        for (index, (view, width)) in tab.panes.iter().zip(widths).enumerate() {
            if index > 0 {
                let divider = container(space().width(1).height(Length::Fill))
                    .style(|_| filled(Color::from_rgb8(0x1C, 0x1B, 0x2B)));
                // The divider of two panes is dragged to share the width differently.
                panes = panes.push(if tab.panes.len() == 2 {
                    Element::from(
                        mouse_area(container(divider).padding(Padding {
                            left: 0.0,
                            right: 0.0,
                            ..Padding::ZERO
                        }))
                        .interaction(iced::mouse::Interaction::ResizingHorizontally)
                        .on_press(Message::DividerPress),
                    )
                } else {
                    divider.into()
                });
            }
            panes = panes.push(self.pane(view, index == tab.focused, width, height));
        }
        let mut layers = stack![panes].width(Length::Fill).height(height);
        if self.dragging {
            layers = layers.push(
                mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
                    .interaction(iced::mouse::Interaction::ResizingHorizontally)
                    .on_move(Message::DividerMove)
                    .on_release(Message::DividerRelease),
            );
        }
        layers.into()
    }

    /// A pane: its grid, and Amity's card over it when its last command failed.
    fn pane<'a>(
        &'a self,
        view: &'a PaneView,
        focused: bool,
        width: f32,
        height: f32,
    ) -> Element<'a, Message> {
        let card_height = match view.failure.as_ref().map(|failure| &failure.card) {
            Some(Card::Answer(_)) => ANSWER_CARD,
            Some(_) => CARD,
            None => 0.0,
        };
        let cursor_row = view.failure.as_ref().and(view.pane.cursor_row());
        let lift = cursor_row.map(|row| (row, card_height + 20.0));
        let grid = canvas(grid::Grid {
            pane: &view.pane,
            cache: &view.cache,
            focused,
            lift,
            on_pointer: pointer_message,
            metrics: grid::Metrics::TERMINAL,
        })
        .width(width)
        .height(height);
        let mut layers = stack![grid].width(width).height(height);
        if let (Some(failure), Some(row)) = (&view.failure, cursor_row) {
            let top = (grid::PAD_Y + row as f32 * CELL_HEIGHT - card_height - 10.0).max(8.0);
            layers = layers.push(
                container(card(
                    view.pane.id,
                    failure,
                    width - 2.0 * CARD_MARGIN,
                    card_height,
                ))
                .padding(Padding {
                    top,
                    left: CARD_MARGIN,
                    ..Padding::ZERO
                })
                .width(Length::Fill)
                .height(Length::Fill),
            );
        }
        layers.into()
    }

    fn status(&self) -> Element<'_, Message> {
        let style = typography::BODY.size(13.0, 18.0);
        let tab = self.tabs.get(self.active);
        let focused = tab.and_then(|tab| tab.panes.get(tab.focused));
        let count = tab.map_or(0, |tab| tab.panes.len());
        let mut left = row![].spacing(18).align_y(Alignment::Center);
        if let Some(view) = focused {
            left = left.push(label(view.pane.shell.clone(), style).color(theme::muted()));
        }
        left = left.push(label("UTF-8", style).color(theme::muted()));
        left = left.push(
            label(
                format!("{count} {}", if count == 1 { "pane" } else { "panes" }),
                style,
            )
            .color(theme::muted()),
        );
        let mut bar = row![left, space().width(Length::Fill)].align_y(Alignment::Center);
        if focused.is_some_and(|view| view.pane.integrated) {
            bar = bar.push(
                row![
                    amity_ui::controls::dot(theme::success(), 7.0),
                    label("Amity watching for errors", style).color(theme::muted())
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        container(bar)
            .width(Length::Fill)
            .height(STATUS_BAR)
            .center_y(STATUS_BAR)
            .padding(Padding {
                left: 14.5,
                right: 14.5,
                ..Padding::ZERO
            })
            .style(|_| container::Style {
                background: Some(Background::Color(theme::raised())),
                border: Border {
                    radius: window::bottom_radius(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    /// For the tests that type at the Terminal: what it shows of itself is written to the
    /// file `AMITY_TERMINAL_STATE_FILE` names, after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_TERMINAL_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "active": self.active,
            "tabs": self.tabs.iter().map(|tab| serde_json::json!({
                "name": tab_name(tab),
                "focused": tab.focused,
                "split": tab.split,
                "panes": tab.panes.iter().map(|view| serde_json::json!({
                    "shell": view.pane.shell,
                    "folder": view.pane.folder,
                    "columns": view.pane.columns,
                    "lines": view.pane.lines,
                    "integrated": view.pane.integrated,
                    "running": view.pane.running,
                    "screen": view.pane.screen_text(),
                    "failure": view.failure.as_ref().map(|failure| serde_json::json!({
                        "command": failure.command,
                        "code": failure.code,
                        "card": match &failure.card {
                            Card::Offer => serde_json::json!("offer"),
                            Card::Waiting => serde_json::json!("waiting"),
                            Card::Answer(text) => serde_json::json!({"answer": text}),
                            Card::Failed(problem) => serde_json::json!({"failed": problem}),
                        },
                    })),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "problem": self.problem,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// A tab's name: its folder's, else the title programs gave, else the shell's.
fn tab_name(tab: &Tab) -> String {
    let Some(view) = tab.panes.get(tab.focused) else {
        return "Terminal".to_owned();
    };
    view.pane
        .folder
        .as_deref()
        .and_then(|folder| folder.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .or_else(|| (!view.pane.title.is_empty()).then(|| view.pane.title.clone()))
        .unwrap_or_else(|| view.pane.shell.clone())
}

/// Amity's card: what failed, Explain and Dismiss; then Amity's answer.
fn card<'a>(id: u64, failure: &'a Failure, width: f32, height: f32) -> Element<'a, Message> {
    let words = typography::BODY.size(15.0, 21.0);
    let code_words = typography::CODE.size(14.0, 21.0);
    let lead: iced::widget::text::Rich<'a, (), Message> = iced::widget::rich_text![
        iced::widget::span("Amity: ")
            .font(font(typography::LABEL_STRONG.size(15.0, 21.0)))
            .color(theme::text()),
        iced::widget::span(failure.command.clone())
            .font(font(code_words))
            .color(Color::from_rgb8(0xC4, 0xB5, 0xFD)),
        iced::widget::span(format!(" failed with exit status {}.", failure.code))
            .font(font(words))
            .color(Color::from_rgb8(0xE4, 0xE1, 0xF7)),
    ]
    .size(15.0)
    .line_height(iced::widget::text::LineHeight::Absolute(21.0.into()))
    .width(Length::Fill);
    let button = |words: &'static str, primary: bool, press: Message| {
        pressable(
            label(words, typography::BODY.weight(500).size(15.0, 20.0)).color(if primary {
                theme::on_accent()
            } else {
                theme::text()
            }),
        )
        .height(34)
        .padding(Padding::from([0.0, 18.0]))
        .center()
        .on_press(press)
        .style(move |status| {
            if primary {
                Appearance::filled(
                    if status.hovered {
                        theme::accent_mid()
                    } else {
                        theme::accent_action()
                    },
                    9.0,
                )
            } else {
                Appearance {
                    background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                    border: Border {
                        color: Color::from_rgb8(0x38, 0x36, 0x52),
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..Appearance::clear(9.0)
                }
            }
        })
    };
    let body: Element<'a, Message> = match &failure.card {
        Card::Offer => row![
            emblem(19.0),
            lead,
            row![
                button("Explain", true, Message::Explain(id)),
                button("Dismiss", false, Message::Dismiss(id))
            ]
            .spacing(12),
        ]
        .spacing(15)
        .align_y(Alignment::Center)
        .into(),
        Card::Waiting => row![
            emblem(19.0),
            label("Asking Amity…", words).color(theme::muted()),
            space().width(Length::Fill),
            button("Dismiss", false, Message::Dismiss(id)),
        ]
        .spacing(15)
        .align_y(Alignment::Center)
        .into(),
        Card::Answer(text) => column![
            row![emblem(19.0), lead, button("Dismiss", false, Message::Dismiss(id))]
                .spacing(15)
                .align_y(Alignment::Center),
            scrollable(
                label(text.clone(), typography::BODY.size(14.0, 21.0))
                    .color(Color::from_rgb8(0xE4, 0xE1, 0xF7))
            )
            .height(Length::Fill)
            .style(amity_ui::scroll::style),
        ]
        .spacing(10)
        .into(),
        Card::Failed(problem) => row![
            emblem(19.0),
            label(problem.clone(), words)
                .color(theme::warning())
                .width(Length::Fill),
            button("Dismiss", false, Message::Dismiss(id)),
        ]
        .spacing(15)
        .align_y(Alignment::Center)
        .into(),
    };
    container(body)
        .width(width)
        .height(height)
        .padding(Padding {
            top: 12.0,
            right: 16.0,
            bottom: 12.0,
            left: 16.0,
        })
        .align_y(iced::alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x18, 0x12, 0x34))),
            border: Border {
                color: Color::from_rgb8(0x51, 0x42, 0x83),
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn separator_line<'a>() -> Element<'a, Message> {
    container(space().height(1).width(Length::Fill))
        .style(|_| filled(Color::from_rgb8(0x23, 0x22, 0x3E)))
        .into()
}

fn status_line<'a>() -> Element<'a, Message> {
    container(space().height(1).width(Length::Fill))
        .style(|_| filled(Color::from_rgb8(0x20, 0x1F, 0x3C)))
        .into()
}

/// Keys go to the Terminal wherever the pointer is.
fn keys(event: iced::Event, _status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key, modifiers, text, ..
        }) => Some(Message::Key(key, modifiers, text.map(|text| text.to_string()))),
        _ => None,
    }
}
