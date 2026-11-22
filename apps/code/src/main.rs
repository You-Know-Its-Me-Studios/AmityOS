//! Amity Code (design screenshot 03): a workspace's code with its explorer, tabs and
//! changed lines, a terminal panel with the problems, Amity's activity and the ports, and
//! beside it Amity, whose proposals (changed files, commands) are done as Settings >
//! Amity allows and can be kept, looked at or undone.
//!
//! `amity-code [FOLDER] [FILE…]`: the workspace is the folder (else the one the program
//! starts in); the files open in tabs.

mod agent;
mod syntax;
mod workspace;

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use alacritty_terminal::{
    grid::Scroll,
    selection::{Selection, SelectionType},
    term::TermMode,
};
use amity_config::{Allowance, Settings as _};
use amity_terminal::{
    grid,
    pane::{self, Pane, CELL_WIDTH},
};
use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, Controls, WindowAction},
};
use iced::{
    keyboard::{self, key::Named, Key, Modifiers},
    widget::{
        canvas, column, container, mouse_area, row, scrollable, space, stack, text::Wrapping, text_editor,
        text_input, Column,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Size, Subscription, Task,
};

use agent::{Ask, Next, Outcome, Step, Turn};
use syntax::Language;
use workspace::Problem;

const APP_ID: &str = "org.amityos.Code";
const EDITOR_ID: &str = "code-editor";
const EDITOR_SCROLL: &str = "code-scroll";
const COMPOSER_ID: &str = "code-composer";
/// No widget has this id: focusing it takes the keyboard from the editor and the composer.
const NOWHERE_ID: &str = "code-nowhere";
// Measured on screenshot 03.
const WIDTH: f32 = 1416.0;
const HEIGHT: f32 = 799.0;
const AMITY_WIDTH: f32 = 452.0;
const GAP: f32 = 13.0;
const TITLE_BAR: f32 = 40.0;
const EXPLORER: f32 = 226.0;
const TABS: f32 = 36.0;
const PANEL: f32 = 197.0;
const PANEL_TABS: f32 = 35.5;
const STATUS_BAR: f32 = 26.0;
const LINE: f32 = 22.0;
const CODE_SIZE: f32 = 13.0;
const GUTTER: f32 = 51.0;
const CODE_GAP: f32 = 18.0;
const CODE_TOP: f32 = 13.0;
const TERMINAL: grid::Metrics = grid::Metrics {
    pad_x: 14.5,
    pad_y: 9.5,
    cell_height: 20.0,
};

const CARD: Color = Color::from_rgb8(0x0E, 0x0D, 0x22);
const SIDE: Color = Color::from_rgb8(0x0B, 0x0A, 0x1C);
const BAR: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const BAR_LINE: Color = Color::from_rgb8(0x23, 0x22, 0x3E);
const DIVIDER: Color = Color::from_rgb8(0x19, 0x18, 0x29);
const STATUS_LINE: Color = Color::from_rgb8(0x20, 0x1F, 0x3C);
const EDGE: Color = Color::from_rgb8(0x43, 0x39, 0x6D);
const AMITY_EDGE: Color = Color::from_rgb8(0x27, 0x25, 0x3A);
const AMITY_FILL: Color = Color::from_rgb8(0x0F, 0x0D, 0x24);
const CHOSEN: Color = Color::from_rgb8(0x24, 0x1A, 0x47);
const NUMBER: Color = Color::from_rgb8(0x5E, 0x5A, 0x85);
const CHANGED: Color = Color::from_rgb8(0x14, 0x22, 0x2B);
const ADDED: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);
const REMOVED: Color = Color::from_rgb8(0xFC, 0xA5, 0xA5);
const LILAC: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const BUBBLE: Color = Color::from_rgb8(0x4C, 0x1D, 0x95);
const STEPS: Color = Color::from_rgb8(0x19, 0x15, 0x2E);
const STEPS_EDGE: Color = Color::from_rgb8(0x2A, 0x26, 0x40);
const ASK_FILL: Color = Color::from_rgb8(0x23, 0x1A, 0x28);
const ASK_EDGE: Color = Color::from_rgb8(0x84, 0x64, 0x25);
const AMBER: Color = Color::from_rgb8(0xFC, 0xD3, 0x4D);
const COMMAND_FILL: Color = Color::from_rgb8(0x17, 0x10, 0x1A);
const FIELD: Color = Color::from_rgb8(0x1E, 0x1A, 0x34);
const FIELD_EDGE: Color = Color::from_rgb8(0x2D, 0x29, 0x45);
const CHIP: Color = Color::from_rgb8(0x1F, 0x1B, 0x35);
const OUTLINE: Color = Color::from_rgb8(0x3A, 0x36, 0x55);
const PLACEHOLDER: Color = Color::from_rgb8(0x75, 0x75, 0x75);

