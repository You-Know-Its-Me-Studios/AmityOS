//! Amity (design screenshot 16): conversations with Amity, kept on the computer, listed by
//! when they were last used and by workspace; Amity's answers in Markdown, with code that
//! can be copied or put into the workspace; and the box to write in, with the workspace a
//! conversation is about, the tools Amity may use, and a file to attach. Requests go
//! through `amityd` to Amity Cloud, whose stand-in answers for now.

mod store;

use std::path::PathBuf;

use amity_markdown::{Block, Marker, Span};
use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, WindowAction},
};
use iced::{
    keyboard::{self, key::Named, Key},
    widget::{
        column, container, rich_text, row, scrollable, space, span,
        text::{LineHeight, Wrapping},
        text_editor::{self, Binding, KeyPress},
        Column,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Subscription, Task,
};

use store::{Conversation, Entry, Speaker};

const APP_ID: &str = "org.amityos.Amity";
const COMPOSER_ID: &str = "chat-composer";
const MESSAGES_ID: &str = "chat-messages";
// Measured on screenshot 16.
const WIDTH: f32 = 1320.0;
const HEIGHT: f32 = 776.0;
const SIDEBAR: f32 = 279.0;
const COLUMN: f32 = 759.0;
const HEADER: f32 = 56.0;
const BUBBLE: Color = Color::from_rgb8(0x4C, 0x1D, 0x95);
const CHOSEN: Color = Color::from_rgb8(0x24, 0x1A, 0x47);
const FIELD: Color = Color::from_rgb8(0x14, 0x13, 0x24);
const FIELD_EDGE: Color = Color::from_rgb8(0x30, 0x2F, 0x3E);
const COMPOSER: Color = Color::from_rgb8(0x1A, 0x19, 0x2D);
const COMPOSER_EDGE: Color = Color::from_rgb8(0x23, 0x22, 0x36);
const CHIP: Color = Color::from_rgb8(0x27, 0x26, 0x39);
const WORDS: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
const CODE_INK: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const CODE_GROUND: Color = Color::from_rgb8(0x09, 0x08, 0x1A);
const CODE_HEAD: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const CODE_EDGE: Color = Color::from_rgb8(0x20, 0x1F, 0x33);
const INSERT: Color = Color::from_rgb8(0x31, 0x24, 0x62);
const TOOLS: [&str; 3] = ["Files", "Terminal", "Browser"];

fn main() -> iced::Result {
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(Chat::new, Chat::update, Chat::view)
        .title(Chat::title)
        .subscription(Chat::subscription)
        .theme(|_: &Chat| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// A workspace a conversation can be about: a project of the user's, or none (Personal).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Workspace {
    name: String,
    folder: Option<PathBuf>,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Open(String),
    New,
    Filter(Option<String>),
    FilterOpen,
    Edit(text_editor::Action),
    Send,
    Retry,
    Answered(String, Result<amityd::Reply, amityd::Error>),
    WorkspaceOpen,
    ChooseWorkspace(usize),
    Tool(&'static str),
    Attach,
    Attached(Result<Option<Vec<PathBuf>>, String>),
    Unattach,
    Connected(Option<zbus::Connection>),
    Copy(String),
    Insert(String, String),
    Key(Key, keyboard::Modifiers),
}

struct Chat {
    conversations: Vec<Conversation>,
    /// The conversation shown, by id; none for a new one.
    current: Option<String>,
    /// The workspace the list is narrowed to: none for all, "" for Personal.
    filter: Option<String>,
    filter_open: bool,
    draft: text_editor::Content,
    workspaces: Vec<Workspace>,
    /// The workspace and tools of a new conversation.
    workspace: usize,
    workspace_open: bool,
    tools: Vec<String>,
    attachment: Option<PathBuf>,
    /// The conversation waiting for Amity's answer.
    waiting: Option<String>,
    connection: Option<zbus::Connection>,
    notice: Option<String>,
}

impl Chat {
    fn new() -> (Chat, Task<Message>) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut workspaces = vec![Workspace {
            name: "Personal".to_owned(),
            folder: None,
        }];
        workspaces.extend(
            amity_fs::projects::find(&home, 8)
                .into_iter()
                .map(|project| Workspace {
                    name: project.name,
                    folder: Some(project.path),
                }),
        );
        let conversations = store::load_all();
        let current = conversations.first().map(|conversation| conversation.id.clone());
        let chat = Chat {
            conversations,
            current,
            filter: None,
            filter_open: false,
            draft: text_editor::Content::new(),
            workspaces,
            workspace: 0,
            workspace_open: false,
            tools: Vec::new(),
            attachment: None,
            waiting: None,
            connection: None,
            notice: None,
        };
        chat.write_state();
        let connect = Task::perform(
            async { zbus::Connection::session().await.ok() },
            Message::Connected,
        );
        (
            chat,
            Task::batch([
                connect,
                iced::widget::operation::focus(COMPOSER_ID),
                Self::to_end(),
            ]),
        )
    }

    fn title(&self) -> String {
        match self.conversation() {
            Some(conversation) => format!("{} — Amity", conversation.title),
            None => "Amity".to_owned(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::Key(key, modifiers))
            }
            _ => None,
        })
    }

    fn conversation(&self) -> Option<&Conversation> {
        let id = self.current.as_ref()?;
        self.conversations
            .iter()
            .find(|conversation| &conversation.id == id)
    }

    fn conversation_mut(&mut self, id: &str) -> Option<&mut Conversation> {
        self.conversations
            .iter_mut()
            .find(|conversation| conversation.id == id)
    }

    fn to_end() -> Task<Message> {
        iced::widget::operation::snap_to(MESSAGES_ID, scrollable::RelativeOffset::END)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Open(id) => {
                self.current = Some(id);
                self.workspace_open = false;
                Task::batch([iced::widget::operation::focus(COMPOSER_ID), Self::to_end()])
            }
            Message::New => {
                self.current = None;
                self.tools.clear();
                self.attachment = None;
                self.workspace = self
                    .filter
                    .as_ref()
                    .and_then(|filter| {
                        self.workspaces
                            .iter()
                            .position(|workspace| &workspace.name == filter)
                    })
                    .unwrap_or(0);
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::Filter(filter) => {
                self.filter = filter;
                self.filter_open = false;
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::FilterOpen => {
                self.filter_open = !self.filter_open;
                Task::none()
            }
            Message::Edit(action) => {
                self.draft.perform(action);
                Task::none()
            }
            Message::Send => self.send(),
            Message::Retry => {
                // The last request is asked again.
                let Some(conversation) = self.conversation() else {
                    return Task::none();
                };
                let id = conversation.id.clone();
                let last = conversation
                    .messages
                    .iter()
                    .rev()
                    .find(|entry| entry.from == Speaker::You)
                    .map(|entry| entry.text.clone());
                if let Some(conversation) = self.conversation_mut(&id) {
                    if conversation.messages.last().is_some_and(|entry| entry.failed) {
                        conversation.messages.pop();
                    }
                }
                match last {
                    Some(text) => self.ask(id, text),
                    None => Task::none(),
                }
            }
            Message::Answered(id, result) => {
                if self.waiting.as_deref() == Some(id.as_str()) {
                    self.waiting = None;
                }
                let now = chrono::Local::now().timestamp();
                let entry = match result {
                    Ok(reply) => Entry {
                        from: Speaker::Amity,
                        text: reply.text,
                        time: now,
                        source: Some(match reply.source {
                            amityd::Source::Cloud => "cloud".to_owned(),
                            amityd::Source::StandIn => "stand-in".to_owned(),
                        }),
                        failed: false,
                    },
                    Err(error) => Entry {
                        from: Speaker::Amity,
                        text: error.to_string(),
                        time: now,
                        source: None,
                        failed: true,
                    },
                };
                if let Some(conversation) = self.conversation_mut(&id) {
                    conversation.messages.push(entry);
                    conversation.updated = now;
                    let kept = conversation.clone();
                    if let Err(error) = store::save(&kept) {
                        self.notice = Some(format!("The conversation could not be kept: {error}"));
                    }
                }
                self.sort();
                Self::to_end()
            }
            Message::WorkspaceOpen => {
                self.workspace_open = !self.workspace_open;
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::ChooseWorkspace(index) => {
                self.workspace_open = false;
                if index >= self.workspaces.len() {
                    return Task::none();
                }
                let workspace = self.workspaces[index].clone();
                self.workspace = index;
                // A conversation that has begun moves to the workspace chosen.
                if let Some(id) = self.current.clone() {
                    if let Some(conversation) = self.conversation_mut(&id) {
                        conversation.workspace = workspace.folder.is_some().then(|| workspace.name.clone());
                        conversation.folder = workspace.folder.clone();
                        let kept = conversation.clone();
                        let _ = store::save(&kept);
                    }
                }
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::Tool(tool) => {
                let tools = match self.current.clone() {
                    Some(id) => self
                        .conversation_mut(&id)
                        .map(|conversation| &mut conversation.tools),
                    None => Some(&mut self.tools),
                };
                if let Some(tools) = tools {
                    if let Some(at) = tools.iter().position(|known| known == tool) {
                        tools.remove(at);
                    } else {
                        tools.push(tool.to_owned());
                    }
                }
                if let Some(id) = self.current.clone() {
                    if let Some(conversation) = self.conversation_mut(&id).cloned() {
                        let _ = store::save(&conversation);
                    }
                }
                // The keyboard stays with what is being written.
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::Attach => {
                let Some(connection) = self.connection.clone() else {
                    self.notice =
                        Some("Files are chosen through the session bus, which is not there.".to_owned());
                    return Task::none();
                };
                let folder = self.current_workspace().folder;
                Task::perform(
                    amity_portal::choose(
                        connection,
                        APP_ID,
                        amity_portal::Choose::Open { folder },
                        Vec::new(),
                        None,
                    ),
                    Message::Attached,
                )
            }
            Message::Attached(Ok(Some(paths))) => {
                self.attachment = paths.into_iter().next();
                iced::widget::operation::focus(COMPOSER_ID)
            }
            Message::Attached(Ok(None)) => iced::widget::operation::focus(COMPOSER_ID),
            Message::Attached(Err(problem)) => {
                self.notice = Some(problem);
                Task::none()
            }
            Message::Unattach => {
                self.attachment = None;
                Task::none()
            }
            Message::Connected(connection) => {
                self.connection = connection;
                Task::none()
            }
            Message::Copy(text) => iced::clipboard::write(text),
            Message::Insert(name, text) => {
                self.notice = Some(self.insert(&name, &text));
                Task::none()
            }
            Message::Key(key, modifiers) => match key.as_ref() {
                Key::Character("n") if modifiers.command() => self.perform(Message::New),
                Key::Named(Named::Escape) => {
                    self.filter_open = false;
                    self.workspace_open = false;
                    Task::none()
                }
                _ => Task::none(),
            },
        }
    }

    fn sort(&mut self) {
        self.conversations
            .sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| b.id.cmp(&a.id)));
    }

    /// The workspace of the conversation shown, or chosen for a new one.
    fn current_workspace(&self) -> Workspace {
        match self.conversation() {
            Some(conversation) => match &conversation.workspace {
                Some(name) => Workspace {
                    name: name.clone(),
                    folder: conversation.folder.clone(),
                },
                None => self.workspaces[0].clone(),
            },
            None => self
                .workspaces
                .get(self.workspace)
                .cloned()
                .unwrap_or_else(|| self.workspaces[0].clone()),
        }
    }

    fn current_tools(&self) -> Vec<String> {
        match self.conversation() {
            Some(conversation) => conversation.tools.clone(),
            None => self.tools.clone(),
        }
    }

    /// Sends what was written: a new conversation begins with it.
    fn send(&mut self) -> Task<Message> {
        let text = self.draft.text().trim().to_owned();
        if text.is_empty() || self.waiting.is_some() {
            return Task::none();
        }
        let now = chrono::Local::now();
        let id = match self.current.clone() {
            Some(id) => id,
            None => {
                let workspace = self.current_workspace();
                let conversation = Conversation {
                    id: store::new_id(now),
                    title: store::title_of(&text),
                    workspace: workspace.folder.is_some().then(|| workspace.name.clone()),
                    folder: workspace.folder.clone(),
                    created: now.timestamp(),
                    updated: now.timestamp(),
                    tools: self.tools.clone(),
                    messages: Vec::new(),
                };
                let id = conversation.id.clone();
                self.conversations.insert(0, conversation);
                self.current = Some(id.clone());
                id
            }
        };
        if let Some(conversation) = self.conversation_mut(&id) {
            conversation.messages.push(Entry {
                from: Speaker::You,
                text: text.clone(),
                time: now.timestamp(),
                source: None,
                failed: false,
            });
            conversation.updated = now.timestamp();
            let kept = conversation.clone();
            if let Err(error) = store::save(&kept) {
                self.notice = Some(format!("The conversation could not be kept: {error}"));
            }
        }
        self.sort();
        self.draft = text_editor::Content::new();
        Task::batch([self.ask(id, text), Self::to_end()])
    }

    fn ask(&mut self, id: String, text: String) -> Task<Message> {
        let Some(conversation) = self
            .conversations
            .iter()
            .find(|conversation| conversation.id == id)
        else {
            return Task::none();
        };
        let mut request = amityd::Request::new(text);
        request.folder = conversation.folder.clone();
        request.tools = conversation.tools.clone();
        request.attachment = self.attachment.take();
        self.waiting = Some(id.clone());
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(amityd::provider().ask(&request));
                });
                receiver.await.unwrap_or(Err(amityd::Error::Offline))
            },
            move |result| Message::Answered(id.clone(), result),
        )
    }

    /// Puts an answer's code into the conversation's workspace as the file it names.
    fn insert(&self, name: &str, text: &str) -> String {
        let Some(folder) = self
            .conversation()
            .and_then(|conversation| conversation.folder.clone())
        else {
            return "This conversation is not about a workspace.".to_owned();
        };
        let relative = std::path::Path::new(name);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return format!("{name} is not a file of the workspace.");
        }
        let path = folder.join(relative);
        if path.exists() {
            return format!("{name} is already in the workspace: nothing was changed.");
        }
        if let Some(parent) = path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                return format!("{name} could not be made: {error}");
            }
        }
        match std::fs::write(&path, format!("{text}\n")) {
            Ok(()) => format!("{name} was put into the workspace."),
            Err(error) => format!("{name} could not be made: {error}"),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let body = row![
            container(self.sidebar())
                .width(SIDEBAR)
                .height(Length::Fill)
                .style(|_| filled(theme::sunken())),
            container(space().width(1).height(Length::Fill))
                .style(|_| filled(Color::from_rgb8(0x19, 0x18, 0x29))),
            container(self.main())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| filled(theme::surface())),
        ];
        window::frame(body, Message::Window)
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let new = pressable(icon(Icon::Plus, 17.0, Color::from_rgb8(0xED, 0xE9, 0xFE)))
            .width(35)
            .height(35)
            .center()
            .on_press(Message::New)
            .style(|status| {
                Appearance::filled(
                    if status.hovered {
                        Color::from_rgb8(0x30, 0x24, 0x5E)
                    } else {
                        CHOSEN
                    },
                    9.0,
                )
            });
        let heading = iced::widget::mouse_area(
            container(
                row![
                    emblem(25.0),
                    label("Amity", typography::DISPLAY.size(20.0, 26.0)).color(theme::text()),
                    space().width(Length::Fill),
                    new,
                ]
                .spacing(8.5)
                .align_y(Alignment::Center),
            )
            .padding(Padding {
                left: 6.0,
                right: 5.5,
                ..Padding::ZERO
            }),
        )
        .on_press(Message::Window(WindowAction::Move));
        let filter_name = match &self.filter {
            None => "All workspaces".to_owned(),
            Some(name) if name.is_empty() => "Personal".to_owned(),
            Some(name) => name.clone(),
        };
        let filter = pressable(
            row![
                icon(Icon::Grid, 14.0, Color::from_rgb8(0xC4, 0xB5, 0xFD)),
                label(filter_name, typography::BODY.size(15.0, 20.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None),
                space().width(Length::Fill),
                icon(Icon::ChevronDown, 13.0, theme::body()),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(34)
        .padding(Padding::from([0.0, 10.5]))
        .on_press(Message::FilterOpen)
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
        let mut list: Column<'_, Message> = column![heading, space().height(20), filter];
        if self.filter_open {
            let mut choices: Vec<(String, Option<String>)> = vec![("All workspaces".to_owned(), None)];
            for workspace in &self.workspaces {
                let value = if workspace.folder.is_some() {
                    workspace.name.clone()
                } else {
                    String::new()
                };
                choices.push((workspace.name.clone(), Some(value)));
            }
            let options = column(choices.into_iter().map(|(words, value)| {
                let chosen = self.filter == value;
                pressable(label(words, typography::BODY.size(14.5, 20.0)).color(if chosen {
                    theme::text()
                } else {
                    theme::body()
                }))
                .width(Length::Fill)
                .height(32)
                .padding(Padding::from([0.0, 10.0]))
                .align_y(iced::alignment::Vertical::Center)
                .on_press(Message::Filter(value))
                .style(move |status| {
                    if chosen {
                        Appearance::filled(CHOSEN, 7.0)
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 7.0)
                    } else {
                        Appearance::clear(7.0)
                    }
                })
                .into()
            }))
            .spacing(2);
            list = list
                .push(space().height(6))
                .push(container(options).padding(4).style(|_| container::Style {
                    background: Some(Background::Color(FIELD)),
                    border: Border {
                        color: FIELD_EDGE,
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..container::Style::default()
                }));
        }
        let now = chrono::Local::now();
        let mut group = "";
        let mut first = true;
        for conversation in self
            .conversations
            .iter()
            .filter(|conversation| match &self.filter {
                None => true,
                Some(name) if name.is_empty() => conversation.workspace.is_none(),
                Some(name) => conversation.workspace.as_deref() == Some(name.as_str()),
            })
        {
            let this = store::group(conversation.updated, now);
            if this != group {
                group = this;
                list = list.push(space().height(if first { 19.0 } else { 22.0 })).push(
                    container(
                        label(
                            this.to_uppercase(),
                            typography::CAPTION.weight(600).size(12.0, 16.0),
                        )
                        .color(theme::muted()),
                    )
                    .padding(Padding {
                        left: 9.0,
                        ..Padding::ZERO
                    }),
                );
                list = list.push(space().height(11.5));
                first = false;
            } else {
                list = list.push(space().height(7));
            }
            let chosen = self.current.as_deref() == Some(conversation.id.as_str());
            let place = conversation
                .workspace
                .clone()
                .unwrap_or_else(|| "Personal".to_owned());
            list = list.push(
                pressable(
                    column![
                        label(conversation.title.clone(), typography::BODY.size(15.0, 20.0))
                            .color(if chosen { theme::text() } else { theme::body() })
                            .wrapping(Wrapping::None),
                        label(
                            format!("{place} · {}", store::when(conversation.updated, now)),
                            typography::BODY.size(13.0, 18.0)
                        )
                        .color(if chosen { theme::body() } else { theme::muted() })
                        .wrapping(Wrapping::None),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .height(49)
                .padding(Padding {
                    top: 0.0,
                    right: 9.0,
                    bottom: 0.0,
                    left: 9.0,
                })
                .align_y(iced::alignment::Vertical::Center)
                .on_press(Message::Open(conversation.id.clone()))
                .style(move |status| {
                    if chosen {
                        Appearance::filled(CHOSEN, 9.0)
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 9.0)
                    } else {
                        Appearance::clear(9.0)
                    }
                }),
            );
        }
        scrollable(container(list).padding(Padding {
            top: 16.0,
            right: 13.5,
            bottom: 16.0,
            left: 13.5,
        }))
        .style(amity_ui::scroll::style)
        .height(Length::Fill)
        .into()
    }

    fn main(&self) -> Element<'_, Message> {
        let conversation = self.conversation();
        let title = conversation.map_or_else(
            || "New conversation".to_owned(),
            |conversation| conversation.title.clone(),
        );
        let workspace = self.current_workspace();
        let mut header = row![iced::widget::mouse_area(
            container(
                label(title, typography::LABEL_STRONG.size(17.0, 22.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None)
            )
            .width(Length::Fill)
            .height(HEADER)
            .padding(Padding {
                top: 4.0,
                ..Padding::ZERO
            })
            .align_y(iced::alignment::Vertical::Center)
        )
        .on_press(Message::Window(WindowAction::Move))
        .on_double_click(Message::Window(WindowAction::ToggleMaximize)),]
        .align_y(Alignment::Center);
        if let Some(folder) = &workspace.folder {
            header =
                header.push(label(tilde(folder), typography::CODE.size(14.0, 20.0)).color(theme::muted()));
        }
        header = header
            .push(space().width(8.5))
            .push(window::controls(window::Controls::CLOSE, Message::Window));
        let header = container(header).height(HEADER).padding(Padding {
            left: 28.5,
            right: 6.0,
            ..Padding::ZERO
        });

        let mut messages: Column<'_, Message> = column![].spacing(20).width(COLUMN);
        match conversation {
            Some(conversation) => {
                for entry in &conversation.messages {
                    messages = messages.push(self.entry(entry, conversation.folder.is_some()));
                }
            }
            None => {
                messages = messages.push(
                    column![
                        space().height(120),
                        row![emblem(34.0)].width(Length::Fill),
                        label("Ask Amity about your work", typography::DISPLAY.size(24.0, 30.0))
                            .color(theme::text()),
                        label(
                            "Choose the workspace it is about and the tools it may use, below.",
                            typography::BODY.size(15.0, 22.0)
                        )
                        .color(theme::muted()),
                    ]
                    .spacing(12),
                );
            }
        }
        if self.waiting.is_some() && self.waiting == self.current {
            messages = messages.push(
                row![
                    emblem(25.0),
                    label("Amity is answering…", typography::BODY.size(16.0, 23.0)).color(theme::muted())
                ]
                .spacing(15)
                .align_y(Alignment::Center),
            );
        }
        let messages = scrollable(
            container(container(messages).padding(Padding {
                top: 24.0,
                bottom: 20.0,
                ..Padding::ZERO
            }))
            .center_x(Length::Fill),
        )
        .id(MESSAGES_ID)
        .style(amity_ui::scroll::style)
        .height(Length::Fill);
        column![
            header,
            line(Color::from_rgb8(0x1F, 0x1E, 0x31)),
            messages,
            line(Color::from_rgb8(0x1F, 0x1E, 0x31)),
            container(self.composer())
                .center_x(Length::Fill)
                .padding(Padding {
                    top: 16.0,
                    bottom: 21.0,
                    ..Padding::ZERO
                }),
        ]
        .into()
    }

    /// One message: the user's in a bubble at the right, Amity's at the left in Markdown.
    fn entry<'a>(&'a self, entry: &'a Entry, in_workspace: bool) -> Element<'a, Message> {
        match entry.from {
            Speaker::You => row![
                space().width(Length::Fill),
                container(mine(&entry.text))
                    .max_width(552)
                    .padding(Padding {
                        top: 11.5,
                        right: 18.0,
                        bottom: 12.5,
                        left: 18.0
                    })
                    .style(|_| container::Style {
                        background: Some(Background::Color(BUBBLE)),
                        border: Border::default().rounded(16),
                        ..container::Style::default()
                    }),
            ]
            .into(),
            Speaker::Amity => {
                let body: Element<'a, Message> = if entry.failed {
                    column![
                        label(entry.text.clone(), typography::BODY.size(16.0, 23.0)).color(theme::warning()),
                        pressable(
                            label("Try again", typography::BODY.weight(500).size(14.0, 20.0))
                                .color(theme::text())
                        )
                        .height(30)
                        .padding(Padding::from([0.0, 14.0]))
                        .center()
                        .on_press(Message::Retry)
                        .style(|status| Appearance {
                            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                            border: Border {
                                color: FIELD_EDGE,
                                width: 1.0,
                                radius: 8.0.into()
                            },
                            ..Appearance::clear(8.0)
                        }),
                    ]
                    .spacing(10)
                    .into()
                } else {
                    answer(&entry.text, in_workspace)
                };
                row![
                    container(emblem(25.0)).padding(Padding {
                        left: 1.5,
                        ..Padding::ZERO
                    }),
                    body
                ]
                .spacing(14.5)
                .into()
            }
        }
    }

    fn composer(&self) -> Element<'_, Message> {
        let placeholder = if self.current.is_some() {
            "Reply to Amity…"
        } else {
            "Ask Amity…"
        };
        let field = iced::widget::text_editor(&self.draft)
            .id(COMPOSER_ID)
            .placeholder(placeholder)
            .on_action(Message::Edit)
            .font(font(typography::BODY))
            .size(16.0)
            .line_height(LineHeight::Absolute(23.0.into()))
            // The box is 70 high with one line (screenshot 16): the minimum is the text's,
            // the padding comes on top of it.
            .padding(Padding {
                top: 14.0,
                right: 20.0,
                bottom: 33.0,
                left: 20.0,
            })
            .height(Length::Shrink)
            .min_height(23.0)
            .max_height(180.0)
            .key_binding(keys)
            .style(|_, _| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                placeholder: Color::from_rgb8(0x75, 0x75, 0x75),
                value: WORDS,
                selection: Color {
                    a: 0.35,
                    ..theme::accent_color()
                },
            });
        let workspace = self.current_workspace();
        let tools = self.current_tools();
        let chip_look = |on: bool| {
            move |status: amity_ui::pressable::Status| {
                if on {
                    Appearance::filled(CHOSEN, 8.0).text(theme::text())
                } else if status.hovered {
                    Appearance::filled(
                        theme::over(
                            Color {
                                a: 0.05,
                                ..Color::WHITE
                            },
                            CHIP,
                        ),
                        8.0,
                    )
                    .text(theme::text())
                } else {
                    Appearance::filled(CHIP, 8.0).text(theme::body())
                }
            }
        };
        let mut bottom = row![
            pressable(icon(Icon::Paperclip, 15.0, WORDS))
                .width(33)
                .height(33)
                .center()
                .on_press(Message::Attach)
                .style(chip_look(self.attachment.is_some())),
            pressable(
                row![
                    emblem(15.0),
                    label(workspace.name.clone(), typography::BODY.size(15.0, 20.0)).color(theme::text()),
                    icon(Icon::ChevronDown, 12.0, theme::body())
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .height(33)
            .padding(Padding::from([0.0, 13.0]))
            .center()
            .on_press(Message::WorkspaceOpen)
            .style(|status| Appearance {
                background: status.hovered.then_some(Background::Color(theme::hover_fill())),
                border: Border {
                    color: CHIP,
                    width: 1.0,
                    radius: 8.0.into()
                },
                ..Appearance::clear(8.0)
            }),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        for tool in TOOLS {
            let on = tools.iter().any(|known| known == tool);
            bottom = bottom.push(
                pressable(label(tool, typography::BODY.size(14.0, 20.0)))
                    .height(33)
                    .padding(Padding::from([0.0, 12.0]))
                    .center()
                    .on_press(Message::Tool(tool))
                    .style(chip_look(on)),
            );
        }
        if let Some(file) = &self.attachment {
            let name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            bottom = bottom.push(
                pressable(
                    row![
                        label(name, typography::BODY.size(13.5, 18.0)).color(theme::body()),
                        icon(Icon::X, 11.0, theme::body())
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .height(33)
                .padding(Padding::from([0.0, 10.0]))
                .center()
                .on_press(Message::Unattach)
                .style(|_| Appearance::clear(8.0)),
            );
        }
        let ready = !self.draft.text().trim().is_empty() && self.waiting.is_none();
        bottom = bottom.push(space().width(Length::Fill)).push(
            pressable(icon(Icon::ArrowUp, 14.5, theme::on_accent()))
                .width(34)
                .height(34)
                .center()
                .on_press_maybe(ready.then_some(Message::Send))
                .style(move |status| {
                    let mut look = Appearance::filled(
                        if status.hovered {
                            theme::accent_mid()
                        } else {
                            theme::accent_action()
                        },
                        10.0,
                    );
                    if !ready {
                        look.opacity = 0.5;
                    }
                    look
                }),
        );
        let mut inside = column![field];
        if self.workspace_open {
            let mut options = row![].spacing(6);
            for (index, choice) in self.workspaces.iter().enumerate() {
                let on = choice.name == workspace.name;
                options = options.push(
                    pressable(label(choice.name.clone(), typography::BODY.size(14.0, 20.0)))
                        .height(30)
                        .padding(Padding::from([0.0, 11.0]))
                        .center()
                        .on_press(Message::ChooseWorkspace(index))
                        .style(chip_look(on)),
                );
            }
            inside = inside.push(
                container(scrollable(options).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(0).scroller_width(0),
                )))
                .padding(Padding {
                    left: 17.0,
                    right: 14.0,
                    bottom: 8.0,
                    ..Padding::ZERO
                }),
            );
        }
        if let Some(notice) = &self.notice {
            inside = inside.push(
                container(label(notice.clone(), typography::BODY.size(13.5, 18.0)).color(theme::body()))
                    .padding(Padding {
                        left: 20.0,
                        right: 14.0,
                        bottom: 6.0,
                        ..Padding::ZERO
                    }),
            );
        }
        inside = inside.push(container(bottom).padding(Padding {
            left: 17.0,
            right: 14.0,
            bottom: 11.0,
            ..Padding::ZERO
        }));
        container(inside)
            .width(COLUMN)
            .style(|_| container::Style {
                background: Some(Background::Color(COMPOSER)),
                border: Border {
                    color: COMPOSER_EDGE,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// For the tests: what the window shows of itself, written to the file
    /// `AMITY_CHAT_STATE_FILE` names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_CHAT_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "conversations": self.conversations.iter().map(|conversation| serde_json::json!({
                "id": conversation.id,
                "title": conversation.title,
                "workspace": conversation.workspace,
                "messages": conversation.messages.len(),
                "tools": conversation.tools,
            })).collect::<Vec<_>>(),
            "current": self.current,
            "messages": self.conversation().map(|conversation| conversation.messages.iter().map(|entry| serde_json::json!({
                "from": match entry.from { Speaker::You => "you", Speaker::Amity => "amity" },
                "text": entry.text,
                "failed": entry.failed,
                "source": entry.source,
            })).collect::<Vec<_>>()),
            "filter": self.filter,
            "workspace": self.current_workspace().name,
            "workspaces": self.workspaces.iter().map(|workspace| workspace.name.clone()).collect::<Vec<_>>(),
            "tools": self.current_tools(),
            "draft": self.draft.text(),
            "waiting": self.waiting,
            "attachment": self.attachment,
            "notice": self.notice,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// The composer's keys: Enter sends, Shift+Enter starts a new line.
fn keys(press: KeyPress) -> Option<Binding<Message>> {
    if let Key::Named(Named::Enter) = press.key.as_ref() {
        if !press.modifiers.shift() {
            return Some(Binding::Custom(Message::Send));
        }
    }
    Binding::from_key_press(press)
}

/// The user's message, in Markdown: its code in a darker box of its own.
fn mine<'a>(text: &str) -> Element<'a, Message> {
    let mut parts: Column<'a, Message> = column![].spacing(10);
    for block in amity_markdown::parse(text) {
        parts = parts.push(match block {
            // Code keeps its lines: what does not fit the bubble is cut off at its edge.
            Block::Code { text, .. } => container(
                label(text, typography::CODE.size(14.0, 21.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)
            .padding(Padding::from([8.0, 12.0]))
            .style(|_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.28,
                    ..Color::BLACK
                })),
                border: Border::default().rounded(9),
                ..container::Style::default()
            })
            .into(),
            Block::Paragraph(spans)
            | Block::Quote(spans)
            | Block::Heading { spans, .. }
            | Block::Item { spans, .. } => spans_view(spans, 16.0, 23.0, theme::text()),
            Block::Rule => line(Color {
                a: 0.3,
                ..Color::WHITE
            }),
        });
    }
    parts.into()
}

/// Amity's answer, in Markdown.
fn answer<'a>(text: &str, in_workspace: bool) -> Element<'a, Message> {
    let mut parts: Column<'a, Message> = column![].spacing(14).width(Length::Fill);
    for block in amity_markdown::parse(text) {
        parts = parts.push(block_view(block, in_workspace));
    }
    parts.into()
}

fn spans_view<'a>(spans: Vec<Span>, size: f32, line: f32, color: Color) -> Element<'a, Message> {
    let parts: Vec<iced::widget::text::Span<'a, ()>> = spans
        .into_iter()
        .map(|part| {
            let mut face = if part.code {
                font(typography::CODE)
            } else {
                font(typography::BODY)
            };
            if part.strong {
                face.weight = iced::font::Weight::Semibold;
            }
            if part.emphasis {
                face.style = iced::font::Style::Italic;
            }
            let ink = if part.code || part.link.is_some() {
                CODE_INK
            } else {
                color
            };
            span(part.text)
                .font(face)
                .color(ink)
                .size(if part.code { size - 1.0 } else { size })
                .underline(part.link.is_some())
                .strikethrough(part.strike)
        })
        .collect();
    rich_text(parts)
        .line_height(LineHeight::Absolute(line.into()))
        .width(Length::Fill)
        .into()
}

fn block_view<'a>(block: Block, in_workspace: bool) -> Element<'a, Message> {
    match block {
        Block::Heading { level, spans } => {
            spans_view(spans, if level == 1 { 20.0 } else { 17.0 }, 26.0, theme::text())
        }
        Block::Paragraph(spans) => spans_view(spans, 16.0, 23.0, WORDS),
        Block::Quote(spans) => container(spans_view(spans, 16.0, 23.0, theme::muted()))
            .padding(Padding {
                left: 14.0,
                ..Padding::ZERO
            })
            .into(),
        Block::Item { depth, marker, spans } => {
            let lead = match marker {
                Marker::Bullet => "•".to_owned(),
                Marker::Number(number) => format!("{number}."),
                Marker::Task { done: true, .. } => "☑".to_owned(),
                Marker::Task { done: false, .. } => "☐".to_owned(),
            };
            row![
                container(label(lead, typography::BODY.size(16.0, 23.0)).color(theme::muted())).width(20),
                spans_view(spans, 16.0, 23.0, WORDS)
            ]
            .padding(Padding {
                left: 20.0 * depth as f32,
                ..Padding::ZERO
            })
            .into()
        }
        Block::Rule => line(Color::from_rgb8(0x25, 0x24, 0x40)),
        Block::Code { info, text } => {
            let name = amity_markdown::file_name(&info).map(str::to_owned);
            let shown = name
                .clone()
                .unwrap_or_else(|| info.split_whitespace().next().unwrap_or("Code").to_owned());
            let mut head = row![
                label(shown, typography::CODE.size(14.0, 20.0)).color(theme::body()),
                space().width(Length::Fill)
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            head = head.push(
                pressable(label("Copy", typography::BODY.size(14.5, 20.0)).color(CODE_INK))
                    .height(30)
                    .padding(Padding::from([0.0, 10.0]))
                    .center()
                    .on_press(Message::Copy(text.clone()))
                    .style(|status| {
                        if status.hovered {
                            Appearance::filled(theme::hover_fill(), 7.0)
                        } else {
                            Appearance::clear(7.0)
                        }
                    }),
            );
            if let (Some(name), true) = (name, in_workspace) {
                head = head.push(
                    pressable(
                        label("Insert into project", typography::BODY.size(14.5, 20.0)).color(theme::body()),
                    )
                    .height(30)
                    .padding(Padding::from([0.0, 12.0]))
                    .center()
                    .on_press(Message::Insert(name, text.clone()))
                    .style(|status| {
                        Appearance::filled(
                            if status.hovered {
                                Color::from_rgb8(0x3B, 0x2C, 0x75)
                            } else {
                                INSERT
                            },
                            7.0,
                        )
                    }),
                );
            }
            container(column![
                container(head)
                    .height(36)
                    .padding(Padding {
                        left: 16.0,
                        right: 4.0,
                        ..Padding::ZERO
                    })
                    .style(|_| container::Style {
                        background: Some(Background::Color(CODE_HEAD)),
                        border: Border {
                            radius: iced::border::Radius {
                                top_left: 11.0,
                                top_right: 11.0,
                                bottom_right: 0.0,
                                bottom_left: 0.0
                            },
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                container(
                    label(text, typography::CODE.size(14.0, 21.0))
                        .color(WORDS)
                        .wrapping(Wrapping::None)
                )
                .width(Length::Fill)
                .padding(Padding {
                    top: 14.0,
                    right: 16.0,
                    bottom: 16.0,
                    left: 16.0
                })
                .style(|_| container::Style {
                    background: Some(Background::Color(CODE_GROUND)),
                    border: Border {
                        radius: iced::border::Radius {
                            top_left: 0.0,
                            top_right: 0.0,
                            bottom_right: 11.0,
                            bottom_left: 11.0
                        },
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            ])
            .padding(1)
            .style(|_| container::Style {
                background: Some(Background::Color(CODE_EDGE)),
                border: Border {
                    color: CODE_EDGE,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into()
        }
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

/// A folder as people write it: the home folder as "~".
fn tilde(folder: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    amity_fs::usage::tilde(folder, &home)
}
