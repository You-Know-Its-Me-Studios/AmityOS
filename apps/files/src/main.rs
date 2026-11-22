//! Files (design screenshot 08): folders and files as a grid or a list, with the places,
//! workspaces and disk beside them; the Git state of a folder in a repository; the
//! details of what is selected, with its start, Amity's summary, the application that
//! opens it and its changes; search, which can ask Amity; renaming, the trash, copying.
//!
//! `amity-files [FOLDER or FILE]`

mod fs;
mod open;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use amity_ui::{
    icon::{art, emblem, icon, Art, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, Controls, WindowAction},
};
use iced::{
    keyboard::{self, key::Named, Key},
    widget::{
        column, container, image, row, scrollable, space, stack, svg, text::Wrapping, text_input, Column, Row,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Subscription, Task,
};

use fs::{Git, Item};

const APP_ID: &str = "org.amityos.Files";
const SEARCH_ID: &str = "files-search";
const RENAME_ID: &str = "files-rename";
// Measured on screenshot 08.
const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 755.0;
const TITLE_BAR: f32 = 56.0;
const SIDEBAR: f32 = 219.0;
const DETAILS: f32 = 341.0;
const STATUS: f32 = 30.0;
const CELL: f32 = 135.6;
const TILE: f32 = 127.0;
const COLUMNS: usize = 5;
const PAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="48" viewBox="0 0 40 48"><path d="M3 0h26l11 11v34a3 3 0 0 1-3 3H3a3 3 0 0 1-3-3V3a3 3 0 0 1 3-3z" fill="#1E1B4B"/><path d="M29 0l11 11h-8a3 3 0 0 1-3-3z" fill="#7C3AED"/></svg>"##;
const SETTINGS_PAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="48" viewBox="0 0 40 48"><path d="M3 0h26l11 11v34a3 3 0 0 1-3 3H3a3 3 0 0 1-3-3V3a3 3 0 0 1 3-3z" fill="#283244"/><path d="M29 0l11 11h-8a3 3 0 0 1-3-3z" fill="#4B5563"/></svg>"##;
const WORKSPACE_COLOURS: [Color; 5] = [
    Color::from_rgb8(0xA7, 0x8B, 0xFA),
    Color::from_rgb8(0x60, 0xA5, 0xFA),
    Color::from_rgb8(0x67, 0xE8, 0xF9),
    Color::from_rgb8(0xF0, 0xAB, 0xFC),
    Color::from_rgb8(0x4A, 0xDE, 0x80),
];
const CHOSEN: Color = Color::from_rgb8(0x24, 0x1A, 0x47);
const TILE_EDGE: Color = Color::from_rgb8(0x6B, 0x60, 0x99);
const FIELD: Color = Color::from_rgb8(0x1F, 0x1E, 0x3A);
const FIELD_EDGE: Color = Color::from_rgb8(0x47, 0x42, 0x6A);
const CARD_EDGE: Color = Color::from_rgb8(0x24, 0x23, 0x36);
const SUMMARY: Color = Color::from_rgb8(0x17, 0x11, 0x32);
const SUMMARY_EDGE: Color = Color::from_rgb8(0x4A, 0x3E, 0x7E);

fn main() -> iced::Result {
    let start = std::env::args_os().nth(1).map(PathBuf::from);
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(move || Files::new(start.clone()), Files::update, Files::view)
        .title(Files::title)
        .subscription(Files::subscription)
        .theme(|_: &Files| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// A place in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    name: String,
    path: PathBuf,
}

/// Amity's card in the details: asked to summarize the selection, or a question typed in
/// the search.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Amity {
    Idle,
    Waiting,
    Answer(String),
    Failed(String),
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Go(PathBuf),
    Back,
    Forward,
    Up,
    Press(usize),
    View(bool),
    Search(String),
    SearchSubmit,
    Summarize,
    Answered(PathBuf, Result<amityd::Reply, amityd::Error>),
    ShowChanges,
    Open,
    Thumbnail(PathBuf, Option<image::Handle>),
    Key(Key, keyboard::Modifiers),
    Rename(String),
    RenameDone,
    Restore,
    EmptyTrash,
    Tick,
}

struct Files {
    home: PathBuf,
    folder: PathBuf,
    items: Vec<Item>,
    problem: Option<String>,
    git: Option<Git>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    selected: Option<usize>,
    grid: bool,
    hidden: bool,
    search: String,
    /// The items a search found under the folder.
    found: Option<Vec<Item>>,
    amity: Amity,
    /// What Amity was asked about: the selected item, or the folder.
    asked: Option<PathBuf>,
    changes: Option<Result<String, String>>,
    renaming: Option<String>,
    clipboard: Option<(Vec<PathBuf>, bool)>,
    places: Vec<Place>,
    workspaces: Vec<Place>,
    disk: Option<(u64, u64)>,
    catalogue: Vec<amity_apps::DesktopEntry>,
    thumbnails: HashMap<PathBuf, image::Handle>,
    notice: Option<String>,
    seen: Option<SystemTime>,
    /// What was last put in the trash, to be put back with Ctrl+Z.
    trashed: Option<PathBuf>,
}

impl Files {
    fn new(start: Option<PathBuf>) -> (Files, Task<Message>) {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let places = [
            ("Home", home.clone()),
            ("Desktop", home.join("Desktop")),
            ("Downloads", home.join("Downloads")),
            ("Trash", fs::trash_folder().join("files")),
        ]
        .into_iter()
        .filter(|(name, path)| *name == "Trash" || path.is_dir())
        .map(|(name, path)| Place {
            name: name.to_owned(),
            path,
        })
        .collect();
        let workspaces = amity_fs::projects::find(&home, 6)
            .into_iter()
            .map(|project| Place {
                name: project.name,
                path: project.path,
            })
            .collect();
        let (folder, select) = match start.and_then(|path| std::path::absolute(path).ok()) {
            Some(path) if path.is_dir() => (path, None),
            Some(path) => (
                path.parent().map(Path::to_owned).unwrap_or_else(|| home.clone()),
                Some(path),
            ),
            None => (home.clone(), None),
        };
        let mut files = Files {
            disk: fs::disk(&home),
            home,
            folder: folder.clone(),
            items: Vec::new(),
            problem: None,
            git: None,
            back: Vec::new(),
            forward: Vec::new(),
            selected: None,
            grid: true,
            hidden: false,
            search: String::new(),
            found: None,
            amity: Amity::Idle,
            asked: None,
            changes: None,
            renaming: None,
            clipboard: None,
            places,
            workspaces,
            catalogue: amity_apps::installed_applications(),
            thumbnails: HashMap::new(),
            notice: None,
            seen: None,
            trashed: None,
        };
        let task = files.load(folder);
        if let Some(path) = select {
            files.selected = files.items.iter().position(|item| item.path == path);
        }
        files.write_state();
        (files, task)
    }

    fn title(&self) -> String {
        let name = self
            .folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "/".to_owned());
        format!("{name} — Files")
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick),
            iced::event::listen_with(|event, status, _window| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    // Typing in a field stays there, but Escape and Enter still count.
                    if status == iced::event::Status::Captured && !matches!(key, Key::Named(Named::Escape)) {
                        return None;
                    }
                    Some(Message::Key(key, modifiers))
                }
                _ => None,
            }),
        ])
    }

    fn in_trash(&self) -> bool {
        self.folder == fs::trash_folder().join("files")
    }

    /// Shows a folder: its items, its Git state, the thumbnails of its pictures.
    fn load(&mut self, folder: PathBuf) -> Task<Message> {
        if folder == fs::trash_folder().join("files") {
            let _ = std::fs::create_dir_all(&folder);
        }
        match fs::list(&folder, self.hidden) {
            Ok(items) => {
                self.items = items;
                self.problem = None;
            }
            Err(problem) => {
                self.items.clear();
                self.problem = Some(problem);
            }
        }
        self.seen = std::fs::metadata(&folder)
            .and_then(|metadata| metadata.modified())
            .ok();
        self.git = fs::git(&folder);
        self.folder = folder;
        self.selected = None;
        self.found = None;
        self.amity = Amity::Idle;
        self.changes = None;
        self.renaming = None;
        self.thumbnails_for()
    }

    fn reload(&mut self) -> Task<Message> {
        let selected = self
            .selected
            .and_then(|index| self.items.get(index))
            .map(|item| item.path.clone());
        let folder = self.folder.clone();
        let (found, amity, changes) = (self.found.take(), self.amity.clone(), self.changes.take());
        let task = self.load(folder);
        self.found = found;
        self.amity = amity;
        self.changes = changes;
        self.selected = selected.and_then(|path| self.items.iter().position(|item| item.path == path));
        task
    }

    fn thumbnails_for(&self) -> Task<Message> {
        let tasks: Vec<Task<Message>> = self
            .items
            .iter()
            .filter(|item| {
                fs::is_image(item) && item.size < 40_000_000 && !self.thumbnails.contains_key(&item.path)
            })
            .take(60)
            .map(|item| {
                let path = item.path.clone();
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        let source = path.clone();
                        std::thread::spawn(move || {
                            let picture = ::image::open(&source).ok().map(|picture| {
                                let small = picture.thumbnail(224, 168).to_rgba8();
                                image::Handle::from_rgba(small.width(), small.height(), small.into_raw())
                            });
                            let _ = sender.send(picture);
                        });
                        (path, receiver.await.ok().flatten())
                    },
                    |(path, handle)| Message::Thumbnail(path, handle),
                )
            })
            .collect();
        Task::batch(tasks)
    }

    /// The items shown: the search's, or the folder's narrowed by the words typed.
    fn shown(&self) -> Vec<&Item> {
        if let Some(found) = &self.found {
            return found.iter().collect();
        }
        let words = self.search.trim().to_lowercase();
        if words.is_empty() || looks_like_question(&words) {
            self.items.iter().collect()
        } else {
            self.items
                .iter()
                .filter(|item| item.name.to_lowercase().contains(&words))
                .collect()
        }
    }

    fn selected_item(&self) -> Option<&Item> {
        self.selected.and_then(|index| self.shown().get(index).copied())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn go(&mut self, folder: PathBuf) -> Task<Message> {
        if folder != self.folder {
            self.back.push(self.folder.clone());
            self.forward.clear();
        }
        self.search.clear();
        self.load(folder)
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Go(folder) => self.go(folder),
            Message::Back => match self.back.pop() {
                Some(folder) => {
                    self.forward.push(self.folder.clone());
                    self.load(folder)
                }
                None => Task::none(),
            },
            Message::Forward => match self.forward.pop() {
                Some(folder) => {
                    self.back.push(self.folder.clone());
                    self.load(folder)
                }
                None => Task::none(),
            },
            Message::Up => match self.folder.parent().map(Path::to_owned) {
                Some(parent) => self.go(parent),
                None => Task::none(),
            },
            Message::Press(index) => {
                if self.selected == Some(index) && self.renaming.is_none() {
                    return self.activate();
                }
                self.selected = Some(index);
                self.amity = Amity::Idle;
                self.changes = None;
                self.renaming = None;
                Task::none()
            }
            Message::View(grid) => {
                self.grid = grid;
                Task::none()
            }
            Message::Search(words) => {
                self.search = words;
                self.found = None;
                self.selected = None;
                Task::none()
            }
            Message::SearchSubmit => {
                let words = self.search.trim().to_owned();
                if words.is_empty() {
                    return Task::none();
                }
                self.selected = None;
                if looks_like_question(&words) {
                    // A question is asked of Amity, about the folder.
                    let folder = self.folder.clone();
                    return self.ask(folder, words);
                }
                self.found = Some(fs::search(&self.folder, &words));
                Task::none()
            }
            Message::Summarize => {
                let Some(item) = self.selected_item().cloned() else {
                    return Task::none();
                };
                // The file goes with the request; a folder is named.
                let text = format!(
                    "Summarize this {} for me: {}.",
                    if item.folder { "folder" } else { "file" },
                    item.name
                );
                self.ask(item.path.clone(), text)
            }
            Message::Answered(about, result) => {
                if self.asked.as_ref() == Some(&about) {
                    self.amity = match result {
                        Ok(reply) => Amity::Answer(reply.text),
                        Err(error) => Amity::Failed(error.to_string()),
                    };
                }
                Task::none()
            }
            Message::ShowChanges => {
                self.changes = match self.changes {
                    Some(_) => None,
                    None => self.selected_item().map(|item| fs::changes(&item.path)),
                };
                Task::none()
            }
            Message::Open => self.activate(),
            Message::Thumbnail(path, handle) => {
                if let Some(handle) = handle {
                    self.thumbnails.insert(path, handle);
                }
                Task::none()
            }
            Message::Key(key, modifiers) => self.key(key, modifiers),
            Message::Rename(name) => {
                if self.renaming.is_some() {
                    self.renaming = Some(name);
                }
                Task::none()
            }
            Message::RenameDone => {
                let (Some(name), Some(item)) = (self.renaming.clone(), self.selected_item().cloned()) else {
                    return Task::none();
                };
                let name = name.trim().to_owned();
                if let Err(problem) = fs::check_name(&name) {
                    self.notice = Some(problem);
                    return Task::none();
                }
                self.renaming = None;
                if name == item.name {
                    return Task::none();
                }
                let target = self.folder.join(&name);
                if target.symlink_metadata().is_ok() {
                    self.notice = Some(format!("{name} is there already."));
                    return Task::none();
                }
                match std::fs::rename(&item.path, &target) {
                    Ok(()) => {
                        let task = self.reload();
                        self.selected = self.items.iter().position(|item| item.path == target);
                        task
                    }
                    Err(error) => {
                        self.notice = Some(format!("{} could not be renamed: {error}", item.name));
                        Task::none()
                    }
                }
            }
            Message::Restore => {
                let Some(item) = self.selected_item().cloned() else {
                    return Task::none();
                };
                match fs::restore(&item.path) {
                    Ok(to) => {
                        self.notice = Some(format!(
                            "{} was put back in {}.",
                            item.name,
                            self.shown_path(to.parent().unwrap_or(Path::new("/")))
                        ))
                    }
                    Err(problem) => self.notice = Some(problem),
                }
                self.reload()
            }
            Message::EmptyTrash => {
                if let Err(problem) = fs::empty_trash() {
                    self.notice = Some(problem);
                }
                self.reload()
            }
            Message::Tick => {
                // Something changed in the folder: it is read again.
                let now = std::fs::metadata(&self.folder)
                    .and_then(|metadata| metadata.modified())
                    .ok();
                self.disk = fs::disk(&self.home);
                if now != self.seen && self.renaming.is_none() {
                    return self.reload();
                }
                Task::none()
            }
        }
    }

    /// Opens what is selected: a folder in this window, a file in its application.
    fn activate(&mut self) -> Task<Message> {
        let Some(item) = self.selected_item().cloned() else {
            return Task::none();
        };
        if item.folder {
            return self.go(item.path);
        }
        let kind = open::mime_type(&item.path, false);
        let target = item.path.display().to_string();
        let result = match open::opener(kind, &self.catalogue) {
            Some(entry) => amity_apps::Launcher::detect()
                .launch(entry, &[target])
                .map(|_| ())
                .map_err(|error| format!("{error:?}")),
            None => std::process::Command::new("xdg-open")
                .arg(&item.path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(|_| ())
                .map_err(|error| error.to_string()),
        };
        self.notice = Some(match result {
            Ok(()) => format!("{} was opened.", item.name),
            Err(problem) => format!("{} could not be opened: {problem}", item.name),
        });
        Task::none()
    }

    fn ask(&mut self, about: PathBuf, text: String) -> Task<Message> {
        let mut request = amityd::Request::new(text);
        if about.is_file() {
            request.attachment = Some(about.clone());
        }
        request.folder = Some(if about.is_dir() {
            about.clone()
        } else {
            about
                .parent()
                .map(Path::to_owned)
                .unwrap_or_else(|| self.folder.clone())
        });
        self.amity = Amity::Waiting;
        self.asked = Some(about.clone());
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(amityd::provider().ask(&request));
                });
                receiver.await.unwrap_or(Err(amityd::Error::Offline))
            },
            move |result| Message::Answered(about.clone(), result),
        )
    }

    fn key(&mut self, key: Key, modifiers: keyboard::Modifiers) -> Task<Message> {
        let count = self.shown().len();
        let step = |files: &mut Files, by: i32| {
            if count == 0 {
                return;
            }
            let next = match files.selected {
                Some(index) => (index as i32 + by).clamp(0, count as i32 - 1) as usize,
                None => 0,
            };
            files.selected = Some(next);
            files.amity = Amity::Idle;
            files.changes = None;
        };
        let columns = if self.grid { COLUMNS as i32 } else { 1 };
        match key.as_ref() {
            Key::Named(Named::Escape) => {
                if self.renaming.is_some() {
                    self.renaming = None;
                } else if !self.search.is_empty() || self.found.is_some() {
                    self.search.clear();
                    self.found = None;
                    self.amity = Amity::Idle;
                }
                Task::none()
            }
            Key::Named(Named::ArrowLeft) if modifiers.alt() => self.perform(Message::Back),
            Key::Named(Named::ArrowRight) if modifiers.alt() => self.perform(Message::Forward),
            Key::Named(Named::ArrowUp) if modifiers.alt() => self.perform(Message::Up),
            Key::Named(Named::Backspace) => self.perform(Message::Back),
            Key::Named(Named::ArrowLeft) => {
                step(self, -1);
                Task::none()
            }
            Key::Named(Named::ArrowRight) => {
                step(self, 1);
                Task::none()
            }
            Key::Named(Named::ArrowUp) => {
                step(self, -columns);
                Task::none()
            }
            Key::Named(Named::ArrowDown) => {
                step(self, columns);
                Task::none()
            }
            Key::Named(Named::Enter) => self.activate(),
            Key::Named(Named::F2) => {
                if let Some(item) = self.selected_item() {
                    self.renaming = Some(item.name.clone());
                    return iced::widget::operation::focus(RENAME_ID);
                }
                Task::none()
            }
            Key::Named(Named::Delete) => {
                let Some(item) = self.selected_item().cloned() else {
                    return Task::none();
                };
                if self.in_trash() {
                    self.notice = Some("Empty the trash to remove things for good.".to_owned());
                    return Task::none();
                }
                match fs::trash(&item.path) {
                    Ok(kept) => {
                        self.notice = Some(format!("{} was put in the trash.", item.name));
                        self.trashed = Some(kept);
                    }
                    Err(problem) => self.notice = Some(problem),
                }
                self.reload()
            }
            Key::Character(letter) if modifiers.command() => match letter.to_lowercase().as_str() {
                "f" => iced::widget::operation::focus(SEARCH_ID),
                // A file's changes, shown or hidden.
                "d" => self.perform(Message::ShowChanges),
                // What was last put in the trash comes back (in the trash: what is selected).
                "z" => {
                    if self.in_trash() && self.selected_item().is_some() {
                        return self.perform(Message::Restore);
                    }
                    let Some(kept) = self.trashed.take() else {
                        return Task::none();
                    };
                    match fs::restore(&kept) {
                        Ok(to) => {
                            self.notice = Some(format!(
                                "{} was put back.",
                                to.file_name()
                                    .map(|name| name.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            ))
                        }
                        Err(problem) => self.notice = Some(problem),
                    }
                    self.reload()
                }
                "h" => {
                    self.hidden = !self.hidden;
                    self.reload()
                }
                "c" | "x" => {
                    if let Some(item) = self.selected_item().cloned() {
                        let moving = letter.eq_ignore_ascii_case("x");
                        self.clipboard = Some((vec![item.path.clone()], moving));
                        self.notice = Some(format!(
                            "{} {}.",
                            item.name,
                            if moving {
                                "will be moved where it is pasted"
                            } else {
                                "was copied"
                            }
                        ));
                    }
                    Task::none()
                }
                "v" => {
                    let Some((paths, moving)) = self.clipboard.clone() else {
                        return Task::none();
                    };
                    match fs::paste(&paths, &self.folder, moving) {
                        Ok(count) => {
                            self.notice = Some(format!(
                                "{count} {} {}.",
                                if count == 1 { "item was" } else { "items were" },
                                if moving { "moved here" } else { "copied here" }
                            ));
                            if moving {
                                self.clipboard = None;
                            }
                        }
                        Err(problem) => self.notice = Some(problem),
                    }
                    self.reload()
                }
                "n" if modifiers.shift() => {
                    let name = fs::free_name(&self.folder, "New folder");
                    let path = self.folder.join(&name);
                    if let Err(error) = std::fs::create_dir(&path) {
                        self.notice = Some(format!("A folder could not be made here: {error}"));
                        return Task::none();
                    }
                    let task = self.reload();
                    self.selected = self.items.iter().position(|item| item.path == path);
                    self.renaming = Some(name);
                    Task::batch([task, iced::widget::operation::focus(RENAME_ID)])
                }
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// A folder as the window shows it: the home folder as "~".
    fn shown_path(&self, folder: &Path) -> String {
        amity_fs::usage::tilde(folder, &self.home)
    }

    fn view(&self) -> Element<'_, Message> {
        let body = row![
            container(self.sidebar())
                .width(SIDEBAR)
                .height(Length::Fill)
                .style(|_| filled(theme::sunken())),
            container(space().width(1).height(Length::Fill))
                .style(|_| filled(Color::from_rgb8(0x19, 0x18, 0x29))),
            container(self.items_view())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| filled(theme::surface())),
            container(space().width(1).height(Length::Fill))
                .style(|_| filled(Color::from_rgb8(0x19, 0x18, 0x29))),
            container(self.details())
                .width(DETAILS)
                .height(Length::Fill)
                .style(|_| filled(theme::sunken())),
        ]
        .height(Length::Fill);
        let content = column![
            self.title_bar(),
            line(Color::from_rgb8(0x23, 0x22, 0x3E)),
            body,
            line(Color::from_rgb8(0x20, 0x1F, 0x3C)),
            self.status()
        ];
        window::frame(content, Message::Window)
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let arrow = |symbol: Icon, enabled: bool, press: Message| {
            pressable(icon(
                symbol,
                17.0,
                if enabled {
                    Color::from_rgb8(0xE4, 0xE1, 0xF7)
                } else {
                    Color::from_rgb8(0x5E, 0x5A, 0x85)
                },
            ))
            .width(34)
            .height(34)
            .center()
            .on_press_maybe(enabled.then_some(press))
            .style(move |status| {
                if enabled && status.hovered {
                    Appearance::filled(theme::hover_fill(), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            })
        };
        // The way here, from the home folder (or the root outside it).
        let (start, rest) = match self.folder.strip_prefix(&self.home) {
            Ok(rest) => (("Home".to_owned(), self.home.clone()), rest.to_owned()),
            Err(_) => (
                ("/".to_owned(), PathBuf::from("/")),
                self.folder.strip_prefix("/").unwrap_or(&self.folder).to_owned(),
            ),
        };
        let mut crumbs = vec![start.clone()];
        let mut path = start.1;
        for part in rest.components() {
            path.push(part);
            crumbs.push((part.as_os_str().to_string_lossy().into_owned(), path.clone()));
        }
        if self.in_trash() {
            crumbs = vec![("Trash".to_owned(), self.folder.clone())];
        }
        let count = crumbs.len();
        let mut way: Row<'_, Message> = row![].spacing(8).align_y(Alignment::Center);
        for (index, (name, path)) in crumbs.into_iter().enumerate() {
            let last = index + 1 == count;
            if index > 0 {
                way = way.push(
                    label("/", typography::BODY.size(16.0, 22.0)).color(Color::from_rgb8(0x5E, 0x5A, 0x85)),
                );
            }
            way = way.push(
                pressable(
                    label(
                        name,
                        if last {
                            typography::LABEL_STRONG.size(17.0, 22.0)
                        } else {
                            typography::BODY.size(16.0, 22.0)
                        },
                    )
                    .color(if last { theme::text() } else { theme::muted() })
                    .wrapping(Wrapping::None),
                )
                .on_press(Message::Go(path))
                .style(|_| Appearance::clear(4.0)),
            );
        }
        if let Some(git) = &self.git {
            let words = if git.changed == 0 {
                git.branch.clone()
            } else {
                format!("{} · {} changed", git.branch, git.changed)
            };
            way = way.push(space().width(12)).push(
                container(
                    label(words, typography::CODE.size(14.0, 20.0))
                        .color(Color::from_rgb8(0x93, 0xC5, 0xFD))
                        .wrapping(Wrapping::None),
                )
                .padding(Padding::from([2.0, 10.0]))
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(0x1E, 0x26, 0x4C))),
                    border: Border::default().rounded(7),
                    ..container::Style::default()
                }),
            );
        }
        let search = text_input("Search, or ask a question…", &self.search)
            .id(SEARCH_ID)
            .on_input(Message::Search)
            .on_submit(Message::SearchSubmit)
            .font(font(typography::BODY))
            .size(15.0)
            .padding(Padding {
                top: 10.5,
                right: 12.0,
                bottom: 7.5,
                left: 0.0,
            })
            .style(|_, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: theme::muted(),
                placeholder: Color::from_rgb8(0x75, 0x75, 0x75),
                value: theme::text(),
                selection: Color {
                    a: 0.35,
                    ..theme::accent_color()
                },
            });
        let search = container(
            row![
                icon(Icon::Search, 15.0, Color::from_rgb8(0xC4, 0xB5, 0xFD)),
                search
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(339)
        .height(37.5)
        .padding(Padding {
            left: 15.5,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(FIELD)),
            border: Border {
                color: FIELD_EDGE,
                width: 1.0,
                radius: 11.0.into(),
            },
            ..container::Style::default()
        });
        let view_button = |symbol: Icon, grid: bool| {
            let on = self.grid == grid;
            pressable(icon(symbol, 15.0, if on { theme::text() } else { theme::body() }))
                .width(28)
                .height(29)
                .center()
                .on_press(Message::View(grid))
                .style(move |status| {
                    if on {
                        Appearance::filled(Color::from_rgb8(0x3F, 0x30, 0x72), 7.0)
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 7.0)
                    } else {
                        Appearance::clear(7.0)
                    }
                })
        };
        let views = container(row![view_button(Icon::Grid, true), view_button(Icon::List, false)].spacing(4))
            .padding(4)
            .style(|_| container::Style {
                background: Some(Background::Color(FIELD)),
                border: Border::default().rounded(10),
                ..container::Style::default()
            });
        let bar = row![
            arrow(Icon::ChevronLeft, !self.back.is_empty(), Message::Back),
            space().width(12),
            arrow(Icon::ChevronRight, !self.forward.is_empty(), Message::Forward),
            space().width(18),
            container(scrollable(way).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(0).scroller_width(0)
            )))
            .width(Length::Fill),
            iced::widget::mouse_area(container(space()).width(10).height(TITLE_BAR))
                .on_press(Message::Window(WindowAction::Move))
                .on_double_click(Message::Window(WindowAction::ToggleMaximize)),
            search,
            space().width(11),
            views,
            space().width(8),
            window::controls(Controls::CLOSE, Message::Window),
        ]
        .align_y(Alignment::Center)
        .padding(Padding {
            left: 13.0,
            right: 3.0,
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

    fn sidebar(&self) -> Element<'_, Message> {
        let heading = |words: &str| {
            container(
                label(
                    words.to_uppercase(),
                    typography::CAPTION.weight(600).size(12.0, 16.0),
                )
                .color(theme::muted()),
            )
            .padding(Padding {
                left: 10.5,
                ..Padding::ZERO
            })
        };
        let current = self
            .places
            .iter()
            .chain(&self.workspaces)
            .filter(|place| self.folder.starts_with(&place.path))
            .max_by_key(|place| place.path.components().count())
            .map(|place| place.path.clone());
        let entry = |place: &Place, dot: Option<Color>| {
            let chosen = current.as_ref() == Some(&place.path);
            let mut inside = row![].spacing(10.5).align_y(Alignment::Center);
            if let Some(colour) = dot {
                inside =
                    inside.push(
                        container(space().width(8).height(8)).style(move |_| container::Style {
                            background: Some(Background::Color(colour)),
                            border: Border::default().rounded(2),
                            ..container::Style::default()
                        }),
                    );
            }
            inside = inside
                .push(label(place.name.clone(), typography::BODY.size(15.0, 20.0)).wrapping(Wrapping::None));
            pressable(inside)
                .width(Length::Fill)
                .height(34)
                .padding(Padding::from([0.0, 9.0]))
                .align_y(iced::alignment::Vertical::Center)
                .on_press(Message::Go(place.path.clone()))
                .style(move |status| {
                    if chosen {
                        Appearance::filled(CHOSEN, 8.0).text(theme::text())
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 8.0).text(theme::text())
                    } else {
                        Appearance::clear(8.0).text(theme::body())
                    }
                })
        };
        let mut list: Column<'_, Message> = column![heading("Places"), space().height(9)];
        for place in &self.places {
            list = list.push(entry(place, None)).push(space().height(2));
        }
        if !self.workspaces.is_empty() {
            list = list
                .push(space().height(13))
                .push(heading("Workspaces"))
                .push(space().height(9));
            for (index, place) in self.workspaces.iter().enumerate() {
                list = list
                    .push(entry(
                        place,
                        Some(WORKSPACE_COLOURS[index % WORKSPACE_COLOURS.len()]),
                    ))
                    .push(space().height(2));
            }
        }
        if let Some((free, total)) = self.disk {
            let used = if total > 0 {
                1.0 - free as f32 / total as f32
            } else {
                0.0
            };
            list = list
                .push(space().height(13))
                .push(heading("Devices"))
                .push(space().height(13))
                .push(
                    container(
                        column![
                            label("System disk", typography::BODY.size(15.0, 20.0)).color(theme::body()),
                            space().height(8),
                            container(row![
                                container(
                                    space()
                                        .height(4)
                                        .width(Length::FillPortion((used * 1000.0) as u16 + 1))
                                )
                                .style(|_| container::Style {
                                    background: Some(Background::Color(theme::accent_color())),
                                    border: Border::default().rounded(2),
                                    ..container::Style::default()
                                }),
                                space().width(Length::FillPortion(((1.0 - used) * 1000.0) as u16 + 1)),
                            ])
                            .width(Length::Fill)
                            .style(|_| container::Style {
                                background: Some(Background::Color(Color::from_rgb8(0x2A, 0x27, 0x4A))),
                                border: Border::default().rounded(2),
                                ..container::Style::default()
                            }),
                            space().height(8),
                            label(
                                format!("{} free of {}", disk_words(free), disk_words(total)),
                                typography::BODY.size(13.5, 18.0)
                            )
                            .color(theme::muted()),
                        ]
                        .width(Length::Fill),
                    )
                    .padding(Padding {
                        left: 10.5,
                        right: 10.0,
                        ..Padding::ZERO
                    }),
                );
        }
        scrollable(container(list).padding(Padding {
            top: 13.5,
            right: 10.0,
            bottom: 12.0,
            left: 10.0,
        }))
        .style(amity_ui::scroll::style)
        .height(Length::Fill)
        .into()
    }

    fn items_view(&self) -> Element<'_, Message> {
        if let Some(problem) = &self.problem {
            return container(
                label(problem.clone(), typography::BODY.size(15.0, 22.0)).color(theme::muted()),
            )
            .padding(28)
            .into();
        }
        let shown = self.shown();
        if shown.is_empty() {
            let words = if self.found.is_some() || !self.search.is_empty() {
                "Nothing here has that name."
            } else if self.in_trash() {
                "The trash is empty."
            } else {
                "This folder is empty."
            };
            return container(label(words, typography::BODY.size(15.0, 22.0)).color(theme::muted()))
                .padding(28)
                .into();
        }
        let marks = self.git.as_ref().map(|git| &git.marks);
        let mark_of = |item: &Item| {
            if self.found.is_some() {
                None
            } else {
                marks.and_then(|marks| marks.get(&item.name)).copied()
            }
        };
        if self.grid {
            let mut rows: Column<'_, Message> = column![].spacing(CELL - TILE);
            for (start, chunk) in shown.chunks(COLUMNS).enumerate() {
                let mut line: Row<'_, Message> = row![].spacing(CELL - TILE);
                for (offset, item) in chunk.iter().enumerate() {
                    let index = start * COLUMNS + offset;
                    line = line.push(self.tile(item, index, mark_of(item)));
                }
                rows = rows.push(line);
            }
            scrollable(container(rows).padding(Padding {
                top: 21.5,
                right: 20.0,
                bottom: 20.0,
                left: 24.5,
            }))
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into()
        } else {
            let heading = |words: &'static str, width: Length| {
                container(
                    label(
                        words.to_uppercase(),
                        typography::CAPTION.weight(600).size(12.0, 16.0),
                    )
                    .color(theme::muted()),
                )
                .width(width)
            };
            let mut list: Column<'_, Message> = column![row![
                heading("Name", Length::Fill),
                heading("Kind", Length::Fixed(150.0)),
                heading("Size", Length::Fixed(90.0)),
                heading("Modified", Length::Fixed(110.0))
            ]
            .height(36)
            .padding(Padding::from([0.0, 12.0]))
            .align_y(Alignment::Center)];
            let now = SystemTime::now();
            for (index, item) in shown.iter().enumerate() {
                let chosen = self.selected == Some(index);
                let mut name = row![
                    container(self.picture(item, 22.0)).width(26).center_x(26),
                    label(item.name.clone(), typography::BODY.size(15.0, 20.0))
                        .color(theme::text())
                        .wrapping(Wrapping::None)
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                if let Some(mark) = mark_of(item) {
                    name = name.push(
                        label(mark.to_string(), typography::CODE.weight(700).size(13.0, 18.0))
                            .color(mark_colour(mark)),
                    );
                }
                list = list.push(
                    pressable(
                        row![
                            container(name).width(Length::Fill).clip(true),
                            container(
                                label(fs::kind(item), typography::BODY.size(14.0, 20.0))
                                    .color(theme::muted())
                            )
                            .width(150),
                            container(
                                label(
                                    if item.folder {
                                        String::new()
                                    } else {
                                        fs::size_words(item.size)
                                    },
                                    typography::BODY.size(14.0, 20.0)
                                )
                                .color(theme::muted())
                            )
                            .width(90),
                            container(
                                label(fs::ago(item.modified, now), typography::BODY.size(14.0, 20.0))
                                    .color(theme::muted())
                            )
                            .width(110),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(38)
                    .padding(Padding::from([0.0, 12.0]))
                    .align_y(iced::alignment::Vertical::Center)
                    .on_press(Message::Press(index))
                    .style(move |status| {
                        if chosen {
                            Appearance::filled(CHOSEN, 8.0)
                        } else if status.hovered {
                            Appearance::filled(theme::hover_fill(), 8.0)
                        } else {
                            Appearance::clear(8.0)
                        }
                    }),
                );
            }
            scrollable(container(list).padding(Padding {
                top: 10.0,
                right: 16.0,
                bottom: 16.0,
                left: 16.0,
            }))
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into()
        }
    }

    /// An item's picture: a folder, a picture's thumbnail, a document, or a page with its
    /// ending.
    fn picture<'a>(&'a self, item: &'a Item, size: f32) -> Element<'a, Message> {
        if item.folder {
            return art(Art::Folder, size * 66.0 / 56.0).into();
        }
        if let Some(handle) = self.thumbnails.get(&item.path) {
            return container(
                image(handle.clone())
                    .width(size * 1.95)
                    .height(size * 1.7)
                    .content_fit(iced::ContentFit::Cover),
            )
            .style(|_| container::Style {
                border: Border::default().rounded(6),
                ..container::Style::default()
            })
            .clip(true)
            .into();
        }
        let ending = item.ending();
        if matches!(ending.as_str(), "md" | "markdown" | "txt" | "pdf") {
            return art(Art::Document, size * 1.2).into();
        }
        let settings = matches!(
            ending.as_str(),
            "godot" | "cfg" | "ini" | "conf" | "toml" | "json" | "yaml" | "yml"
        );
        let page = svg(svg::Handle::from_memory(if settings {
            SETTINGS_PAGE.as_bytes()
        } else {
            PAGE.as_bytes()
        }))
        .width(size * 0.71)
        .height(size * 0.86);
        let words = if settings && ending != "json" {
            "cfg".to_owned()
        } else if ending.is_empty() {
            String::new()
        } else {
            format!(".{}", ending.chars().take(4).collect::<String>())
        };
        let ink = if settings {
            Color::from_rgb8(0xCB, 0xD5, 0xE1)
        } else {
            Color::from_rgb8(0xA7, 0x8B, 0xFA)
        };
        if size < 30.0 {
            return page.into();
        }
        stack![
            page,
            container(label(words, typography::CODE.size(13.0, 16.0)).color(ink))
                .width(size * 0.71)
                .height(size * 0.86)
                .center_x(size * 0.71)
                .padding(Padding {
                    top: size * 0.42,
                    ..Padding::ZERO
                })
        ]
        .into()
    }

    fn tile<'a>(&'a self, item: &'a Item, index: usize, mark: Option<char>) -> Element<'a, Message> {
        let chosen = self.selected == Some(index);
        let picture = container(self.picture(item, 56.0))
            .width(Length::Fill)
            .height(66)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom);
        let name = label(
            item.name.clone(),
            typography::BODY
                .weight(if chosen { 500 } else { 400 })
                .size(15.0, 20.0),
        )
        .color(theme::text())
        .wrapping(Wrapping::None);
        let body = column![
            space().height(15),
            picture,
            space().height(4),
            container(name)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .clip(true)
        ]
        .width(Length::Fill);
        let mut layers = stack![body].width(TILE).height(TILE);
        if let Some(mark) = mark {
            layers = layers.push(
                container(
                    label(mark.to_string(), typography::CODE.weight(700).size(14.0, 18.0))
                        .color(mark_colour(mark)),
                )
                .width(Length::Fill)
                .padding(Padding {
                    top: 10.0,
                    right: 15.0,
                    ..Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Right),
            );
        }
        pressable(layers)
            .width(TILE)
            .height(TILE)
            .on_press(Message::Press(index))
            .style(move |status| {
                if chosen {
                    Appearance {
                        background: Some(Background::Color(CHOSEN)),
                        border: Border {
                            color: TILE_EDGE,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Appearance::clear(12.0)
                    }
                } else if status.hovered {
                    Appearance::filled(theme::hover_fill(), 12.0)
                } else {
                    Appearance::clear(12.0)
                }
            })
            .into()
    }

    fn details(&self) -> Element<'_, Message> {
        let mut parts: Column<'_, Message> = column![].spacing(0).width(Length::Fill);
        let Some(item) = self.selected_item() else {
            // Nothing selected: the folder, and Amity's answer to a question.
            let count = self.shown().len();
            parts = parts
                .push(
                    label(
                        self.folder
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "/".to_owned()),
                        typography::LABEL_STRONG.size(18.0, 24.0),
                    )
                    .color(theme::text()),
                )
                .push(
                    label(
                        format!("{count} {}", if count == 1 { "item" } else { "items" }),
                        typography::BODY.size(13.5, 20.0),
                    )
                    .color(theme::muted()),
                );
            if self.amity != Amity::Idle {
                parts = parts.push(space().height(18)).push(self.summary_card(None));
            }
            if self.in_trash() && !self.items.is_empty() {
                parts = parts.push(space().height(18)).push(wide_button(
                    "Empty the trash",
                    false,
                    Some(Message::EmptyTrash),
                ));
            }
            return container(parts)
                .padding(Padding {
                    top: 20.0,
                    right: 20.5,
                    bottom: 20.0,
                    left: 22.0,
                })
                .into();
        };
        let now = SystemTime::now();
        let mut meta = fs::kind(item);
        if !item.folder {
            meta.push_str(&format!(" · {}", fs::size_words(item.size)));
        } else if let Ok(inside) = fs::list(&item.path, self.hidden) {
            meta.push_str(&format!(" · {} items", inside.len()));
        }
        let edited = fs::ago(item.modified, now);
        if !edited.is_empty() {
            meta.push_str(&format!(" · edited {edited}"));
        }
        let name: Element<'_, Message> = match &self.renaming {
            Some(name) => text_input("Name", name)
                .id(RENAME_ID)
                .on_input(Message::Rename)
                .on_submit(Message::RenameDone)
                .font(font(typography::LABEL_STRONG))
                .size(17.0)
                .padding(Padding::from([4.0, 8.0]))
                .style(|_, _| text_input::Style {
                    background: Background::Color(FIELD),
                    border: Border {
                        color: FIELD_EDGE,
                        width: 1.0,
                        radius: 7.0.into(),
                    },
                    icon: theme::muted(),
                    placeholder: theme::muted(),
                    value: theme::text(),
                    selection: Color {
                        a: 0.35,
                        ..theme::accent_color()
                    },
                })
                .into(),
            None => label(item.name.clone(), typography::LABEL_STRONG.size(18.0, 24.0))
                .color(theme::text())
                .into(),
        };
        parts = parts
            .push(name)
            .push(label(meta, typography::BODY.size(13.5, 20.0)).color(theme::muted()))
            .push(space().height(16));
        // The start of the file, its picture, or its changes.
        let preview: Option<Element<'_, Message>> = match &self.changes {
            Some(Ok(diff)) => Some(diff_view(diff)),
            Some(Err(problem)) => Some(
                label(problem.clone(), typography::BODY.size(14.0, 20.0))
                    .color(theme::muted())
                    .into(),
            ),
            None if fs::is_text(item) => fs::head(&item.path, 9).map(|text| {
                label(text, typography::CODE.size(13.0, 20.0))
                    .color(Color::from_rgb8(0xE4, 0xE1, 0xF7))
                    .wrapping(Wrapping::None)
                    .into()
            }),
            None => self
                .thumbnails
                .get(&item.path)
                .map(|handle| image(handle.clone()).width(Length::Fill).into()),
        };
        if let Some(preview) = preview {
            parts = parts
                .push(
                    container(scrollable(preview).direction(scrollable::Direction::Both {
                        vertical: scrollable::Scrollbar::new().width(0).scroller_width(0),
                        horizontal: scrollable::Scrollbar::new().width(0).scroller_width(0),
                    }))
                    .width(Length::Fill)
                    .max_height(165)
                    .padding(Padding {
                        top: 12.0,
                        right: 16.0,
                        bottom: 18.0,
                        left: 14.0,
                    })
                    .style(|_| container::Style {
                        background: Some(Background::Color(theme::surface())),
                        border: Border {
                            color: CARD_EDGE,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..container::Style::default()
                    }),
                )
                .push(space().height(17));
        }
        parts = parts.push(self.summary_card(Some(item))).push(space().height(16));
        if self.in_trash() {
            let from = fs::trashed_from(&item.path)
                .map(|path| {
                    format!(
                        "From {}",
                        self.shown_path(path.parent().unwrap_or(Path::new("/")))
                    )
                })
                .unwrap_or_default();
            parts = parts
                .push(label(from, typography::BODY.size(13.5, 20.0)).color(theme::muted()))
                .push(space().height(8))
                .push(wide_button("Put back", true, Some(Message::Restore)));
        } else {
            let opener = if item.folder {
                "Open".to_owned()
            } else {
                open::opener(open::mime_type(&item.path, false), &self.catalogue)
                    .map_or_else(|| "Open".to_owned(), |entry| format!("Open in {}", entry.name))
            };
            parts = parts.push(wide_button(&opener, true, Some(Message::Open)));
            let changed = self
                .git
                .as_ref()
                .is_some_and(|git| git.marks.contains_key(&item.name))
                && !item.folder;
            if changed {
                parts = parts.push(space().height(7)).push(wide_button(
                    if self.changes.is_some() {
                        "Show the file"
                    } else {
                        "Show changes"
                    },
                    false,
                    Some(Message::ShowChanges),
                ));
            }
        }
        scrollable(container(parts).padding(Padding {
            top: 15.0,
            right: 20.5,
            bottom: 20.0,
            left: 22.0,
        }))
        .style(amity_ui::scroll::style)
        .height(Length::Fill)
        .into()
    }

    /// Amity's card: a summary of the selection when asked, or the answer to a question.
    fn summary_card<'a>(&'a self, item: Option<&'a Item>) -> Element<'a, Message> {
        let heading = row![
            emblem(18.0),
            label(
                if item.is_some() { "Amity summary" } else { "Amity" },
                typography::LABEL_STRONG.size(15.0, 20.0)
            )
            .color(theme::text())
        ]
        .spacing(9)
        .align_y(Alignment::Center);
        let words = typography::BODY.size(15.0, 22.5);
        let body: Element<'a, Message> = match &self.amity {
            Amity::Idle => pressable(
                label(
                    "Summarize with Amity",
                    typography::BODY.weight(500).size(14.5, 20.0),
                )
                .color(Color::from_rgb8(0xC4, 0xB5, 0xFD)),
            )
            .height(30)
            .padding(Padding::from([0.0, 12.0]))
            .center()
            .on_press(Message::Summarize)
            .style(|status| Appearance {
                background: Some(Background::Color(if status.hovered {
                    Color::from_rgb8(0x2A, 0x20, 0x55)
                } else {
                    Color::from_rgb8(0x22, 0x1A, 0x48)
                })),
                border: Border::default().rounded(8),
                ..Appearance::clear(8.0)
            })
            .into(),
            Amity::Waiting => label("Amity is reading…", words).color(theme::muted()).into(),
            Amity::Answer(text) => label(text.clone(), words).color(theme::body()).into(),
            Amity::Failed(problem) => label(problem.clone(), words).color(theme::warning()).into(),
        };
        container(column![heading, body].spacing(12))
            .width(Length::Fill)
            .padding(Padding {
                top: 16.0,
                right: 18.0,
                bottom: 18.0,
                left: 18.0,
            })
            .style(|_| container::Style {
                background: Some(Background::Color(SUMMARY)),
                border: Border {
                    color: SUMMARY_EDGE,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn status(&self) -> Element<'_, Message> {
        let count = self.shown().len();
        let mut words = format!("{count} {}", if count == 1 { "item" } else { "items" });
        if self.found.is_some() {
            words = format!("{count} found under {}", self.shown_path(&self.folder));
        }
        if self.selected.is_some() {
            words.push_str(" · 1 selected");
        }
        let mut bar = row![label(words, typography::BODY.size(13.5, 18.0)).color(theme::muted())]
            .spacing(16)
            .align_y(Alignment::Center);
        if let Some(notice) = &self.notice {
            bar = bar
                .push(space().width(Length::Fill))
                .push(label(notice.clone(), typography::BODY.size(13.5, 18.0)).color(theme::body()));
        }
        container(bar)
            .width(Length::Fill)
            .height(STATUS)
            .center_y(STATUS)
            .padding(Padding {
                left: 16.5,
                right: 16.0,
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

    /// For the tests: what the window shows, written to the file `AMITY_FILES_STATE_FILE`
    /// names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_FILES_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "folder": self.folder,
            "items": self.shown().iter().map(|item| item.name.clone()).collect::<Vec<_>>(),
            "selected": self.selected_item().map(|item| item.name.clone()),
            "grid": self.grid,
            "hidden": self.hidden,
            "back": self.back.len(),
            "forward": self.forward.len(),
            "git": self.git.as_ref().map(|git| serde_json::json!({"branch": git.branch, "changed": git.changed, "marks": git.marks})),
            "search": self.search,
            "found": self.found.as_ref().map(|found| found.len()),
            "amity": match &self.amity { Amity::Idle => serde_json::json!("idle"), Amity::Waiting => serde_json::json!("waiting"), Amity::Answer(text) => serde_json::json!({"answer": text}), Amity::Failed(problem) => serde_json::json!({"failed": problem}) },
            "changes": self.changes.as_ref().map(|changes| changes.clone().unwrap_or_else(|problem| problem)),
            "renaming": self.renaming,
            "clipboard": self.clipboard.as_ref().map(|(paths, moving)| (paths.len(), *moving)),
            "places": self.places.iter().map(|place| place.name.clone()).collect::<Vec<_>>(),
            "workspaces": self.workspaces.iter().map(|place| place.name.clone()).collect::<Vec<_>>(),
            "disk": self.disk,
            "notice": self.notice,
            "opener": self.selected_item().filter(|item| !item.folder).and_then(|item| open::opener(open::mime_type(&item.path, false), &self.catalogue)).map(|entry| entry.name.clone()),
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// Whether what was typed in the search is a question for Amity: words that end with "?".
fn looks_like_question(words: &str) -> bool {
    words.trim_end().ends_with('?') && words.contains(' ')
}

fn mark_colour(mark: char) -> Color {
    match mark {
        'A' => Color::from_rgb8(0x4A, 0xDE, 0x80),
        'D' => Color::from_rgb8(0xF8, 0x71, 0x71),
        'R' => Color::from_rgb8(0x93, 0xC5, 0xFD),
        '?' => Color::from_rgb8(0xA9, 0xA6, 0xC8),
        _ => Color::from_rgb8(0xFB, 0xBF, 0x24),
    }
}

/// A diff, with its added lines green and its taken lines red.
fn diff_view<'a>(diff: &str) -> Element<'a, Message> {
    let mut lines: Column<'a, Message> = column![];
    for text in diff.lines().take(300) {
        let ink = if text.starts_with('+') && !text.starts_with("+++") {
            Color::from_rgb8(0x86, 0xEF, 0xAC)
        } else if text.starts_with('-') && !text.starts_with("---") {
            Color::from_rgb8(0xFC, 0xA5, 0xA5)
        } else if text.starts_with("@@") {
            Color::from_rgb8(0x93, 0xC5, 0xFD)
        } else {
            theme::muted()
        };
        lines = lines.push(
            label(text.to_owned(), typography::CODE.size(12.5, 18.0))
                .color(ink)
                .wrapping(Wrapping::None),
        );
    }
    lines.into()
}

fn wide_button<'a>(words: &str, primary: bool, press: Option<Message>) -> Element<'a, Message> {
    pressable(
        label(words.to_owned(), typography::BODY.weight(500).size(15.0, 20.0)).color(if primary {
            theme::on_accent()
        } else {
            theme::text()
        }),
    )
    .width(Length::Fill)
    .height(38)
    .center()
    .on_press_maybe(press)
    .style(move |status| {
        if primary {
            Appearance::filled(
                if status.hovered {
                    theme::accent_mid()
                } else {
                    theme::accent_action()
                },
                10.0,
            )
        } else {
            Appearance {
                background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                border: Border {
                    color: Color::from_rgb8(0x3E, 0x3C, 0x53),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Appearance::clear(10.0)
            }
        }
    })
    .into()
}

fn disk_words(bytes: u64) -> String {
    let value = bytes as f64;
    if value >= 1e12 {
        format!("{:.0} TB", value / 1e12)
    } else {
        format!("{:.0} GB", value / 1e9)
    }
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn line<'a>(color: Color) -> Element<'a, Message> {
    container(space().height(1).width(Length::Fill))
        .style(move |_| filled(color))
        .into()
}