fn main() -> iced::Result {
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    settings.min_size = Some(Size::new(900.0, 560.0));
    let mut application = iced::application(Code::new, Code::update, Code::view)
        .title(Code::title)
        .subscription(Code::subscription)
        .theme(|_: &Code| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// An open file.
struct Tab {
    path: PathBuf,
    name: String,
    content: text_editor::Content,
    saved: String,
    modified: bool,
    /// Lines new or changed since the last commit (Git).
    changed: BTreeSet<usize>,
    language: Language,
    /// A diff of Amity's changes, which is only looked at.
    review: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Editor,
    Terminal,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Terminal,
    Problems,
    Output,
    Ports,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Row(usize),
    Tab(usize),
    CloseTab(usize),
    Edit(text_editor::Action),
    Scrolled(scrollable::Viewport),
    Panel(Panel),
    Pane(pane::Event),
    Pointer(grid::Pointer),
    Key(Key, Modifiers, Option<String>, bool),
    Tick,
    Problem(usize),
    Composer(String),
    Send,
    Answered(usize, Result<amityd::Reply, amityd::Error>),
    AttachFile,
    AttachTerminal,
    AgentMode,
    AllowOnce,
    AllowAlways,
    Deny,
    Keep,
    Review,
    Undo,
    NewConversation,
    History,
    Resized(Size),
}

struct Code {
    root: PathBuf,
    name: String,
    branch: Option<String>,
    open: HashSet<PathBuf>,
    rows: Vec<workspace::Row>,
    tabs: Vec<Tab>,
    active: usize,
    scroll: f32,
    view_height: f32,
    pane: Option<Pane>,
    pane_cache: canvas::Cache,
    pane_problem: Option<String>,
    panel: Panel,
    focus: Focus,
    ports: Vec<u16>,
    problems: Vec<Problem>,
    output: Vec<String>,
    files: usize,
    settings: amity_config::Amity,
    amity: amityd::Status,
    turns: Vec<Turn>,
    /// How many of the turns are earlier ones (shown only with the history).
    earlier: usize,
    history: bool,
    composer: String,
    attach_file: bool,
    attach_terminal: bool,
    agent_mode: bool,
    size: Size,
    notice: Option<String>,
}

fn pointer_message(_pane: u64, pointer: grid::Pointer) -> Message {
    Message::Pointer(pointer)
}

impl Code {
    fn new() -> (Code, Task<Message>) {
        let mut arguments = std::env::args().skip(1);
        let root = arguments
            .next()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("/"));
        let root = root.canonicalize().unwrap_or(root);
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let turns = agent::load(&root);
        let mut code = Code {
            branch: workspace::branch(&root),
            files: workspace::file_count(&root),
            name,
            open: HashSet::new(),
            rows: Vec::new(),
            tabs: Vec::new(),
            active: 0,
            scroll: 0.0,
            view_height: 400.0,
            pane: None,
            pane_cache: canvas::Cache::new(),
            pane_problem: None,
            panel: Panel::Terminal,
            focus: Focus::Editor,
            ports: Vec::new(),
            problems: Vec::new(),
            output: Vec::new(),
            settings: amity_config::Amity::load(),
            amity: amityd::provider().status(),
            earlier: turns.len(),
            turns,
            history: false,
            composer: String::new(),
            attach_file: true,
            attach_terminal: false,
            agent_mode: true,
            size: Size::new(WIDTH, HEIGHT),
            notice: None,
            root,
        };
        for file in arguments.map(PathBuf::from) {
            let path = if file.is_absolute() {
                file
            } else {
                code.root.join(file)
            };
            code.open_file(&path);
        }
        if code.tabs.is_empty() {
            // The workspace's first file that is not a folder, to start from.
            if let Some((path, _)) = workspace::entries(&code.root)
                .into_iter()
                .find(|(_, folder)| !folder)
            {
                code.open_file(&path);
            }
        }
        code.refresh_rows();
        let (columns, lines) = code.terminal_cells();
        match Pane::spawn(1, Some(code.root.clone()), columns, lines) {
            Ok(pane) => code.pane = Some(pane),
            Err(problem) => code.pane_problem = Some(format!("The shell could not be started: {problem}")),
        }
        code.read_output();
        code.write_state();
        (code, iced::widget::operation::focus(EDITOR_ID))
    }

    fn title(&self) -> String {
        format!("Amity Code — {}", self.name)
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(pane::events).map(|(_, event)| Message::Pane(event)),
            iced::event::listen_with(keys),
            iced::window::resize_events().map(|(_, size)| Message::Resized(size)),
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick),
        ])
    }

    /// The editor column's width: the code card less the explorer.
    fn editor_width(&self) -> f32 {
        (self.size.width - AMITY_WIDTH - GAP - 2.0 - EXPLORER - 1.0).max(200.0)
    }

    fn terminal_size(&self) -> Size {
        Size::new(self.editor_width(), PANEL - PANEL_TABS - 1.0)
    }

    fn terminal_cells(&self) -> (usize, usize) {
        let size = self.terminal_size();
        (
            ((size.width - 2.0 * TERMINAL.pad_x) / CELL_WIDTH)
                .floor()
                .max(2.0) as usize,
            ((size.height - TERMINAL.pad_y) / TERMINAL.cell_height)
                .floor()
                .max(1.0) as usize,
        )
    }

    fn refresh_rows(&mut self) {
        self.rows = workspace::rows(&self.root, &self.open);
    }

    fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// Opens a file in a tab (or goes to its tab), and shows it in the explorer.
    fn open_file(&mut self, path: &Path) -> bool {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path && !tab.review) {
            self.active = index;
            return true;
        }
        let text = match std::fs::read(path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    self.notice = Some(format!("{} is not text.", path.display()));
                    return false;
                }
            },
            Err(problem) => {
                self.notice = Some(format!("{} could not be opened: {problem}", path.display()));
                return false;
            }
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.tabs.push(Tab {
            changed: workspace::changed_lines(&self.root, path),
            language: Language::of(&name),
            content: text_editor::Content::with_text(&text),
            saved: text,
            modified: false,
            path: path.to_path_buf(),
            name,
            review: false,
        });
        self.active = self.tabs.len() - 1;
        for folder in workspace::ancestors(&self.root, path) {
            self.open.insert(folder);
        }
        self.scroll = 0.0;
        true
    }

    fn save(&mut self) -> Task<Message> {
        let root = self.root.clone();
        let Some(tab) = self.tabs.get_mut(self.active).filter(|tab| !tab.review) else {
            return Task::none();
        };
        let text = tab.content.text();
        match agent::write_whole(&tab.path, &text) {
            Ok(()) => {
                tab.saved = text;
                tab.modified = false;
                tab.changed = workspace::changed_lines(&root, &tab.path);
                self.notice = None;
            }
            Err(problem) => self.notice = Some(format!("{} could not be saved: {problem}", tab.name)),
        }
        self.files = workspace::file_count(&self.root);
        Task::none()
    }

    /// Reads a file again after Amity changed it (when it was not changed here).
    fn reload(&mut self, path: &Path) {
        let root = self.root.clone();
        for tab in self.tabs.iter_mut().filter(|tab| tab.path == path && !tab.review) {
            if tab.modified {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(path) {
                tab.content = text_editor::Content::with_text(&text);
                tab.saved = text;
                tab.changed = workspace::changed_lines(&root, path);
            }
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Row(index) => {
                let Some(row) = self.rows.get(index).cloned() else {
                    return Task::none();
                };
                if row.folder {
                    if !self.open.remove(&row.path) {
                        self.open.insert(row.path);
                    }
                    self.refresh_rows();
                    Task::none()
                } else {
                    self.open_file(&row.path);
                    self.refresh_rows();
                    self.focus = Focus::Editor;
                    iced::widget::operation::focus(EDITOR_ID)
                }
            }
            Message::Tab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    self.scroll = 0.0;
                }
                self.focus = Focus::Editor;
                iced::widget::operation::focus(EDITOR_ID)
            }
            Message::CloseTab(index) => {
                if index < self.tabs.len() {
                    if self.tabs[index].modified {
                        self.notice = Some(format!(
                            "{} has changes that are not saved: save it (Ctrl+S) before closing it.",
                            self.tabs[index].name
                        ));
                        return Task::none();
                    }
                    self.tabs.remove(index);
                    if self.active >= self.tabs.len() {
                        self.active = self.tabs.len().saturating_sub(1);
                    }
                }
                Task::none()
            }
            Message::Edit(action) => self.edit(action),
            Message::Scrolled(viewport) => {
                self.scroll = viewport.absolute_offset().y;
                self.view_height = viewport.bounds().height;
                Task::none()
            }
            Message::Panel(panel) => {
                self.panel = panel;
                if panel == Panel::Output {
                    self.read_output();
                }
                if panel == Panel::Problems {
                    self.read_problems();
                }
                Task::none()
            }
            Message::Pane(event) => self.pane_event(event),
            Message::Pointer(pointer) => self.pointer(pointer),
            Message::Key(key, modifiers, text, captured) => self.key(key, modifiers, text, captured),
            Message::Tick => {
                if let Some(pane) = &self.pane {
                    self.ports = workspace::ports(pane.shell_pid());
                }
                self.branch = workspace::branch(&self.root);
                self.read_problems();
                self.settings = amity_config::Amity::load();
                Task::none()
            }
            Message::Problem(index) => {
                let Some(problem) = self.problems.get(index).cloned() else {
                    return Task::none();
                };
                let path = if Path::new(&problem.file).is_absolute() {
                    PathBuf::from(&problem.file)
                } else {
                    self.root.join(&problem.file)
                };
                if self.open_file(&path) {
                    self.refresh_rows();
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        tab.content.move_to(text_editor::Cursor {
                            position: text_editor::Position {
                                line: problem.line.saturating_sub(1),
                                column: problem.column.saturating_sub(1),
                            },
                            selection: None,
                        });
                    }
                    self.focus = Focus::Editor;
                    return Task::batch([self.follow(), iced::widget::operation::focus(EDITOR_ID)]);
                }
                Task::none()
            }
            Message::Composer(text) => {
                self.composer = text;
                self.focus = Focus::Other;
                Task::none()
            }
            Message::Send => self.send(),
            Message::Answered(index, result) => {
                let root = self.root.clone();
                let Some(turn) = self.turns.get_mut(index) else {
                    return Task::none();
                };
                match result {
                    Ok(reply) => {
                        turn.answer = Some(Ok(reply.text));
                        turn.queue = if self.agent_mode {
                            reply.proposals
                        } else {
                            Vec::new()
                        };
                    }
                    Err(error) => turn.answer = Some(Err(error.to_string())),
                }
                let _ = root;
                self.advance(index);
                agent::save(&self.root, &self.turns);
                self.read_output();
                Task::none()
            }
            Message::AttachFile => {
                self.attach_file = !self.attach_file;
                Task::none()
            }
            Message::AttachTerminal => {
                self.attach_terminal = !self.attach_terminal;
                Task::none()
            }
            Message::AgentMode => {
                self.agent_mode = !self.agent_mode;
                Task::none()
            }
            Message::AllowOnce | Message::AllowAlways | Message::Deny => self.answer_ask(message),
            Message::Keep => {
                if let Some(turn) = self.turns.last_mut() {
                    turn.changes.clear();
                    turn.outcome = Outcome::Kept;
                }
                agent::save(&self.root, &self.turns);
                Task::none()
            }
            Message::Review => {
                let Some(turn) = self.turns.last() else {
                    return Task::none();
                };
                let text = agent::review(turn);
                self.tabs.retain(|tab| !tab.review);
                self.tabs.push(Tab {
                    path: self.root.join("Amity's changes"),
                    name: "Amity's changes".to_owned(),
                    content: text_editor::Content::with_text(&text),
                    saved: text,
                    modified: false,
                    changed: BTreeSet::new(),
                    language: Language::Plain,
                    review: true,
                });
                self.active = self.tabs.len() - 1;
                self.scroll = 0.0;
                Task::none()
            }
            Message::Undo => {
                let Some(turn) = self.turns.last_mut() else {
                    return Task::none();
                };
                let paths: Vec<PathBuf> = turn.changes.iter().map(|change| change.path.clone()).collect();
                let problems = agent::undo(turn);
                self.notice = (!problems.is_empty()).then(|| problems.join("; "));
                for path in paths {
                    if path.exists() {
                        self.reload(&path);
                    } else {
                        self.tabs.retain(|tab| tab.path != path || tab.modified);
                        self.active = self.active.min(self.tabs.len().saturating_sub(1));
                    }
                }
                self.tabs.retain(|tab| !tab.review);
                self.active = self.active.min(self.tabs.len().saturating_sub(1));
                self.refresh_rows();
                agent::save(&self.root, &self.turns);
                Task::none()
            }
            Message::NewConversation => {
                self.earlier = self.turns.len();
                self.history = false;
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::History => {
                self.history = !self.history;
                Task::none()
            }
            Message::Resized(size) => {
                self.size = size;
                let (columns, lines) = self.terminal_cells();
                if let Some(pane) = &mut self.pane {
                    pane.resize(columns, lines);
                }
                self.pane_cache.clear();
                Task::none()
            }
        }
    }

    fn edit(&mut self, action: text_editor::Action) -> Task<Message> {
        if let text_editor::Action::Scroll { lines } = action {
            return iced::widget::operation::scroll_by(
                EDITOR_SCROLL,
                scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: lines as f32 * LINE,
                },
            );
        }
        self.focus = Focus::Editor;
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return Task::none();
        };
        if tab.review && action.is_edit() {
            return Task::none();
        }
        let edits = action.is_edit();
        tab.content.perform(action);
        if edits {
            tab.modified = tab.content.text() != tab.saved;
        }
        self.follow()
    }

    /// Scrolls so that the cursor's line is in view.
    fn follow(&self) -> Task<Message> {
        let Some(tab) = self.tab() else {
            return Task::none();
        };
        let top = CODE_TOP + tab.content.cursor().position.line as f32 * LINE;
        let wanted = if top < self.scroll {
            top - CODE_TOP
        } else if top + LINE > self.scroll + self.view_height {
            top + LINE + CODE_TOP - self.view_height
        } else {
            return Task::none();
        };
        iced::widget::operation::scroll_to(
            EDITOR_SCROLL,
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(wanted.max(0.0)),
            },
        )
    }

    fn pane_event(&mut self, event: pane::Event) -> Task<Message> {
        let Some(pane) = &mut self.pane else {
            return Task::none();
        };
        match event {
            pane::Event::Output => {
                pane.pending.store(false, std::sync::atomic::Ordering::Release);
                self.pane_cache.clear();
            }
            pane::Event::Started => pane.running = true,
            pane::Event::Finished { command, code } => {
                pane.running = false;
                pane.integrated = true;
                self.read_problems();
                // A command Amity ran has ended: its step says how.
                let ended = self.turns.iter_mut().rev().find_map(|turn| {
                    let index = turn.steps.iter().position(|step| matches!(step, Step::Ran(ran, None) if command.trim().is_empty() || command.trim() == ran.trim() || ran.starts_with(command.trim())))?;
                    turn.steps[index] = match &turn.steps[index] {
                        Step::Ran(ran, None) => Step::Ran(ran.clone(), Some(code)),
                        other => other.clone(),
                    };
                    Some(())
                });
                if ended.is_some() {
                    if let Some(index) = self.turns.len().checked_sub(1) {
                        self.advance(index);
                    }
                    agent::save(&self.root, &self.turns);
                }
            }
            pane::Event::Folder(folder) => pane.folder = Some(folder),
            pane::Event::Title(title) => pane.title = title,
            pane::Event::Exited => {
                // A new shell in place of one that ended.
                let (columns, lines) = self.terminal_cells();
                self.pane = Pane::spawn(1, Some(self.root.clone()), columns, lines).ok();
                self.pane_cache.clear();
            }
            pane::Event::Bell => {}
        }
        Task::none()
    }

    fn pointer(&mut self, pointer: grid::Pointer) -> Task<Message> {
        let took = self.focus != Focus::Terminal;
        self.focus = Focus::Terminal;
        let unfocus = if took {
            iced::widget::operation::focus(NOWHERE_ID)
        } else {
            Task::none()
        };
        let Some(pane) = &self.pane else {
            return unfocus;
        };
        let mut term = pane.term.lock();
        let offset = term.grid().display_offset();
        let (columns, lines) = (pane.columns, pane.lines);
        match pointer {
            grid::Pointer::Scroll(lines) => term.scroll_display(Scroll::Delta(lines)),
            grid::Pointer::SelectFrom(column, row, side) => {
                term.selection = Some(Selection::new(
                    SelectionType::Simple,
                    grid::grid_point(column, row, offset, columns, lines),
                    side,
                ));
            }
            grid::Pointer::SelectTo(column, row, side) => {
                if let Some(selection) = &mut term.selection {
                    selection.update(grid::grid_point(column, row, offset, columns, lines), side);
                }
            }
            grid::Pointer::SelectDone => {
                if term
                    .selection
                    .as_ref()
                    .is_some_and(|selection| selection.is_empty())
                {
                    term.selection = None;
                }
            }
        }
        drop(term);
        self.pane_cache.clear();
        unfocus
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, text: Option<String>, captured: bool) -> Task<Message> {
        let letter = match key.as_ref() {
            Key::Character(letter) => letter.to_lowercase(),
            _ => String::new(),
        };
        // Amity's choices from the keyboard: allow (yes), always, no; keep, review, undo.
        if modifiers.control() && modifiers.shift() {
            let asking = self.turns.last().is_some_and(|turn| turn.asking.is_some());
            let changes = self
                .turns
                .last()
                .is_some_and(|turn| !turn.changes.is_empty() && turn.outcome == Outcome::Open);
            match letter.as_str() {
                "y" if asking => return self.perform(Message::AllowOnce),
                "l" if asking => return self.perform(Message::AllowAlways),
                "n" if asking => return self.perform(Message::Deny),
                "k" if changes => return self.perform(Message::Keep),
                "r" if changes => return self.perform(Message::Review),
                "u" if changes => return self.perform(Message::Undo),
                _ => {}
            }
        }
        if modifiers.control() && !modifiers.shift() {
            match letter.as_str() {
                "s" => return self.save(),
                "w" => return self.perform(Message::CloseTab(self.active)),
                // The terminal panel takes the keyboard, or gives it back.
                "`" | "j" => {
                    self.focus = if self.focus == Focus::Terminal {
                        Focus::Editor
                    } else {
                        Focus::Terminal
                    };
                    self.panel = Panel::Terminal;
                    return iced::widget::operation::focus(if self.focus == Focus::Editor {
                        EDITOR_ID
                    } else {
                        NOWHERE_ID
                    });
                }
                "l" => {
                    self.focus = Focus::Other;
                    return iced::widget::operation::focus(COMPOSER_ID);
                }
                _ => {}
            }
            if matches!(key.as_ref(), Key::Named(Named::PageDown) | Key::Named(Named::Tab))
                && !self.tabs.is_empty()
            {
                self.active = (self.active + 1) % self.tabs.len();
                return Task::none();
            }
            if matches!(key.as_ref(), Key::Named(Named::PageUp)) && !self.tabs.is_empty() {
                self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
                return Task::none();
            }
        }
        if self.focus != Focus::Terminal || captured {
            return Task::none();
        }
        let both = modifiers.control() && modifiers.shift();
        let Some(pane) = &self.pane else {
            return Task::none();
        };
        if both && letter == "c" {
            let text = pane.term.lock().selection_to_string();
            return text
                .filter(|text| !text.is_empty())
                .map_or_else(Task::none, iced::clipboard::write);
        }
        let application_cursor = pane.term.lock().mode().contains(TermMode::APP_CURSOR);
        if let Some(bytes) = pane::encode_key(&key, modifiers, text.as_deref(), application_cursor) {
            {
                let mut term = pane.term.lock();
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            }
            pane.write(&bytes);
            self.pane_cache.clear();
        }
        Task::none()
    }

    fn read_problems(&mut self) {
        if let Some(pane) = &self.pane {
            self.problems = workspace::problems(&pane.screen_text());
        }
    }

    /// Amity's activity in this workspace: the lines of the activity log about it.
    fn read_output(&mut self) {
        let text = amityd::ActivityLog::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let marker = self.root.display().to_string();
        self.output = text
            .lines()
            .filter(|line| line.contains(&marker))
            .rev()
            .take(200)
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
    }

    fn send(&mut self) -> Task<Message> {
        let words = self.composer.trim().to_owned();
        if words.is_empty() {
            return Task::none();
        }
        let mut text = words.clone();
        if self.attach_terminal {
            if let Some(pane) = &self.pane {
                let screen: Vec<String> = pane
                    .screen_text()
                    .into_iter()
                    .filter(|line| !line.is_empty())
                    .collect();
                text.push_str("\n\nThe terminal shows:\n");
                text.push_str(&screen.join("\n"));
            }
        }
        let request = amityd::Request {
            text,
            workspace: Some(self.name.clone()),
            folder: Some(self.root.clone()),
            attachment: self
                .attach_file
                .then(|| self.tab().filter(|tab| !tab.review).map(|tab| tab.path.clone()))
                .flatten(),
            tools: if self.agent_mode {
                vec!["Files".to_owned(), "Terminal".to_owned()]
            } else {
                Vec::new()
            },
        };
        self.turns.push(Turn::new(words));
        let index = self.turns.len() - 1;
        self.composer.clear();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(amityd::provider().ask(&request));
                });
                receiver.await.unwrap_or(Err(amityd::Error::Offline))
            },
            move |result| Message::Answered(index, result),
        )
    }

    /// Carries out a turn's proposals as far as the settings allow.
    fn advance(&mut self, index: usize) {
        let root = self.root.clone();
        let settings = self.settings.clone();
        let pane = self.pane.as_ref();
        let Some(turn) = self.turns.get_mut(index) else {
            return;
        };
        let before = turn.changes.len();
        let next = agent::advance(turn, &root, &settings, |command| {
            if let Some(pane) = pane {
                pane.write(format!("{command}\r").as_bytes());
            }
        });
        let changed: Vec<PathBuf> = turn.changes[before..]
            .iter()
            .map(|change| change.path.clone())
            .collect();
        if matches!(next, Next::Running) {
            self.panel = Panel::Terminal;
        }
        for path in changed {
            self.reload(&path);
        }
        self.refresh_rows();
    }

    fn answer_ask(&mut self, message: Message) -> Task<Message> {
        let root = self.root.clone();
        let Some(index) = self.turns.len().checked_sub(1) else {
            return Task::none();
        };
        let Some(ask) = self.turns[index].asking.take() else {
            return Task::none();
        };
        match (ask, message) {
            (Ask::Command(command), Message::Deny) => self.turns[index]
                .steps
                .push(Step::NotDone(format!("You did not let Amity run {command}"))),
            (Ask::Edit(path, _), Message::Deny) => self.turns[index].steps.push(Step::NotDone(format!(
                "You did not let Amity change {}",
                path.display()
            ))),
            (Ask::Command(command), message) => {
                if matches!(message, Message::AllowAlways) {
                    let program = agent::program(&command);
                    let (mut settings, _) = amity_config::Amity::load_for_writing();
                    if !settings.allowed_programs.contains(&program) {
                        settings.allowed_programs.push(program);
                    }
                    if let Err(problem) = settings.save() {
                        self.notice = Some(format!("Amity's settings could not be saved: {problem}"));
                    }
                    self.settings = settings;
                }
                if let Some(pane) = &self.pane {
                    pane.write(format!("{command}\r").as_bytes());
                }
                self.panel = Panel::Terminal;
                self.turns[index].steps.push(Step::Ran(command, None));
            }
            (Ask::Edit(path, text), _) => {
                agent::apply(&mut self.turns[index], &root, &path, text);
                if let Some(full) = workspace::inside(&root, &path) {
                    self.reload(&full);
                }
            }
        }
        self.advance(index);
        agent::save(&self.root, &self.turns);
        Task::none()
    }

    // ---------------------------------------------------------------- the window

    fn view(&self) -> Element<'_, Message> {
        let code = container(column![
            self.title_bar(),
            rule(BAR_LINE),
            row![self.explorer(), vertical(DIVIDER), self.editor_column()].height(Length::Fill),
            rule(STATUS_LINE),
            self.status()
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(|_| card_style(CARD, EDGE, 14.0));
        let amity = container(self.amity_panel())
            .width(AMITY_WIDTH)
            .height(Length::Fill)
            .padding(1)
            .style(|_| card_style(AMITY_FILL, AMITY_EDGE, 11.0));
        row![code, space().width(GAP), amity].into()
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let mut right = row![].spacing(8).align_y(Alignment::Center);
        if let Some(branch) = &self.branch {
            right = right
                .push(icon(Icon::GitBranch, 15.0, theme::muted()))
                .push(label(branch.clone(), typography::CODE.size(14.0, 18.0)).color(theme::muted()));
        }
        let bar = row![
            space().width(17),
            icon(Icon::Code, 11.0, Color::from_rgb8(0xA7, 0x8B, 0xFA)),
            space().width(12),
            label("Amity Code", typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::text()),
            space().width(12.5),
            label(format!("— {}", self.name), typography::BODY.size(15.0, 20.0))
                .color(theme::muted())
                .wrapping(Wrapping::None),
            mouse_area(container(space()).width(Length::Fill).height(TITLE_BAR))
                .on_press(Message::Window(WindowAction::Move))
                .on_double_click(Message::Window(WindowAction::ToggleMaximize)),
            right,
            space().width(22),
            window::controls(Controls::ALL, Message::Window),
            space().width(4),
        ]
        .align_y(Alignment::Center);
        container(bar)
            .width(Length::Fill)
            .height(TITLE_BAR)
            .style(|_| container::Style {
                background: Some(Background::Color(BAR)),
                border: Border {
                    radius: window::corners_of(13.0, true, true, false, false),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    fn explorer(&self) -> Element<'_, Message> {
        let selected = self.tab().map(|tab| tab.path.clone());
        let mut list: Column<'_, Message> = column![container(
            label("EXPLORER", typography::CAPTION.weight(600).size(11.5, 16.0)).color(theme::muted())
        )
        .padding(Padding {
            top: 12.0,
            left: 16.5,
            bottom: 9.5,
            ..Padding::ZERO
        }),];
        for (index, entry) in self.rows.iter().enumerate() {
            let chosen = selected.as_ref() == Some(&entry.path);
            let indent = 16.0 + entry.depth as f32 * 14.3;
            let mut line = row![space().width(indent - 8.0)].align_y(Alignment::Center);
            if entry.folder {
                line = line
                    .push(icon(
                        if entry.open {
                            Icon::TriangleDown
                        } else {
                            Icon::TriangleRight
                        },
                        9.0,
                        theme::body(),
                    ))
                    .push(space().width(2));
            }
            line = line.push(
                label(entry.name.clone(), typography::BODY.size(14.0, 18.0))
                    .color(if chosen { theme::text() } else { theme::body() })
                    .wrapping(Wrapping::None),
            );
            list = list.push(
                container(
                    pressable(line)
                        .width(Length::Fill)
                        .height(28)
                        .align_y(iced::alignment::Vertical::Center)
                        .on_press(Message::Row(index))
                        .style(move |status| {
                            if chosen {
                                Appearance::filled(CHOSEN, 7.0)
                            } else if status.hovered {
                                Appearance::filled(theme::hover_fill(), 7.0)
                            } else {
                                Appearance::clear(7.0)
                            }
                        }),
                )
                .padding(Padding {
                    left: 8.0,
                    right: 6.0,
                    ..Padding::ZERO
                }),
            );
        }
        container(
            scrollable(list)
                .style(amity_ui::scroll::style)
                .height(Length::Fill),
        )
        .width(EXPLORER)
        .height(Length::Fill)
        .style(|_| filled(SIDE))
        .into()
    }

    fn editor_column(&self) -> Element<'_, Message> {
        column![
            self.tabs_row(),
            rule(DIVIDER),
            container(self.editor()).height(Length::Fill),
            rule(DIVIDER),
            self.panel_view()
        ]
        .width(Length::Fill)
        .into()
    }

    fn tabs_row(&self) -> Element<'_, Message> {
        let mut tabs = row![].height(TABS);
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = index == self.active;
            let mut inside = row![label(tab.name.clone(), typography::BODY.size(14.5, 20.0))
                .color(if active { theme::text() } else { theme::muted() })
                .wrapping(Wrapping::None)]
            .spacing(10)
            .align_y(Alignment::Center);
            if tab.modified {
                inside = inside.push(container(space().width(7).height(7)).style(|_| container::Style {
                    background: Some(Background::Color(LILAC)),
                    border: Border::default().rounded(3.5),
                    ..container::Style::default()
                }));
            } else if active {
                inside = inside.push(
                    pressable(icon(Icon::X, 12.0, theme::muted()))
                        .padding(2)
                        .on_press(Message::CloseTab(index))
                        .style(|status| {
                            if status.hovered {
                                Appearance::filled(theme::hover_fill(), 4.0)
                            } else {
                                Appearance::clear(4.0)
                            }
                        }),
                );
            }
            let body = pressable(inside)
                .height(TABS)
                .padding(Padding {
                    left: 17.0,
                    right: 17.0,
                    ..Padding::ZERO
                })
                .align_y(iced::alignment::Vertical::Center)
                .on_press(Message::Tab(index))
                .style(move |status| {
                    if active {
                        Appearance::filled(CARD, 0.0)
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 0.0)
                    } else {
                        Appearance::clear(0.0)
                    }
                });
            let accent: Element<'_, Message> = if active {
                container(space().height(2))
                    .width(Length::Fill)
                    .style(|_| filled(theme::accent_color()))
                    .into()
            } else {
                space().height(2).into()
            };
            tabs = tabs.push(stack![body, column![accent]]);
        }
        container(tabs)
            .width(Length::Fill)
            .height(TABS)
            .style(|_| filled(SIDE))
            .into()
    }

    fn editor(&self) -> Element<'_, Message> {
        let Some(tab) = self.tab() else {
            return container(
                label(
                    "Open a file from the explorer.",
                    typography::BODY.size(15.0, 22.0),
                )
                .color(theme::muted()),
            )
            .center(Length::Fill)
            .into();
        };
        let lines = tab.content.line_count().max(1);
        let current = tab.content.cursor().position.line;
        let mut numbers = column![space().height(CODE_TOP)];
        for line in 0..lines {
            numbers = numbers.push(
                container(
                    label((line + 1).to_string(), typography::CODE.size(CODE_SIZE, LINE))
                        .color(if line == current { theme::muted() } else { NUMBER }),
                )
                .width(GUTTER)
                .height(LINE)
                .align_x(iced::alignment::Horizontal::Right),
            );
        }
        // Lines changed since the last commit stand out with a bar beside them.
        let mut marks = column![space().height(CODE_TOP)];
        let mut line = 0;
        while line < lines {
            let changed = tab.changed.contains(&line);
            let mut run = 1;
            while line + run < lines && tab.changed.contains(&(line + run)) == changed {
                run += 1;
            }
            let height = run as f32 * LINE;
            marks = marks.push(if changed {
                Element::from(row![
                    container(space().width(3).height(height)).style(|_| filled(ADDED)),
                    container(space().width(Length::Fill).height(height)).style(|_| filled(CHANGED))
                ])
            } else {
                space().height(height).into()
            });
            line += run;
        }
        let review = tab.review;
        let editor = text_editor(&tab.content)
            .id(EDITOR_ID)
            .on_action(Message::Edit)
            .font(font(typography::CODE))
            .size(CODE_SIZE)
            .line_height(iced::widget::text::LineHeight::Absolute(LINE.into()))
            .padding(Padding {
                top: CODE_TOP,
                right: 24.0,
                bottom: CODE_TOP,
                left: 0.0,
            })
            .wrapping(Wrapping::None)
            .height(Length::Shrink)
            .min_height(self.view_height)
            .style(move |_, _| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                placeholder: theme::muted(),
                value: syntax::colour::NAME,
                selection: Color {
                    a: 0.32,
                    ..theme::accent_color()
                },
            })
            .highlight_with::<syntax::Code>(
                if review { Language::Plain } else { tab.language },
                syntax::format,
            );
        let body = row![
            numbers,
            space().width(CODE_GAP),
            stack![marks, editor].width(Length::Fill)
        ];
        scrollable(body)
            .id(EDITOR_SCROLL)
            .on_scroll(Message::Scrolled)
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into()
    }

    fn panel_view(&self) -> Element<'_, Message> {
        let tab = |panel: Panel, words: String| {
            let active = self.panel == panel;
            let underline: Element<'_, Message> = if active {
                container(space().height(2))
                    .width(Length::Fill)
                    .style(|_| filled(theme::accent_color()))
                    .into()
            } else {
                space().height(2).into()
            };
            pressable(
                column![
                    space().height(10),
                    label(
                        words,
                        if active {
                            typography::BODY.weight(500).size(13.5, 18.0)
                        } else {
                            typography::BODY.size(13.2, 18.0)
                        }
                    )
                    .color(if active { theme::text() } else { theme::muted() }),
                    space().height(5.5),
                    underline
                ]
                .width(Length::Shrink),
            )
            .height(PANEL_TABS)
            .on_press(Message::Panel(panel))
            .style(|_| Appearance::clear(0.0))
        };
        let ports = if self.ports.is_empty() {
            "Ports".to_owned()
        } else {
            format!("Ports · {}", self.ports.len())
        };
        let problems = if self.problems.is_empty() {
            "Problems".to_owned()
        } else {
            format!("Problems · {}", self.problems.len())
        };
        let tabs = row![
            space().width(14.5),
            tab(Panel::Terminal, "Terminal".to_owned()),
            space().width(15.5),
            tab(Panel::Problems, problems),
            space().width(17),
            tab(Panel::Output, "Output".to_owned()),
            space().width(17),
            tab(Panel::Ports, ports)
        ]
        .height(PANEL_TABS);
        let body: Element<'_, Message> = match self.panel {
            Panel::Terminal => match &self.pane {
                Some(pane) => {
                    let size = self.terminal_size();
                    canvas(grid::Grid {
                        pane,
                        cache: &self.pane_cache,
                        focused: self.focus == Focus::Terminal,
                        lift: None,
                        on_pointer: pointer_message,
                        metrics: TERMINAL,
                    })
                    .width(size.width)
                    .height(size.height)
                    .into()
                }
                None => panel_words(self.pane_problem.clone().unwrap_or_default()),
            },
            Panel::Problems => {
                if self.problems.is_empty() {
                    panel_words("No problems in the terminal's output.".to_owned())
                } else {
                    let mut list = column![].spacing(2).padding(Padding {
                        top: 8.0,
                        left: 14.5,
                        right: 14.5,
                        bottom: 8.0,
                    });
                    for (index, problem) in self.problems.iter().enumerate() {
                        list = list.push(
                            pressable(
                                row![
                                    icon(
                                        if problem.error {
                                            Icon::X
                                        } else {
                                            Icon::AlertTriangle
                                        },
                                        13.0,
                                        if problem.error { REMOVED } else { AMBER }
                                    ),
                                    label(
                                        format!("{}:{}:{}", problem.file, problem.line, problem.column),
                                        typography::CODE.size(13.0, 20.0)
                                    )
                                    .color(theme::body()),
                                    label(problem.message.clone(), typography::BODY.size(13.5, 20.0))
                                        .color(theme::text())
                                        .wrapping(Wrapping::None)
                                ]
                                .spacing(10)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding(Padding::from([2.0, 6.0]))
                            .on_press(Message::Problem(index))
                            .style(|status| {
                                if status.hovered {
                                    Appearance::filled(theme::hover_fill(), 6.0)
                                } else {
                                    Appearance::clear(6.0)
                                }
                            }),
                        );
                    }
                    scrollable(list)
                        .style(amity_ui::scroll::style)
                        .height(Length::Fill)
                        .into()
                }
            }
            Panel::Output => {
                if self.output.is_empty() {
                    panel_words("Amity has done nothing in this workspace yet.".to_owned())
                } else {
                    let mut list = column![].padding(Padding {
                        top: 8.0,
                        left: 14.5,
                        right: 14.5,
                        bottom: 8.0,
                    });
                    for line in &self.output {
                        list = list.push(
                            label(line.clone(), typography::CODE.size(13.0, 20.0))
                                .color(theme::body())
                                .wrapping(Wrapping::None),
                        );
                    }
                    scrollable(list)
                        .anchor_bottom()
                        .style(amity_ui::scroll::style)
                        .height(Length::Fill)
                        .into()
                }
            }
            Panel::Ports => {
                if self.ports.is_empty() {
                    panel_words("Nothing started in the terminal listens on a port.".to_owned())
                } else {
                    let mut list = column![].spacing(4).padding(Padding {
                        top: 10.0,
                        left: 14.5,
                        right: 14.5,
                        bottom: 8.0,
                    });
                    for port in &self.ports {
                        list = list.push(
                            row![
                                container(space().width(7).height(7)).style(|_| container::Style {
                                    background: Some(Background::Color(ADDED)),
                                    border: Border::default().rounded(3.5),
                                    ..container::Style::default()
                                }),
                                label(format!("localhost:{port}"), typography::CODE.size(13.0, 20.0))
                                    .color(theme::text())
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        );
                    }
                    list.into()
                }
            }
        };
        container(column![tabs, rule(DIVIDER), container(body).height(Length::Fill)])
            .width(Length::Fill)
            .height(PANEL)
            .style(|_| filled(grid::BACKGROUND))
            .into()
    }

    fn status(&self) -> Element<'_, Message> {
        let mut left = row![].spacing(18).align_y(Alignment::Center);
        if let Some(tab) = self.tab() {
            let cursor = tab.content.cursor().position;
            let column = tab.content.line(cursor.line).map_or(cursor.column, |line| {
                line.text[..cursor.column.min(line.text.len())].chars().count()
            });
            left = left
                .push(
                    label(
                        if tab.review {
                            "Diff"
                        } else {
                            Language::name_of(&tab.name)
                        },
                        typography::BODY.size(12.5, 18.0),
                    )
                    .color(theme::muted()),
                )
                .push(label("UTF-8", typography::BODY.size(12.5, 18.0)).color(theme::muted()))
                .push(
                    label(
                        format!("Ln {}, Col {}", cursor.line + 1, column + 1),
                        typography::BODY.size(12.5, 18.0),
                    )
                    .color(theme::muted()),
                );
        }
        if let Some(notice) = &self.notice {
            left = left.push(
                label(notice.clone(), typography::BODY.size(13.0, 18.0))
                    .color(AMBER)
                    .wrapping(Wrapping::None),
            );
        }
        // What Amity may read here, as Settings > Amity says.
        let (words, ink) = match self.settings.files {
            Allowance::Allowed => (format!("Amity can read {} files", self.files), ADDED),
            Allowance::Ask => (format!("Amity asks to read the {} files", self.files), AMBER),
            Allowance::Never => ("Amity reads no files".to_owned(), theme::muted()),
        };
        let right = row![
            container(space().width(7).height(7)).style(move |_| container::Style {
                background: Some(Background::Color(ink)),
                border: Border::default().rounded(3.5),
                ..container::Style::default()
            }),
            label(words, typography::BODY.size(13.0, 18.0)).color(ink)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        container(
            row![left, space().width(Length::Fill), right]
                .align_y(Alignment::Center)
                .padding(Padding {
                    left: 10.5,
                    right: 12.5,
                    top: 3.0,
                    ..Padding::ZERO
                }),
        )
        .width(Length::Fill)
        .height(STATUS_BAR)
        .align_y(iced::alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(BAR)),
            border: Border {
                radius: window::corners_of(13.0, false, false, true, true),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    }

    // ---------------------------------------------------------------- Amity

    fn amity_panel(&self) -> Element<'_, Message> {
        let source = match self.amity.source {
            amityd::Source::Cloud => "Amity Cloud",
            amityd::Source::StandIn => "Amity Cloud's stand-in",
        };
        let header = row![
            space().width(11),
            emblem(25.0),
            space().width(12),
            column![
                label("Amity", typography::LABEL_STRONG.size(15.0, 19.0)).color(theme::text()),
                label(
                    format!("Working in {} · {source}", self.name),
                    typography::BODY.size(13.5, 18.0)
                )
                .color(theme::muted())
                .wrapping(Wrapping::None)
            ]
            .spacing(0)
            .padding(Padding {
                top: 2.5,
                ..Padding::ZERO
            }),
            space().width(Length::Fill),
            header_button(Icon::Clock, Message::History, self.history),
            space().width(14),
            header_button(Icon::Plus, Message::NewConversation, false),
            space().width(16),
        ]
        .align_y(Alignment::Center);
        let header = container(header)
            .width(Length::Fill)
            .height(52)
            .align_y(iced::alignment::Vertical::Center);

        let shown: Vec<(usize, &Turn)> = self
            .turns
            .iter()
            .enumerate()
            .filter(|(index, _)| self.history || *index >= self.earlier)
            .collect();
        let mut messages = column![].spacing(16).padding(Padding {
            top: 15.0,
            right: 16.0,
            bottom: 16.0,
            left: 16.0,
        });
        if shown.is_empty() {
            messages = messages.push(label(format!("Ask Amity to build, fix or explain something in {}. With Agent mode, Amity can change files and run commands as Settings > Amity allows.", self.name), typography::BODY.size(14.5, 21.0)).color(theme::muted()));
        }
        let last = self.turns.len().checked_sub(1);
        for (index, turn) in shown {
            messages = messages.push(self.turn_view(turn, Some(index) == last));
        }
        let messages = scrollable(messages)
            .anchor_bottom()
            .style(amity_ui::scroll::style)
            .height(Length::Fill);

        let composer = text_input("Ask Amity to build, fix or explain…", &self.composer)
            .id(COMPOSER_ID)
            .on_input(Message::Composer)
            .on_submit(Message::Send)
            .font(font(typography::BODY))
            .size(15.5)
            .padding(Padding {
                top: 15.0,
                right: 8.0,
                bottom: 11.0,
                left: 15.5,
            })
            .style(|_, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: theme::muted(),
                placeholder: PLACEHOLDER,
                value: theme::text(),
                selection: Color {
                    a: 0.35,
                    ..theme::accent_color()
                },
            });
        let send = pressable(icon(Icon::ArrowUp, 17.0, theme::on_accent()))
            .width(34)
            .height(34)
            .center()
            .on_press_maybe((!self.composer.trim().is_empty()).then_some(Message::Send))
            .style(|status| {
                Appearance::filled(
                    if status.hovered {
                        theme::accent_mid()
                    } else {
                        theme::accent_action()
                    },
                    10.0,
                )
            });
        let field = container(row![composer, send, space().width(7)].align_y(Alignment::Center))
            .width(Length::Fill)
            .height(48)
            .style(|_| container::Style {
                background: Some(Background::Color(FIELD)),
                border: Border {
                    color: FIELD_EDGE,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..container::Style::default()
            });
        let file_chip = self
            .tab()
            .filter(|tab| !tab.review)
            .map(|tab| chip(format!("@{}", tab.name), self.attach_file, Message::AttachFile));
        let mut chips = row![].spacing(8).align_y(Alignment::Center);
        if let Some(file_chip) = file_chip {
            chips = chips.push(file_chip);
        }
        chips = chips
            .push(chip(
                "@terminal".to_owned(),
                self.attach_terminal,
                Message::AttachTerminal,
            ))
            .push(space().width(Length::Fill))
            .push(
                pressable(
                    label(
                        if self.agent_mode { "Agent mode" } else { "Ask mode" },
                        typography::BODY.size(12.5, 18.0),
                    )
                    .color(theme::muted()),
                )
                .padding(Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 7.0,
                    left: 2.0,
                })
                .on_press(Message::AgentMode)
                .style(|status| {
                    if status.hovered {
                        Appearance::filled(theme::hover_fill(), 5.0)
                    } else {
                        Appearance::clear(5.0)
                    }
                }),
            );
        let bottom = column![field, space().height(5), chips].padding(Padding {
            top: 0.0,
            right: 13.0,
            bottom: 9.0,
            left: 10.0,
        });
        column![header, rule(Color::from_rgb8(0x1F, 0x1E, 0x33)), messages, bottom].into()
    }

    fn turn_view<'a>(&'a self, turn: &'a Turn, last: bool) -> Element<'a, Message> {
        let bubble =
            container(label(turn.request.clone(), typography::BODY.size(15.5, 22.0)).color(theme::text()))
                .padding(Padding {
                    top: 12.5,
                    right: 16.0,
                    bottom: 9.0,
                    left: 15.5,
                })
                .max_width(360)
                .style(|_| container::Style {
                    background: Some(Background::Color(BUBBLE)),
                    border: Border::default().rounded(16),
                    ..container::Style::default()
                });
        let answer: Element<'a, Message> = match &turn.answer {
            None => label("Amity is working…", typography::BODY.size(15.0, 22.0))
                .color(theme::muted())
                .into(),
            Some(Err(problem)) => label(problem.clone(), typography::BODY.size(15.0, 22.0))
                .color(theme::warning())
                .into(),
            Some(Ok(text)) => answer_text(text),
        };
        let mut parts =
            column![column![row![space().width(Length::Fill), bubble], answer].spacing(8)].spacing(14);
        if !turn.steps.is_empty() {
            let mut steps = column![].spacing(6);
            for step in &turn.steps {
                steps = steps.push(step_view(step));
            }
            parts = parts.push(
                container(steps)
                    .width(Length::Fill)
                    .padding(Padding {
                        top: 12.0,
                        right: 14.0,
                        bottom: 12.0,
                        left: 12.0,
                    })
                    .style(|_| container::Style {
                        background: Some(Background::Color(STEPS)),
                        border: Border {
                            color: STEPS_EDGE,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..container::Style::default()
                    }),
            );
        }
        if last && !turn.changes.is_empty() && turn.outcome == Outcome::Open {
            parts = parts.push(
                row![
                    filled_button("Keep changes", Message::Keep),
                    outline_button("Review diff", Message::Review),
                    text_button("Undo", Message::Undo),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        if last {
            if let Some(ask) = &turn.asking {
                parts = parts.push(ask_view(ask));
            }
        }
        parts.into()
    }

    /// For the tests: what Amity Code shows, written to the file `AMITY_CODE_STATE_FILE`
    /// names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_CODE_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let tab = self.tab();
        let state = serde_json::json!({
            "root": self.root,
            "branch": self.branch,
            "rows": self.rows.iter().map(|row| (row.name.clone(), row.depth, row.folder, row.open)).collect::<Vec<_>>(),
            "tabs": self.tabs.iter().map(|tab| (tab.name.clone(), tab.modified)).collect::<Vec<_>>(),
            "active": tab.map(|tab| tab.name.clone()),
            "text": tab.map(|tab| tab.content.text()),
            "changed": tab.map(|tab| tab.changed.iter().copied().collect::<Vec<_>>()),
            "cursor": tab.map(|tab| (tab.content.cursor().position.line, tab.content.cursor().position.column)),
            "language": tab.map(|tab| Language::name_of(&tab.name)),
            "panel": format!("{:?}", self.panel),
            "focus": format!("{:?}", self.focus),
            "terminal": self.pane.as_ref().map(|pane| pane.screen_text()),
            "ports": self.ports,
            "problems": self.problems.iter().map(|problem| (problem.file.clone(), problem.line, problem.error)).collect::<Vec<_>>(),
            "output": self.output.len(),
            "files": self.files,
            "turns": self.turns.iter().map(|turn| serde_json::json!({
                "request": turn.request,
                "answer": turn.answer.as_ref().map(|answer| answer.clone().unwrap_or_else(|problem| problem)),
                "steps": turn.steps,
                "changes": turn.changes.len(),
                "asking": turn.asking,
                "outcome": turn.outcome,
            })).collect::<Vec<_>>(),
            "shown_turns": self.turns.len() - if self.history { 0 } else { self.earlier },
            "composer": self.composer,
            "attach": (self.attach_file, self.attach_terminal),
            "agent_mode": self.agent_mode,
            "allowed_programs": self.settings.allowed_programs,
            "notice": self.notice,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

fn keys(event: iced::Event, status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key, modifiers, text, ..
        }) => Some(Message::Key(
            key,
            modifiers,
            text.map(|text| text.to_string()),
            status == iced::event::Status::Captured,
        )),
        _ => None,
    }
}

/// Amity's answer: Markdown's paragraphs, with code in the code font.
fn answer_text<'a>(text: &str) -> Element<'a, Message> {
    let mut parts = column![].spacing(8);
    for block in amity_markdown::parse(text) {
        let spans = match block {
            amity_markdown::Block::Paragraph(spans) | amity_markdown::Block::Quote(spans) => spans,
            amity_markdown::Block::Heading { spans, .. } | amity_markdown::Block::Item { spans, .. } => spans,
            amity_markdown::Block::Code { text, .. } => {
                parts = parts.push(
                    container(label(text, typography::CODE.size(13.5, 20.0)).color(theme::text()))
                        .width(Length::Fill)
                        .padding(10)
                        .style(|_| container::Style {
                            background: Some(Background::Color(COMMAND_FILL)),
                            border: Border::default().rounded(8),
                            ..container::Style::default()
                        }),
                );
                continue;
            }
            amity_markdown::Block::Rule => continue,
        };
        let rich: Vec<iced::widget::text::Span<'a, (), iced::Font>> = spans
            .into_iter()
            .map(|span| {
                if span.code {
                    iced::widget::span(span.text)
                        .font(font(typography::CODE))
                        .color(LILAC)
                } else {
                    iced::widget::span(span.text).color(syntax::colour::NAME)
                }
            })
            .collect();
        parts = parts.push(
            iced::widget::rich_text(rich)
                .size(15.5)
                .line_height(iced::widget::text::LineHeight::Absolute(22.0.into()))
                .font(font(typography::BODY)),
        );
    }
    parts.into()
}

fn step_view<'a>(step: &Step) -> Element<'a, Message> {
    let words = |text: String| {
        label(text, typography::BODY.size(15.0, 22.0))
            .color(syntax::colour::NAME)
            .wrapping(Wrapping::WordOrGlyph)
    };
    let (mark, body): (Element<'a, Message>, Element<'a, Message>) = match step {
        Step::Read(names) => (
            icon(Icon::Check, 16.0, ADDED).into(),
            words(format!("Read {}", names.join(", "))).into(),
        ),
        Step::Edited(name, added, removed) => (
            icon(Icon::Check, 16.0, ADDED).into(),
            row![
                words(format!("Edited {name}")),
                label(format!("+{added}"), typography::CODE.size(14.0, 22.0)).color(ADDED),
                label(format!("-{removed}"), typography::CODE.size(14.0, 22.0)).color(REMOVED)
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into(),
        ),
        Step::Created(name, _) => (
            icon(Icon::Check, 16.0, ADDED).into(),
            words(format!("Created {name}")).into(),
        ),
        Step::Ran(command, None) => (
            icon(Icon::Loader, 15.0, theme::muted()).into(),
            words(format!("Running {command}")).into(),
        ),
        Step::Ran(command, Some(0)) => (
            icon(Icon::Check, 16.0, ADDED).into(),
            words(format!("Ran {command}")).into(),
        ),
        Step::Ran(command, Some(code)) => (
            icon(Icon::X, 15.0, REMOVED).into(),
            words(format!("Ran {command}: it failed ({code})")).into(),
        ),
        Step::NotDone(why) => (
            icon(Icon::X, 15.0, theme::muted()).into(),
            label(why.clone(), typography::BODY.size(15.0, 22.0))
                .color(theme::muted())
                .into(),
        ),
    };
    row![container(mark).width(22), body]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

fn ask_view<'a>(ask: &Ask) -> Element<'a, Message> {
    let (title, shown, always) = match ask {
        Ask::Command(command) => (
            "Amity wants to run a command",
            command.clone(),
            Some(format!("Always for {}", agent::program(command))),
        ),
        Ask::Edit(path, _) => ("Amity wants to change a file", path.display().to_string(), None),
    };
    let mut buttons = row![pressable(
        label(
            if always.is_some() { "Allow once" } else { "Allow" },
            typography::BODY.weight(500).size(15.0, 20.0)
        )
        .color(Color::from_rgb8(0x14, 0x12, 0x2E))
    )
    .height(36)
    .padding(Padding::from([0.0, 14.0]))
    .center()
    .on_press(Message::AllowOnce)
    .style(|status| Appearance::filled(
        if status.hovered {
            Color::WHITE
        } else {
            Color::from_rgb8(0xF4, 0xF2, 0xFF)
        },
        9.0
    )),]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(always) = always {
        buttons = buttons.push(
            pressable(label(always, typography::BODY.weight(500).size(15.0, 20.0)).color(theme::text()))
                .height(36)
                .padding(Padding::from([0.0, 14.0]))
                .center()
                .on_press(Message::AllowAlways)
                .style(|status| Appearance {
                    background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                    border: Border {
                        color: OUTLINE,
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..Appearance::clear(9.0)
                }),
        );
    }
    buttons = buttons.push(text_button("Deny", Message::Deny));
    container(
        column![
            row![
                icon(Icon::Lock, 16.0, AMBER),
                label(title, typography::LABEL_STRONG.size(15.0, 20.0)).color(AMBER)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            container(label(shown, typography::CODE.size(14.0, 20.0)).color(syntax::colour::NAME))
                .width(Length::Fill)
                .padding(Padding {
                    top: 7.0,
                    right: 12.0,
                    bottom: 7.0,
                    left: 12.0
                })
                .style(|_| container::Style {
                    background: Some(Background::Color(COMMAND_FILL)),
                    border: Border::default().rounded(8),
                    ..container::Style::default()
                }),
            buttons,
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 14.0,
        right: 12.0,
        bottom: 12.0,
        left: 12.0,
    })
    .style(|_| container::Style {
        background: Some(Background::Color(ASK_FILL)),
        border: Border {
            color: ASK_EDGE,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn header_button<'a>(symbol: Icon, press: Message, on: bool) -> Element<'a, Message> {
    pressable(icon(symbol, 19.0, theme::body()))
        .width(30)
        .height(30)
        .center()
        .on_press(press)
        .style(move |status| {
            if on {
                Appearance::filled(theme::selection(), 8.0)
            } else if status.hovered {
                Appearance::filled(theme::hover_fill(), 8.0)
            } else {
                Appearance::clear(8.0)
            }
        })
        .into()
}

fn chip<'a>(words: String, on: bool, press: Message) -> Element<'a, Message> {
    pressable(
        label(words, typography::BODY.size(13.5, 18.0))
            .color(if on { theme::text() } else { theme::muted() })
            .wrapping(Wrapping::None),
    )
    .height(24)
    .padding(Padding::from([0.0, 8.5]))
    .center()
    .on_press(press)
    .style(move |status| Appearance {
        background: Some(Background::Color(if status.hovered {
            theme::over(
                Color {
                    a: 0.04,
                    ..Color::WHITE
                },
                CHIP,
            )
        } else {
            CHIP
        })),
        border: Border {
            color: if on { OUTLINE } else { CHIP },
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Appearance::clear(6.0)
    })
    .into()
}

fn filled_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.0, 20.0)).color(theme::on_accent()))
        .height(36)
        .padding(Padding::from([0.0, 15.0]))
        .center()
        .on_press(press)
        .style(|status| {
            Appearance::filled(
                if status.hovered {
                    theme::accent_mid()
                } else {
                    theme::accent_action()
                },
                9.0,
            )
        })
        .into()
}

fn outline_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.0, 20.0)).color(theme::text()))
        .height(36)
        .padding(Padding::from([0.0, 16.0]))
        .center()
        .on_press(press)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: OUTLINE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Appearance::clear(9.0)
        })
        .into()
}

fn text_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.size(15.0, 20.0)).color(theme::body()))
        .height(36)
        .padding(Padding::from([0.0, 12.0]))
        .center()
        .on_press(press)
        .style(|status| {
            if status.hovered {
                Appearance::filled(theme::hover_fill(), 9.0)
            } else {
                Appearance::clear(9.0)
            }
        })
        .into()
}

fn panel_words<'a>(words: String) -> Element<'a, Message> {
    container(label(words, typography::BODY.size(13.5, 20.0)).color(theme::muted()))
        .padding(Padding {
            top: 12.0,
            left: 14.5,
            ..Padding::ZERO
        })
        .into()
}

fn rule<'a>(color: Color) -> Element<'a, Message> {
    container(space().height(1))
        .width(Length::Fill)
        .style(move |_| filled(color))
        .into()
}

fn vertical<'a>(color: Color) -> Element<'a, Message> {
    container(space().width(1))
        .height(Length::Fill)
        .style(move |_| filled(color))
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn card_style(fill: Color, edge: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(theme::body()),
        border: Border {
            color: edge,
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}
