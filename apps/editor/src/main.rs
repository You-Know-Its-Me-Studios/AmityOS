//! The Editor (design screenshot 19): a light text editor for notes and plain files, with
//! tabs, Markdown shown as source, preview or both side by side, and Amity's tools on a
//! selection. What is not saved is kept in a recovery copy ("Autosaved") and the shell is
//! told of it, so that signing out or shutting down lists it (screenshot 14).
//!
//! `amity-editor [FILE...]` opens the files, or an untitled document.

mod document;
mod markdown;
mod service;

use std::{cell::RefCell, collections::HashMap, path::PathBuf, time::Duration};

use amity_ui::{
    controls::{button, segmented_of_height, ButtonKind, ButtonSize},
    icon::{art, emblem, Art},
    pressable::{pressable, Appearance},
    surfaces::separator,
    text::{font, label},
    theme,
    tokens::{accent, text as ink, typography, TypeStyle},
    window::{self, Controls, WindowAction},
};
use iced::{
    advanced::text::Paragraph as _,
    keyboard::{self, key::Named, Key},
    widget::{
        center, column, container, opaque, row, scrollable, space, stack,
        text::{LineHeight, Shaping, Wrapping},
        text_editor::{self, Action, Binding, Cursor, Edit, KeyPress, Motion, Position},
        text_input,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Size, Subscription, Task,
};

use document::{Document, EditKind};

const SOURCE_ID: &str = "editor-source";
const SCROLL_ID: &str = "editor-scroll";
const ASK_ID: &str = "editor-ask";

// Measured on screenshot 19, in logical pixels.
const WIDTH: f32 = 1320.0;
const HEIGHT: f32 = 776.0;
const TITLE_BAR: f32 = 42.0;
const TAB_BAR: f32 = 38.0;
const STATUS_BAR: f32 = 26.0;
const SOURCE_SIZE: f32 = 14.0;
const SOURCE_LINE: f32 = 26.0;
const SOURCE_PAD: Padding = Padding {
    top: 24.0,
    right: 29.0,
    bottom: 24.0,
    left: 28.0,
};
const PREVIEW_PAD: Padding = Padding {
    top: 28.0,
    right: 36.0,
    bottom: 28.0,
    left: 36.0,
};
/// The source and the preview share the width in these parts.
const SOURCE_PART: u16 = 651;
const PREVIEW_PART: u16 = 666;
const TOOLBAR_HEIGHT: f32 = 44.0;
/// How far the toolbar stands in from where the text begins.
const TOOLBAR_INSET: f32 = 12.0;
const STATUS: TypeStyle = typography::BODY.size(12.5, 16.0);
const TAB: TypeStyle = typography::BODY.size(14.0, 20.0);
const TOOL: TypeStyle = typography::BODY.size(13.5, 20.0);
/// A document this long is not coloured again on every change of the selection.
const LONG_DOCUMENT: usize = 3000;

fn main() -> iced::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = service::APP_ID.to_owned();
    settings.exit_on_close_request = false;
    let mut application = iced::application(move || Editor::new(&files), Editor::update, Editor::view)
        .title(Editor::title)
        .subscription(Editor::subscription)
        .theme(|_: &Editor| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// How a Markdown document is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Source,
    Split,
    Preview,
}

impl Mode {
    const ALL: [Mode; 3] = [Mode::Source, Mode::Split, Mode::Preview];

    fn name(self) -> &'static str {
        match self {
            Mode::Source => "Source",
            Mode::Split => "Split",
            Mode::Preview => "Preview",
        }
    }
}

/// Amity's tools on a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Rewrite,
    Shorten,
    Tasks,
    Ask,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Rewrite => "Rewrite",
            Tool::Shorten => "Shorten",
            Tool::Tasks => "Turn into tasks",
            Tool::Ask => "Ask…",
        }
    }

    /// What Amity is asked to do with the selected text.
    fn instruction(self) -> &'static str {
        match self {
            Tool::Rewrite => "Rewrite this text so that it reads better, keeping what it says:",
            Tool::Shorten => "Make this text shorter, keeping what it says:",
            Tool::Tasks => "Turn this text into a Markdown task list, one \"- [ ] \" line per task:",
            Tool::Ask => "",
        }
    }
}

/// Where Amity's tools are.
#[derive(Clone, Debug, PartialEq)]
enum Amity {
    /// The toolbar.
    Tools,
    /// The question typed after "Ask…".
    Asking(String),
    /// Waiting for the answer.
    Waiting(Tool),
    /// Amity's answer, and whether it can take the place of the selection.
    Answer {
        text: String,
        replaces: bool,
    },
    Failed(String),
}

/// What closing waits on: the user's answer to "Save the changes?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    Tab(usize),
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Save,
    Discard,
    Cancel,
}

/// What the file chooser was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choosing {
    Open,
    /// The place of the document at this index.
    SaveAs(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shortcut {
    Save,
    SaveAs,
    Open,
    Close,
    Undo,
    Redo,
    New,
    NextTab,
    PreviousTab,
    Escape,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Edit(Action),
    Key(Shortcut),
    /// PageUp and PageDown: a screen of lines up or down, with or without selecting.
    Page(i32, bool),
    Select(usize),
    Mode(Mode),
    Toggle(usize),
    Link(String),
    Scrolled(f32),
    Resized(Size),
    Tick,
    Service(service::Event),
    Use(Tool),
    Question(String),
    Ask,
    Answered(Result<amityd::Reply, amityd::Error>),
    Replace,
    Dismiss,
    CloseRequested,
    Close(Choice),
    /// The file chooser's answer: the files to open, or where to save a document.
    Chosen(Choosing, Result<Option<Vec<PathBuf>>, String>),
    Told,
}

/// The visual height of each line of source at a width, kept between frames.
#[derive(Default)]
struct Measures {
    width: f32,
    heights: HashMap<String, f32>,
}

struct Editor {
    documents: Vec<Document>,
    active: usize,
    mode: Mode,
    size: Size,
    /// How far the source is scrolled.
    scroll: f32,
    amity: Amity,
    /// The selection Amity was asked about.
    asked_about: Option<Cursor>,
    service: Option<zbus::Connection>,
    /// Something that went wrong, shown in the status bar for a while.
    notice: Option<(String, std::time::Instant)>,
    closing: Option<Closing>,
    untitled: usize,
    measures: RefCell<Measures>,
}

impl Editor {
    fn new(files: &[PathBuf]) -> (Editor, Task<Message>) {
        let mut documents = Vec::new();
        let mut problems = Vec::new();
        for file in files {
            match Document::open(file) {
                Ok(document) => documents.push(document),
                Err(problem) => problems.push(problem),
            }
        }
        let mut editor = Editor {
            documents,
            active: 0,
            mode: Mode::Split,
            size: Size::new(WIDTH, HEIGHT),
            scroll: 0.0,
            amity: Amity::Tools,
            asked_about: None,
            service: None,
            notice: problems
                .first()
                .map(|problem| (problem.clone(), std::time::Instant::now())),
            closing: None,
            untitled: 0,
            measures: RefCell::new(Measures::default()),
        };
        if editor.documents.is_empty() {
            editor.new_document();
        }
        editor.write_state();
        (editor, iced::widget::operation::focus(SOURCE_ID))
    }

    fn title(&self) -> String {
        format!("{} — Editor", self.document().name())
    }

    fn document(&self) -> &Document {
        &self.documents[self.active]
    }

    fn document_mut(&mut self) -> &mut Document {
        &mut self.documents[self.active]
    }

    fn new_document(&mut self) {
        self.untitled += 1;
        let name = if self.untitled == 1 {
            "Untitled".to_owned()
        } else {
            format!("Untitled {}", self.untitled)
        };
        self.documents.push(Document::untitled(name));
        self.active = self.documents.len() - 1;
    }

    /// The mode shown: anything but Markdown is shown as source.
    fn shown_mode(&self) -> Mode {
        if self.document().is_markdown() {
            self.mode
        } else {
            Mode::Source
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::event::listen_with(shortcut),
            // Only while a change waits to be kept or a notice to go.
            if self.notice.is_some() || self.documents.iter().any(|document| document.unkept.is_some()) {
                iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick)
            } else {
                Subscription::none()
            },
            Subscription::run(service::events).map(Message::Service),
            iced::window::resize_events().map(|(_, size)| Message::Resized(size)),
            iced::window::close_requests().map(|_| Message::CloseRequested),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(WindowAction::Close) | Message::CloseRequested => {
                if self.documents.iter().any(|document| document.modified) {
                    self.closing = Some(Closing::Window);
                    Task::none()
                } else {
                    iced::exit()
                }
            }
            Message::Window(action) => window::perform(action),
            Message::Edit(action) => self.edit(action),
            Message::Page(direction, selecting) => {
                let lines = ((self.content_height() / SOURCE_LINE).floor() as i32 - 1).max(1);
                let motion = if direction < 0 { Motion::Up } else { Motion::Down };
                for _ in 0..lines {
                    let action = if selecting {
                        Action::Select(motion)
                    } else {
                        Action::Move(motion)
                    };
                    self.document_mut().content.perform(action);
                }
                self.follow()
            }
            Message::Key(shortcut) => self.shortcut(shortcut),
            Message::Select(index) => {
                if index < self.documents.len() {
                    self.active = index;
                    self.amity = Amity::Tools;
                    self.scroll = 0.0;
                }
                Task::batch([
                    iced::widget::operation::scroll_to(
                        SCROLL_ID,
                        scrollable::AbsoluteOffset {
                            x: None,
                            y: Some(0.0),
                        },
                    ),
                    iced::widget::operation::focus(SOURCE_ID),
                ])
            }
            Message::Mode(mode) => {
                self.mode = mode;
                // The keyboard stays with the text.
                iced::widget::operation::focus(SOURCE_ID)
            }
            Message::Toggle(line) => {
                // "[ ]" becomes "[x]" and back, in the source.
                let text = self
                    .document()
                    .content
                    .line(line)
                    .map(|line| line.text.into_owned());
                let Some(text) = text else {
                    return Task::none();
                };
                let Some(at) = text
                    .find("[ ]")
                    .or_else(|| text.find("[x]"))
                    .or_else(|| text.find("[X]"))
                else {
                    return Task::none();
                };
                let mark = if text[at..].starts_with("[ ]") { "x" } else { " " };
                self.document_mut()
                    .replace_at(Position { line, column: at + 1 }, 1, mark);
                Task::batch([
                    self.sync_unsaved(self.active),
                    iced::widget::operation::focus(SOURCE_ID),
                ])
            }
            Message::Link(address) => {
                let _ = std::process::Command::new("xdg-open")
                    .arg(address)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                Task::none()
            }
            Message::Scrolled(offset) => {
                self.scroll = offset;
                Task::none()
            }
            Message::Resized(size) => {
                self.size = size;
                Task::none()
            }
            Message::Tick => {
                // A change is kept in the recovery copy two seconds after the typing stops.
                for document in &mut self.documents {
                    if document
                        .unkept
                        .is_some_and(|at| at.elapsed() >= Duration::from_secs(2))
                    {
                        document.keep();
                    }
                }
                if self
                    .notice
                    .as_ref()
                    .is_some_and(|(_, at)| at.elapsed() >= Duration::from_secs(10))
                {
                    self.notice = None;
                }
                Task::none()
            }
            Message::Service(service::Event::Ready(connection)) => {
                self.service = Some(connection);
                Task::batch(
                    (0..self.documents.len())
                        .map(|index| self.sync_unsaved(index))
                        .collect::<Vec<_>>(),
                )
            }
            Message::Service(service::Event::Save(name, answer)) => {
                let index = self
                    .documents
                    .iter()
                    .position(|document| document.modified && document.name() == name);
                match index {
                    None => {
                        answer.send(true);
                        Task::none()
                    }
                    Some(index) => {
                        let (saved, task) = self.save(index);
                        answer.send(saved);
                        task
                    }
                }
            }
            Message::Use(Tool::Ask) => {
                self.amity = Amity::Asking(String::new());
                iced::widget::operation::focus(ASK_ID)
            }
            Message::Use(tool) => self.ask_amity(tool, String::new()),
            Message::Question(question) => {
                if let Amity::Asking(typed) = &mut self.amity {
                    *typed = question;
                }
                Task::none()
            }
            Message::Ask => match &self.amity {
                Amity::Asking(question) if !question.trim().is_empty() => {
                    let question = question.trim().to_owned();
                    self.ask_amity(Tool::Ask, question)
                }
                _ => Task::none(),
            },
            Message::Answered(result) => {
                if matches!(self.amity, Amity::Waiting(_)) {
                    self.amity = match result {
                        Ok(reply) => Amity::Answer {
                            replaces: reply.source != amityd::Source::StandIn && self.asked_about.is_some(),
                            text: reply.text,
                        },
                        Err(error) => Amity::Failed(error.to_string()),
                    };
                }
                Task::none()
            }
            Message::Replace => {
                let (Amity::Answer { text, replaces: true }, Some(cursor)) =
                    (self.amity.clone(), self.asked_about)
                else {
                    return Task::none();
                };
                let document = self.document_mut();
                document.before_edit(EditKind::Other);
                document.content.move_to(cursor);
                document
                    .content
                    .perform(Action::Edit(Edit::Paste(std::sync::Arc::new(text))));
                document.changed();
                self.amity = Amity::Tools;
                self.asked_about = None;
                Task::batch([
                    self.sync_unsaved(self.active),
                    iced::widget::operation::focus(SOURCE_ID),
                ])
            }
            Message::Dismiss => {
                self.amity = Amity::Tools;
                self.asked_about = None;
                iced::widget::operation::focus(SOURCE_ID)
            }
            Message::Close(choice) => self.close(choice),
            Message::Chosen(_, Err(problem)) => {
                self.notice = Some((problem, std::time::Instant::now()));
                Task::none()
            }
            Message::Chosen(_, Ok(None)) => iced::widget::operation::focus(SOURCE_ID),
            Message::Chosen(Choosing::Open, Ok(Some(paths))) => {
                for path in paths {
                    if let Some(index) = self
                        .documents
                        .iter()
                        .position(|document| document.path.as_deref() == Some(path.as_path()))
                    {
                        self.active = index;
                        continue;
                    }
                    match Document::open(&path) {
                        Ok(document) => {
                            self.documents.push(document);
                            self.active = self.documents.len() - 1;
                        }
                        Err(problem) => self.notice = Some((problem, std::time::Instant::now())),
                    }
                }
                self.amity = Amity::Tools;
                Task::batch([
                    self.sync_unsaved(self.active),
                    iced::widget::operation::focus(SOURCE_ID),
                ])
            }
            Message::Chosen(Choosing::SaveAs(index), Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next().filter(|_| index < self.documents.len()) else {
                    return Task::none();
                };
                let mut tasks = Vec::new();
                let document = &mut self.documents[index];
                if document.told {
                    // The shell knew it by its old name.
                    document.told = false;
                    if let Some(connection) = self.service.clone() {
                        tasks.push(Task::perform(service::saved(connection, document.name()), |_| {
                            Message::Told
                        }));
                    }
                }
                document.forget_changes();
                document.set_path(path);
                let (_, task) = self.save(index);
                tasks.push(task);
                tasks.push(iced::widget::operation::focus(SOURCE_ID));
                Task::batch(tasks)
            }
            Message::Told => Task::none(),
        }
    }

    /// An action of the source: edits are kept to be undone, and the view follows the
    /// cursor.
    fn edit(&mut self, action: Action) -> Task<Message> {
        if let Action::Scroll { lines } = action {
            // The source is as tall as its text: the scroll bar around it scrolls.
            return iced::widget::operation::scroll_by(
                SCROLL_ID,
                scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: lines as f32 * SOURCE_LINE,
                },
            );
        }
        let edits = action.is_edit();
        let document = self.document_mut();
        if let Action::Edit(edit) = &action {
            let kind = match edit {
                Edit::Insert(_) => EditKind::Typing,
                Edit::Backspace | Edit::Delete => EditKind::Deleting,
                _ => EditKind::Other,
            };
            document.before_edit(kind);
        }
        document.content.perform(action);
        let mut tasks = vec![self.follow()];
        if edits {
            self.document_mut().changed();
            if !matches!(self.amity, Amity::Tools) {
                self.amity = Amity::Tools;
            }
            tasks.push(self.sync_unsaved(self.active));
        }
        Task::batch(tasks)
    }

    fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        if self.closing.is_some() {
            return match shortcut {
                Shortcut::Escape => self.close(Choice::Cancel),
                _ => Task::none(),
            };
        }
        match shortcut {
            // An untitled document is given its place first.
            Shortcut::Save if self.document().path.is_none() && self.service.is_some() => {
                self.save_as(self.active)
            }
            Shortcut::Save => {
                let (_, task) = self.save(self.active);
                task
            }
            Shortcut::SaveAs => self.save_as(self.active),
            Shortcut::Open => {
                let Some(connection) = self.service.clone() else {
                    self.notice = Some((
                        "Files are opened through the session bus, which is not there.".to_owned(),
                        std::time::Instant::now(),
                    ));
                    return Task::none();
                };
                let folder = self
                    .document()
                    .path
                    .as_deref()
                    .and_then(|path| path.parent())
                    .map(|folder| folder.to_owned());
                Task::perform(
                    amity_portal::choose(
                        connection,
                        service::APP_ID,
                        amity_portal::Choose::Open { folder },
                        filters(),
                        Some(0),
                    ),
                    |result| Message::Chosen(Choosing::Open, result),
                )
            }
            Shortcut::Close => {
                if self.document().modified {
                    self.closing = Some(Closing::Tab(self.active));
                    Task::none()
                } else {
                    self.close_tab(self.active)
                }
            }
            Shortcut::Undo | Shortcut::Redo => {
                let document = self.document_mut();
                let changed = if shortcut == Shortcut::Undo {
                    document.undo()
                } else {
                    document.redo()
                };
                if changed {
                    Task::batch([self.sync_unsaved(self.active), self.follow()])
                } else {
                    Task::none()
                }
            }
            Shortcut::New => {
                self.new_document();
                iced::widget::operation::focus(SOURCE_ID)
            }
            Shortcut::NextTab | Shortcut::PreviousTab => {
                let count = self.documents.len();
                let next = if shortcut == Shortcut::NextTab {
                    (self.active + 1) % count
                } else {
                    (self.active + count - 1) % count
                };
                self.perform(Message::Select(next))
            }
            Shortcut::Escape => {
                if matches!(self.amity, Amity::Tools) {
                    Task::none()
                } else {
                    self.perform(Message::Dismiss)
                }
            }
        }
    }

    /// Asks the file chooser where to save a document.
    fn save_as(&mut self, index: usize) -> Task<Message> {
        let Some(connection) = self.service.clone() else {
            let (_, task) = self.save(index);
            return task;
        };
        let document = &self.documents[index];
        let name = match &document.path {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            None => document::name_from_text(&document.text())
                .unwrap_or_else(|| format!("{}.md", document.name())),
        };
        let folder = document
            .path
            .as_deref()
            .and_then(|path| path.parent())
            .map(|folder| folder.to_owned());
        let text_file = name.ends_with(".txt");
        Task::perform(
            amity_portal::choose(
                connection,
                service::APP_ID,
                amity_portal::Choose::SaveAs { name, folder },
                filters(),
                Some(usize::from(text_file)),
            ),
            move |result| Message::Chosen(Choosing::SaveAs(index), result),
        )
    }

    /// Saves a document; an untitled one gets a file in ~/Documents. Whether it was saved.
    fn save(&mut self, index: usize) -> (bool, Task<Message>) {
        let before = self.documents[index].name();
        let document = &mut self.documents[index];
        if document.path.is_none() {
            match document::untitled_path(&before) {
                Some(path) => document.set_path(path),
                None => {
                    self.notice = Some((
                        "There is no Documents folder to save it in.".to_owned(),
                        std::time::Instant::now(),
                    ));
                    return (false, Task::none());
                }
            }
        }
        match document.save() {
            Ok(()) => {
                let renamed = document.name() != before;
                let mut tasks = Vec::new();
                if renamed && document.told {
                    // The shell knew it by its old name.
                    document.told = false;
                    if let Some(connection) = self.service.clone() {
                        tasks.push(Task::perform(service::saved(connection, before), |_| {
                            Message::Told
                        }));
                    }
                }
                tasks.push(self.sync_unsaved(index));
                (true, Task::batch(tasks))
            }
            Err(problem) => {
                self.notice = Some((problem, std::time::Instant::now()));
                (false, Task::none())
            }
        }
    }

    /// Tells the shell when a document comes to have unsaved changes, or no longer has.
    fn sync_unsaved(&mut self, index: usize) -> Task<Message> {
        let Some(connection) = self.service.clone() else {
            return Task::none();
        };
        let document = &mut self.documents[index];
        let name = document.name();
        if document.modified && !document.told {
            document.told = true;
            Task::perform(service::unsaved(connection, name), |_| Message::Told)
        } else if !document.modified && document.told {
            document.told = false;
            Task::perform(service::saved(connection, name), |_| Message::Told)
        } else {
            Task::none()
        }
    }

    fn close_tab(&mut self, index: usize) -> Task<Message> {
        let document = self.documents.remove(index);
        let mut tasks = Vec::new();
        if document.told {
            if let Some(connection) = self.service.clone() {
                tasks.push(Task::perform(service::saved(connection, document.name()), |_| {
                    Message::Told
                }));
            }
        }
        if self.documents.is_empty() {
            self.new_document();
        }
        self.active = self.active.min(self.documents.len() - 1);
        if index < self.active {
            self.active -= 1;
        }
        self.amity = Amity::Tools;
        tasks.push(iced::widget::operation::focus(SOURCE_ID));
        Task::batch(tasks)
    }

    fn close(&mut self, choice: Choice) -> Task<Message> {
        let Some(closing) = self.closing.take() else {
            return Task::none();
        };
        let indices: Vec<usize> = match closing {
            Closing::Tab(index) => vec![index],
            Closing::Window => (0..self.documents.len())
                .filter(|index| self.documents[*index].modified)
                .collect(),
        };
        match choice {
            Choice::Cancel => return iced::widget::operation::focus(SOURCE_ID),
            Choice::Save => {
                let mut tasks = Vec::new();
                for index in &indices {
                    let (saved, task) = self.save(*index);
                    tasks.push(task);
                    if !saved {
                        // What could not be saved stays open; the status bar says why.
                        return Task::batch(tasks);
                    }
                }
            }
            Choice::Discard => {
                for index in &indices {
                    self.documents[*index].forget_changes();
                }
            }
        }
        match closing {
            Closing::Tab(index) => self.close_tab(index),
            Closing::Window => iced::exit(),
        }
    }

    /// Sends the selection to Amity with a tool's instruction, or with a question.
    fn ask_amity(&mut self, tool: Tool, question: String) -> Task<Message> {
        let document = self.document();
        let Some(selected) = document
            .content
            .selection()
            .filter(|text| !text.trim().is_empty())
        else {
            return Task::none();
        };
        let intro = if tool == Tool::Ask {
            question
        } else {
            tool.instruction().to_owned()
        };
        let mut request = amityd::Request::new(format!("{intro}\n\n{selected}"));
        request.folder = document
            .path
            .as_deref()
            .and_then(|path| path.parent())
            .map(|folder| folder.to_owned());
        self.asked_about = Some(document.content.cursor());
        self.amity = Amity::Waiting(tool);
        Task::perform(
            async move {
                // Amity Cloud answers over the network: the window does not wait for it.
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(amityd::provider().ask(&request));
                });
                receiver.await.unwrap_or(Err(amityd::Error::Offline))
            },
            Message::Answered,
        )
    }

    /// The height of the area under the tab row.
    fn content_height(&self) -> f32 {
        (self.size.height - 2.0 - TITLE_BAR - 1.0 - TAB_BAR - 1.0 - 1.0 - STATUS_BAR).max(0.0)
    }

    /// The width the source's text wraps at.
    fn source_width(&self) -> f32 {
        let inner = self.size.width - 2.0;
        let pane = match self.shown_mode() {
            Mode::Source => inner,
            Mode::Split => (inner - 1.0) * f32::from(SOURCE_PART) / f32::from(SOURCE_PART + PREVIEW_PART),
            Mode::Preview => inner,
        };
        (pane - SOURCE_PAD.left - SOURCE_PAD.right).max(1.0)
    }

    /// How far down the source's text a position stands, from the top of the text.
    fn visual_top(&self, position: Position) -> f32 {
        let width = self.source_width();
        let mut measures = self.measures.borrow_mut();
        if measures.width != width {
            measures.heights.clear();
            measures.width = width;
        }
        let mut top = 0.0;
        for (index, line) in self.document().content.lines().enumerate() {
            if index == position.line {
                let mut end = position.column.min(line.text.len());
                while !line.text.is_char_boundary(end) {
                    end -= 1;
                }
                if end > 0 {
                    top += (measure(&line.text[..end], width) - SOURCE_LINE).max(0.0);
                }
                break;
            }
            let text = line.text.into_owned();
            let height = match measures.heights.get(&text) {
                Some(height) => *height,
                None => {
                    let height = measure(&text, width);
                    if measures.heights.len() > 20_000 {
                        measures.heights.clear();
                    }
                    measures.heights.insert(text, height);
                    height
                }
            };
            top += height;
        }
        top
    }

    /// Scrolls so that the cursor is in view.
    fn follow(&self) -> Task<Message> {
        if self.shown_mode() == Mode::Preview {
            return Task::none();
        }
        let top = SOURCE_PAD.top + self.visual_top(self.document().content.cursor().position);
        let height = self.content_height();
        let wanted = if top < self.scroll {
            top - SOURCE_PAD.top
        } else if top + SOURCE_LINE > self.scroll + height {
            top + SOURCE_LINE + SOURCE_PAD.bottom - height
        } else {
            return Task::none();
        };
        iced::widget::operation::scroll_to(
            SCROLL_ID,
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(wanted.max(0.0)),
            },
        )
    }

    /// The selection, first position first, when something is selected.
    fn selection(&self) -> Option<(Position, Position)> {
        let cursor = self.document().content.cursor();
        let anchor = cursor.selection?;
        let (a, b) = (anchor, cursor.position);
        let ordered = if (a.line, a.column) <= (b.line, b.column) {
            (a, b)
        } else {
            (b, a)
        };
        (ordered.0 != ordered.1).then_some(ordered)
    }

    /// The height of the source with its text and padding, at least the pane's.
    fn text_height(&self) -> f32 {
        let lines = self.document().content.line_count();
        let text = SOURCE_PAD.top
            + self.visual_top(Position {
                line: lines,
                column: 0,
            })
            + SOURCE_PAD.bottom;
        text.max(self.content_height())
    }

    /// A selection of whole lines, as one block: its top and height in the source.
    fn selection_block(&self) -> Option<(f32, f32)> {
        let (from, to) = self.selection()?;
        let content = &self.document().content;
        let end = content.line(to.line)?.text.len();
        let next_line = to.column == 0 && to.line > from.line;
        if from.column != 0 || !(to.column >= end || next_line) {
            return None;
        }
        let last = if next_line { to.line - 1 } else { to.line };
        let top = SOURCE_PAD.top
            + self.visual_top(Position {
                line: from.line,
                column: 0,
            });
        let bottom = SOURCE_PAD.top
            + self.visual_top(Position {
                line: last + 1,
                column: 0,
            });
        Some((top, (bottom - top).max(SOURCE_LINE)))
    }

    /// Where Amity's toolbar stands in the source pane: just above the selection, or
    /// below it when there is no room above.
    fn toolbar_place(&self) -> Option<(f32, f32)> {
        let (from, to) = self.selection()?;
        let selected = self.document().content.selection()?;
        if selected.trim().is_empty() {
            return None;
        }
        let x = SOURCE_PAD.left + TOOLBAR_INSET;
        let top = SOURCE_PAD.top + self.visual_top(from) - self.scroll;
        if top - TOOLBAR_HEIGHT >= 0.0 {
            return Some((x, top - TOOLBAR_HEIGHT));
        }
        let bottom = SOURCE_PAD.top + self.visual_top(to) + SOURCE_LINE - self.scroll;
        Some((
            x,
            bottom.clamp(0.0, (self.content_height() - TOOLBAR_HEIGHT).max(0.0)),
        ))
    }

    fn view(&self) -> Element<'_, Message> {
        let document = self.document();
        let place: Option<Element<'_, Message>> = document
            .path
            .as_deref()
            .and_then(|path| path.parent())
            .map(|folder| {
                label(
                    format!("— {}", document::tilde(folder)),
                    typography::WINDOW_TITLE.weight(400).size(13.0, 18.0),
                )
                .color(theme::muted())
                .into()
            });
        let title = window::title_bar_of_height(
            Some(art(Art::Notes, 18.0).into()),
            "Editor",
            place,
            Controls::ALL,
            Message::Window,
            TITLE_BAR,
            13.0,
        );
        let mode = self.shown_mode();
        let body: Element<'_, Message> = match mode {
            Mode::Source => self.source(),
            Mode::Preview => self.preview(),
            Mode::Split => row![
                container(self.source()).width(Length::FillPortion(SOURCE_PART)),
                container(space().width(1).height(Length::Fill)).style(|_| filled(divider())),
                container(self.preview()).width(Length::FillPortion(PREVIEW_PART)),
            ]
            .into(),
        };
        let content = column![
            title,
            self.tabs(),
            separator(),
            container(body).height(Length::Fill),
            container(space().height(1).width(Length::Fill)).style(|_| filled(status_line())),
            self.status(),
        ];
        let framed = window::frame(content, Message::Window);
        match self.closing {
            Some(closing) => stack![framed, opaque(center(self.confirm(closing)))].into(),
            None => framed,
        }
    }

    fn tabs(&self) -> Element<'_, Message> {
        let mut tabs = row![].height(TAB_BAR);
        for (index, document) in self.documents.iter().enumerate() {
            let active = index == self.active;
            let mut name = row![label(document.name(), TAB.weight(if active { 500 } else { 400 }))]
                .align_y(Alignment::Center)
                .spacing(9);
            if document.modified {
                name = name.push(amity_ui::controls::dot(theme::accent_soft(), 7.0));
            }
            let tab = pressable(container(name).height(TAB_BAR - 2.0).center_y(TAB_BAR - 2.0))
                .padding(Padding::from([0.0, 16.5]))
                .on_press(Message::Select(index))
                .style(move |status| {
                    if active {
                        Appearance::filled(theme::surface(), 0.0).text(theme::text())
                    } else if status.hovered {
                        Appearance::clear(0.0).text(theme::body())
                    } else {
                        Appearance::clear(0.0).text(theme::muted())
                    }
                });
            let line = container(space().height(2).width(Length::Fill)).style(move |_| {
                if active {
                    filled(theme::accent_color())
                } else {
                    container::Style::default()
                }
            });
            tabs = tabs.push(column![line, tab].width(Length::Shrink));
        }
        // Tabs that do not fit scroll sideways; the modes stay at the right.
        let tabs = scrollable(tabs)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(0).scroller_width(0),
            ))
            .width(Length::Fill);
        let mut bar = row![tabs].align_y(Alignment::Center);
        if self.document().is_markdown() {
            let selected = Mode::ALL.iter().position(|mode| *mode == self.mode).unwrap_or(1);
            let names: Vec<&str> = Mode::ALL.iter().map(|mode| mode.name()).collect();
            bar = bar.push(
                container(segmented_of_height(&names, selected, 26.0, 8.5, |index| {
                    Message::Mode(Mode::ALL[index])
                }))
                .padding(Padding {
                    right: 8.0,
                    ..Padding::ZERO
                }),
            );
        }
        container(bar)
            .width(Length::Fill)
            .height(TAB_BAR)
            .style(|_| filled(theme::sunken()))
            .into()
    }

    fn source(&self) -> Element<'_, Message> {
        let document = self.document();
        let selection = self
            .selection()
            .filter(|_| document.content.line_count() < LONG_DOCUMENT)
            .map(|(from, to)| ((from.line, from.column), (to.line, to.column)));
        let block = self.selection_block();
        let colours = markdown::Settings {
            markdown: document.is_markdown(),
            selection,
        };
        let editor = iced::widget::text_editor(&document.content)
            .id(SOURCE_ID)
            .on_action(Message::Edit)
            .font(source_font())
            .size(SOURCE_SIZE)
            .line_height(LineHeight::Absolute(SOURCE_LINE.into()))
            .padding(SOURCE_PAD)
            .wrapping(Wrapping::WordOrGlyph)
            .height(Length::Shrink)
            .min_height(self.content_height())
            .key_binding(binding)
            .style(move |_, _| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                placeholder: theme::muted(),
                value: markdown::colour::BRIGHT,
                // Whole lines are shown selected as one block behind them.
                selection: if block.is_some() {
                    Color::TRANSPARENT
                } else {
                    selection_fill()
                },
            })
            .highlight_with::<markdown::Source>(colours, markdown::format);
        let text: Element<'_, Message> = match block {
            // A stack is as large as its first layer: one as tall as the text, and a line
            // more, so that nothing of it is cut off.
            Some((top, height)) => stack![
                space()
                    .width(Length::Fill)
                    .height(self.text_height() + SOURCE_LINE),
                container(container(space().width(Length::Fill).height(height)).style(|_| {
                    container::Style {
                        background: Some(Background::Color(selection_fill())),
                        border: Border::default().rounded(4),
                        ..container::Style::default()
                    }
                }))
                .padding(Padding {
                    top,
                    left: SOURCE_PAD.left - 0.5,
                    right: SOURCE_PAD.right,
                    bottom: 0.0,
                })
                .width(Length::Fill),
                editor,
            ]
            .into(),
            None => editor.into(),
        };
        let scroller = scrollable(text)
            .id(SCROLL_ID)
            .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
            .style(amity_ui::scroll::style)
            .width(Length::Fill)
            .height(Length::Fill);
        let mut layers = stack![scroller].width(Length::Fill).height(Length::Fill);
        if let Some((x, y)) = self.toolbar_place() {
            layers = layers.push(
                container(self.toolbar())
                    .padding(Padding {
                        top: y,
                        left: x,
                        ..Padding::ZERO
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }
        container(layers)
            .style(|_| filled(theme::surface()))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn preview(&self) -> Element<'_, Message> {
        let page = markdown::view(&self.document().preview, Message::Toggle, Message::Link);
        container(
            scrollable(container(page).padding(PREVIEW_PAD))
                .style(amity_ui::scroll::style)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .style(|_| filled(theme::sunken()))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// Amity's toolbar on the selection, or its question, wait, answer or failure.
    fn toolbar(&self) -> Element<'_, Message> {
        let card = |content: Element<'static, Message>| -> Element<'static, Message> {
            container(content)
                .style(|_| container::Style {
                    background: Some(Background::Color(toolbar_fill())),
                    border: Border {
                        color: theme::tinted(accent::VIOLET_MID, 45),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    shadow: lift(),
                    ..container::Style::default()
                })
                .into()
        };
        let mark = || {
            container(emblem(18.0)).padding(Padding {
                right: 5.0,
                ..Padding::ZERO
            })
        };
        match &self.amity {
            Amity::Tools => {
                let tool = |tool: Tool| {
                    let color = if tool == Tool::Ask {
                        theme::body()
                    } else {
                        markdown::colour::BRIGHT
                    };
                    pressable(label(tool.name(), TOOL).color(color))
                        .height(24)
                        .padding(Padding::from([0.0, 11.5]))
                        .center()
                        .on_press(Message::Use(tool))
                        .style(|status| {
                            if status.hovered || status.pressed || status.focused {
                                Appearance::filled(theme::tinted(accent::VIOLET, 24), 6.0)
                            } else {
                                Appearance::clear(6.0)
                            }
                        })
                };
                let bar = row![
                    mark(),
                    tool(Tool::Rewrite),
                    tool(Tool::Shorten),
                    tool(Tool::Tasks),
                    container(space().width(1).height(20)).style(|_| filled(theme::tinted(ink::TEXT, 12))),
                    tool(Tool::Ask),
                ]
                .spacing(3.5)
                .align_y(Alignment::Center);
                card(
                    container(bar)
                        .height(TOOLBAR_HEIGHT - 2.0)
                        .center_y(TOOLBAR_HEIGHT - 2.0)
                        .padding(Padding {
                            left: 10.0,
                            right: 5.0,
                            ..Padding::ZERO
                        })
                        .into(),
                )
            }
            Amity::Asking(question) => {
                let field = text_input("Ask Amity about the selection", question)
                    .id(ASK_ID)
                    .on_input(Message::Question)
                    .on_submit(Message::Ask)
                    .font(font(TOOL))
                    .size(TOOL.size)
                    .padding(Padding::from([2.0, 4.0]))
                    .width(320)
                    .style(|_, _| text_input::Style {
                        background: Background::Color(Color::TRANSPARENT),
                        border: Border::default(),
                        icon: theme::muted(),
                        placeholder: theme::muted(),
                        value: markdown::colour::BRIGHT,
                        selection: Color {
                            a: 0.3,
                            ..theme::accent_color()
                        },
                    });
                let bar = row![mark(), field].spacing(4).align_y(Alignment::Center);
                card(
                    container(bar)
                        .height(TOOLBAR_HEIGHT - 2.0)
                        .center_y(TOOLBAR_HEIGHT - 2.0)
                        .padding(Padding {
                            left: 10.0,
                            right: 10.0,
                            ..Padding::ZERO
                        })
                        .into(),
                )
            }
            Amity::Waiting(tool) => {
                let doing = match tool {
                    Tool::Rewrite => "Rewriting…",
                    Tool::Shorten => "Shortening…",
                    Tool::Tasks => "Turning into tasks…",
                    Tool::Ask => "Asking…",
                };
                let bar = row![mark(), label(doing, TOOL).color(theme::muted())].align_y(Alignment::Center);
                card(
                    container(bar)
                        .height(TOOLBAR_HEIGHT - 2.0)
                        .center_y(TOOLBAR_HEIGHT - 2.0)
                        .padding(Padding {
                            left: 10.0,
                            right: 14.0,
                            ..Padding::ZERO
                        })
                        .into(),
                )
            }
            Amity::Answer { text, replaces } => {
                let mut buttons = row![
                    space().width(Length::Fill),
                    button("Dismiss", ButtonKind::Secondary, ButtonSize::Compact).on_press(Message::Dismiss)
                ]
                .spacing(8);
                if *replaces {
                    buttons = buttons.push(
                        button("Replace selection", ButtonKind::Primary, ButtonSize::Compact)
                            .on_press(Message::Replace),
                    );
                }
                let body = column![
                    row![
                        emblem(16.0),
                        label("Amity", typography::LABEL_STRONG).color(theme::text())
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    scrollable(label(text.clone(), typography::BODY).color(markdown::colour::BRIGHT))
                        .height(Length::Shrink)
                        .style(amity_ui::scroll::style),
                    buttons,
                ]
                .spacing(10)
                .width(440);
                card(container(body).padding(14).max_height(320).into())
            }
            Amity::Failed(problem) => {
                let bar = row![
                    mark(),
                    label(problem.clone(), TOOL).color(theme::warning()),
                    button("Dismiss", ButtonKind::Quiet, ButtonSize::Compact).on_press(Message::Dismiss),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                card(
                    container(bar)
                        .height(TOOLBAR_HEIGHT - 2.0)
                        .center_y(TOOLBAR_HEIGHT - 2.0)
                        .padding(Padding {
                            left: 10.0,
                            right: 6.0,
                            ..Padding::ZERO
                        })
                        .into(),
                )
            }
        }
    }

    fn status(&self) -> Element<'_, Message> {
        let document = self.document();
        let text = document.text();
        let cursor = document.content.cursor();
        let line = document
            .content
            .line(cursor.position.line)
            .map(|line| line.text.into_owned())
            .unwrap_or_default();
        let column = line
            .get(..cursor.position.column.min(line.len()))
            .map_or(0, |before| before.chars().count());
        let mut place = format!("Ln {}, Col {}", cursor.position.line + 1, column + 1);
        if let Some(selected) = self.selection().and(document.content.selection()) {
            let count = document::words(&selected);
            place.push_str(&format!(
                " · {count} {} selected",
                if count == 1 { "word" } else { "words" }
            ));
        }
        let count = document::words(&text);
        let words = format!("{count} {}", if count == 1 { "word" } else { "words" });
        let (right, color) = match &self.notice {
            Some((notice, _)) => (notice.clone(), theme::warning()),
            None => (saved_words(document), theme::muted()),
        };
        let row = row![
            label(document.language(), STATUS).color(theme::muted()),
            label(words, STATUS).color(theme::muted()),
            label(place, STATUS).color(theme::muted()),
            space().width(Length::Fill),
            label(right, STATUS).color(color),
        ]
        .spacing(15.0)
        .align_y(Alignment::Center);
        container(row)
            .width(Length::Fill)
            .height(STATUS_BAR)
            .center_y(STATUS_BAR)
            .padding(Padding {
                left: 11.0,
                right: 12.5,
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

    /// "Save the changes to notes.md?" before closing a document or the window.
    fn confirm(&self, closing: Closing) -> Element<'_, Message> {
        let names: Vec<String> = match closing {
            Closing::Tab(index) => vec![self.documents[index].name()],
            Closing::Window => self
                .documents
                .iter()
                .filter(|document| document.modified)
                .map(Document::name)
                .collect(),
        };
        let question = match names.as_slice() {
            [one] => format!("Save the changes to {one}?"),
            many => format!("Save the changes to {} documents?", many.len()),
        };
        let card = column![
            label(question, typography::LABEL_STRONG.size(16.0, 22.0)).color(theme::text()),
            label("If they are not saved, they are lost.", typography::BODY).color(theme::body()),
            row![
                button("Don't save", ButtonKind::DangerOutline, ButtonSize::Default)
                    .on_press(Message::Close(Choice::Discard)),
                space().width(Length::Fill),
                button("Cancel", ButtonKind::Secondary, ButtonSize::Default)
                    .on_press(Message::Close(Choice::Cancel)),
                button("Save", ButtonKind::Primary, ButtonSize::Default)
                    .on_press(Message::Close(Choice::Save)),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .width(400);
        container(card)
            .padding(20)
            .style(|_| container::Style {
                background: Some(Background::Color(theme::raised())),
                border: Border {
                    color: theme::hairline(),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow: lift(),
                ..container::Style::default()
            })
            .into()
    }

    /// For the tests that press and type at the Editor: what the window shows of itself
    /// is written to the file `AMITY_EDITOR_STATE_FILE` names, after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_EDITOR_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let document = self.document();
        let cursor = document.content.cursor();
        let tasks: Vec<(String, bool)> = document
            .preview
            .iter()
            .filter_map(|block| match block {
                markdown::Block::Item {
                    marker: markdown::Marker::Task { done, .. },
                    spans,
                    ..
                } => Some((spans.iter().map(|span| span.text.as_str()).collect(), *done)),
                _ => None,
            })
            .collect();
        let state = serde_json::json!({
            "tabs": self.documents.iter().map(|document| serde_json::json!({
                "name": document.name(),
                "modified": document.modified,
                "told": document.told,
                "autosaved": document.autosaved.is_some(),
            })).collect::<Vec<_>>(),
            "active": self.active,
            "mode": self.shown_mode().name(),
            "text": document.text(),
            "cursor": [cursor.position.line, cursor.position.column],
            "selected": document.content.selection().filter(|_| self.selection().is_some()),
            "toolbar": self.toolbar_place().map(|(x, y)| [x, y]),
            "amity": match &self.amity {
                Amity::Tools => serde_json::json!("tools"),
                Amity::Asking(question) => serde_json::json!({"asking": question}),
                Amity::Waiting(tool) => serde_json::json!({"waiting": tool.name()}),
                Amity::Answer { text, replaces } => serde_json::json!({"answer": text, "replaces": replaces}),
                Amity::Failed(problem) => serde_json::json!({"failed": problem}),
            },
            "tasks": tasks,
            "headings": document.preview.iter().filter(|block| matches!(block, markdown::Block::Heading { .. })).count(),
            "status": saved_words(document),
            "notice": self.notice.as_ref().map(|(notice, _)| notice.clone()),
            "closing": self.closing.map(|closing| match closing { Closing::Tab(index) => format!("tab {index}"), Closing::Window => "window".to_owned() }),
            "connected": self.service.is_some(),
            "scroll": self.scroll,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// The right of the status bar: when the changes were kept, or the document saved.
fn saved_words(document: &Document) -> String {
    match (document.modified, document.autosaved, document.saved_at) {
        (true, Some(at), _) => format!("Autosaved {}", at.format("%H:%M")),
        (true, None, _) => "Not saved".to_owned(),
        (false, _, Some(at)) => format!("Saved {}", at.format("%H:%M")),
        (false, _, None) => String::new(),
    }
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// The shadow under Amity's toolbar and the dialog.
fn lift() -> iced::Shadow {
    iced::Shadow {
        color: Color {
            a: 0.45,
            ..Color::BLACK
        },
        offset: iced::Vector::new(0.0, 10.0),
        blur_radius: 28.0,
    }
}

/// The line between the source and the preview, and the one above the status bar
/// (screenshot 19).
fn divider() -> Color {
    Color::from_rgb8(0x1F, 0x1E, 0x31)
}

fn status_line() -> Color {
    Color::from_rgb8(0x20, 0x1F, 0x3C)
}

/// Selected text in the source: the accent at 27 % (screenshot 19).
fn selection_fill() -> Color {
    Color {
        a: 0.27,
        ..theme::accent_color()
    }
}

/// The kinds of file the Editor offers in the file chooser.
fn filters() -> amity_portal::Filters {
    [
        ("Markdown (.md)", vec!["*.md", "*.markdown"]),
        ("Text (.txt)", vec!["*.txt"]),
        ("All files", vec!["*"]),
    ]
    .into_iter()
    .map(|(name, globs)| {
        (
            name.to_owned(),
            globs.into_iter().map(|glob| (0, glob.to_owned())).collect(),
        )
    })
    .collect()
}

/// The fill of Amity's toolbar (screenshot 19).
fn toolbar_fill() -> Color {
    Color::from_rgb8(0x15, 0x13, 0x31)
}

fn source_font() -> iced::Font {
    font(typography::CODE)
}

/// The height of text in the source at a width, wrapped as the source wraps it.
fn measure(text: &str, width: f32) -> f32 {
    type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;
    let paragraph = Paragraph::with_text(iced::advanced::Text {
        content: text,
        bounds: Size::new(width, f32::INFINITY),
        size: SOURCE_SIZE.into(),
        line_height: LineHeight::Absolute(SOURCE_LINE.into()),
        font: source_font(),
        align_x: iced::advanced::text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::WordOrGlyph,
    });
    paragraph.min_bounds().height.max(SOURCE_LINE)
}

/// The source's keys: the usual ones, PageUp and PageDown by the screen, and the
/// Editor's shortcuts left to the window.
fn binding(press: KeyPress) -> Option<Binding<Message>> {
    match press.key.as_ref() {
        // Escape is the window's (it puts Amity's toolbar back): the text keeps the keyboard.
        Key::Named(Named::Escape) => return None,
        Key::Named(named @ (Named::PageUp | Named::PageDown)) if !press.modifiers.command() => {
            let direction = if named == Named::PageUp { -1 } else { 1 };
            return Some(Binding::Custom(Message::Page(direction, press.modifiers.shift())));
        }
        _ => {}
    }
    if press.modifiers.command() {
        let standard = matches!(press.key.as_ref(), Key::Character("c" | "x" | "v" | "a"))
            || matches!(press.key, Key::Named(_))
                && !matches!(
                    press.key.as_ref(),
                    Key::Named(Named::Tab | Named::PageUp | Named::PageDown)
                );
        if !standard {
            return None;
        }
    }
    Binding::from_key_press(press)
}

/// The Editor's shortcuts, wherever the keyboard is.
fn shortcut(event: iced::Event, _status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
        return None;
    };
    // With Shift held a letter comes as a capital.
    let letter = match key.as_ref() {
        Key::Character(letter) => letter.to_lowercase(),
        _ => String::new(),
    };
    let shortcut = match (key.as_ref(), letter.as_str()) {
        (Key::Named(Named::Escape), _) => Shortcut::Escape,
        _ if !modifiers.command() => return None,
        (_, "s") if modifiers.shift() => Shortcut::SaveAs,
        (_, "s") => Shortcut::Save,
        (_, "o") => Shortcut::Open,
        (_, "w") => Shortcut::Close,
        (_, "z") if modifiers.shift() => Shortcut::Redo,
        (_, "z") => Shortcut::Undo,
        (_, "y") => Shortcut::Redo,
        (_, "n") => Shortcut::New,
        (Key::Named(Named::Tab), _) if modifiers.shift() => Shortcut::PreviousTab,
        (Key::Named(Named::Tab), _) => Shortcut::NextTab,
        (Key::Named(Named::PageDown), _) => Shortcut::NextTab,
        (Key::Named(Named::PageUp), _) => Shortcut::PreviousTab,
        _ => return None,
    };
    Some(Message::Key(shortcut))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editors_shortcuts_are_left_to_the_window() {
        let press = |key: Key, modifiers: keyboard::Modifiers| KeyPress {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            modifiers,
            text: None,
            status: text_editor::Status::Focused { is_hovered: false },
        };
        assert!(binding(press(Key::Character("s".into()), keyboard::Modifiers::CTRL)).is_none());
        assert!(binding(press(Key::Character("z".into()), keyboard::Modifiers::CTRL)).is_none());
        assert!(matches!(
            binding(press(Key::Character("c".into()), keyboard::Modifiers::CTRL)),
            Some(Binding::Copy)
        ));
        assert!(matches!(
            binding(press(Key::Named(Named::PageDown), keyboard::Modifiers::SHIFT)),
            Some(Binding::Custom(Message::Page(1, true)))
        ));
        // Escape stays the window's; Ctrl+PageDown goes to the next document.
        assert!(binding(press(Key::Named(Named::Escape), keyboard::Modifiers::empty())).is_none());
        assert!(binding(press(Key::Named(Named::PageDown), keyboard::Modifiers::CTRL)).is_none());
    }
}
