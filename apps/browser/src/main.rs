//! The Browser (design screenshot 18): tabs, an address field that marks a developer's own
//! server (DEV), "Ask Amity about this page", the page, and developer tools: Console (with
//! "Ask Amity why" on errors), Network, Elements and Performance. The page is drawn by a
//! Chromium-based engine installed on the system (cdp.rs), which the window drives.
//!
//! `amity-browser [ADDRESS…]`

mod cdp;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};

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
    mouse,
    widget::{
        canvas, column, container, image, row, scrollable, space, stack, text::Wrapping, text_input, Column,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size,
    Subscription, Task, Theme,
};
use serde_json::json;

const APP_ID: &str = "org.amityos.Browser";
const ADDRESS_ID: &str = "browser-address";
// Measured on screenshot 18 (logical pixels).
const WIDTH: f32 = 1318.0;
const HEIGHT: f32 = 774.0;
const TAB_STRIP: f32 = 41.0;
const TOOLBAR: f32 = 50.0;
const TOOLS: f32 = 211.0;
const TOOL_TABS: f32 = 36.0;
const STRIP: Color = Color::from_rgb8(0x0B, 0x0A, 0x1C);
const BAR: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const BAR_LINE: Color = Color::from_rgb8(0x23, 0x22, 0x3E);
const FIELD: Color = Color::from_rgb8(0x0B, 0x0A, 0x1C);
const FIELD_EDGE: Color = Color::from_rgb8(0x26, 0x25, 0x3D);
const DEV_FILL: Color = Color::from_rgb8(0x1A, 0x26, 0x43);
const DEV_INK: Color = Color::from_rgb8(0x93, 0xC5, 0xFD);
const ASK_FILL: Color = Color::from_rgb8(0x2A, 0x1F, 0x55);
const TOOLS_FILL: Color = Color::from_rgb8(0x09, 0x08, 0x1A);
const TOOLS_LINE: Color = Color::from_rgb8(0x17, 0x16, 0x27);
const WARN: Color = Color::from_rgb8(0xFC, 0xD3, 0x4D);
const ERROR: Color = Color::from_rgb8(0xFC, 0xA5, 0xA5);
const ERROR_DOT: Color = Color::from_rgb8(0xF8, 0x71, 0x71);
const LINK: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const LOG: Color = Color::from_rgb8(0xC9, 0xC6, 0xE4);
const PAGE_BLANK: Color = Color::from_rgb8(0xF7, 0xF6, 0xFB);
const TAB_COLOURS: [Color; 5] = [
    Color::from_rgb8(0x34, 0xD3, 0x99),
    Color::from_rgb8(0x81, 0x8C, 0xF8),
    Color::from_rgb8(0xF4, 0x72, 0xB6),
    Color::from_rgb8(0xFB, 0xBF, 0x24),
    Color::from_rgb8(0x60, 0xA5, 0xFA),
];

fn main() -> iced::Result {
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(Browser::new, Browser::update, Browser::view)
        .title(Browser::title)
        .subscription(Browser::subscription)
        .theme(|_: &Browser| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

type Channel = (
    UnboundedSender<cdp::Event>,
    Mutex<Option<UnboundedReceiver<cdp::Event>>>,
);

/// The engine's events, for the window's subscription (one channel for the process).
fn channel() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
        (sender, Mutex::new(Some(receiver)))
    })
}

fn engine_events() -> impl iced::futures::Stream<Item = cdp::Event> {
    use iced::futures::StreamExt;
    match channel().1.lock().ok().and_then(|mut receiver| receiver.take()) {
        Some(receiver) => receiver.boxed(),
        None => iced::futures::stream::pending().boxed(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Console,
    Network,
    Elements,
    Performance,
}

#[derive(Clone, Debug)]
struct Line {
    level: String,
    text: String,
    source: Option<String>,
}

#[derive(Clone, Debug)]
struct Request {
    id: String,
    method: String,
    url: String,
    kind: String,
    status: Option<u16>,
    bytes: Option<u64>,
    failed: Option<String>,
}

struct Tab {
    id: String,
    url: String,
    title: String,
    loading: bool,
    frame: Option<image::Handle>,
    frames: u64,
    console: Vec<Line>,
    requests: Vec<Request>,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Engine(cdp::Event),
    Started(Result<(), String>),
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Address(String),
    Go,
    Back,
    Forward,
    Reload,
    Tool(Tool),
    Pointer(PagePointer),
    Key(Key, Modifiers, Option<String>, bool),
    AskPage,
    AskWhy(usize),
    Asked(Result<String, String>),
    Dismiss,
    Elements(Result<Vec<String>, String>),
    Metrics(Result<Vec<(String, f64)>, String>),
    Tick,
}

/// What the pointer did on the page, in the page's pixels.
#[derive(Clone, Copy, Debug)]
enum PagePointer {
    Move(Point),
    Press(Point),
    Release(Point),
    Wheel(Point, f32, f32),
}

struct Browser {
    engine: Option<Arc<cdp::Engine>>,
    problem: Option<String>,
    tabs: Vec<Tab>,
    active: usize,
    address: String,
    editing: bool,
    tool: Tool,
    page_focused: bool,
    answer: Option<Result<String, String>>,
    asking: bool,
    elements: Vec<String>,
    metrics: Vec<(String, f64)>,
    pending: Vec<String>,
}

impl Browser {
    fn new() -> (Browser, Task<Message>) {
        let mut pending: Vec<String> = std::env::args()
            .skip(1)
            .map(|address| cdp::address_of(&address))
            .collect();
        if pending.is_empty() {
            pending.push("about:blank".to_owned());
        }
        let browser = Browser {
            engine: None,
            problem: None,
            tabs: Vec::new(),
            active: 0,
            address: String::new(),
            editing: false,
            tool: Tool::Console,
            page_focused: false,
            answer: None,
            asking: false,
            elements: Vec::new(),
            metrics: Vec::new(),
            pending,
        };
        browser.write_state();
        // The engine starts off the window's thread: it takes a second or two.
        let start = Task::perform(
            async {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(start_engine());
                });
                receiver
                    .await
                    .unwrap_or(Err("the engine did not start".to_owned()))
            },
            |result| {
                Message::Started(result.map(|engine| {
                    ENGINE
                        .get_or_init(|| Mutex::new(None))
                        .lock()
                        .map(|mut slot| *slot = Some(engine))
                        .ok();
                }))
            },
        );
        (browser, start)
    }

    fn title(&self) -> String {
        match self.tabs.get(self.active) {
            Some(tab) if !tab.title.is_empty() => format!("{} — Browser", tab.title),
            _ => "Browser".to_owned(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(engine_events).map(Message::Engine),
            iced::event::listen_with(keys),
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick),
        ])
    }

    fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn open(&mut self, url: &str) -> Task<Message> {
        let Some(engine) = self.engine.clone() else {
            return Task::none();
        };
        match engine.open_tab(url, (WIDTH - 2.0) as u32, page_height() as u32) {
            Ok(id) => {
                self.tabs.push(Tab {
                    id,
                    url: url.to_owned(),
                    title: String::new(),
                    loading: url != "about:blank",
                    frame: None,
                    frames: 0,
                    console: Vec::new(),
                    requests: Vec::new(),
                });
                self.active = self.tabs.len() - 1;
                self.address = if url == "about:blank" {
                    String::new()
                } else {
                    url.to_owned()
                };
                if url == "about:blank" {
                    self.editing = true;
                    return iced::widget::operation::focus(ADDRESS_ID);
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        Task::none()
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Started(result) => {
                match result {
                    Ok(()) => {
                        self.engine = ENGINE
                            .get()
                            .and_then(|slot| slot.lock().ok()?.take())
                            .map(Arc::new);
                        if let Some(engine) = &self.engine {
                            let _ = engine.call(None, "Target.setDiscoverTargets", json!({"discover": true}));
                        }
                        let pending = std::mem::take(&mut self.pending);
                        let mut tasks = Vec::new();
                        for url in pending {
                            tasks.push(self.open(&url));
                        }
                        self.active = 0;
                        return Task::batch(tasks);
                    }
                    Err(problem) => self.problem = Some(problem),
                }
                Task::none()
            }
            Message::Engine(event) => self.engine_event(event),
            Message::Tab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    self.address = self.tabs[index].url.clone();
                    if self.address == "about:blank" {
                        self.address.clear();
                    }
                }
                Task::none()
            }
            Message::CloseTab(index) => {
                if index < self.tabs.len() {
                    let tab = self.tabs.remove(index);
                    if let Some(engine) = &self.engine {
                        engine.close_tab(&tab.id);
                    }
                    if self.tabs.is_empty() {
                        return iced::exit();
                    }
                    self.active = self.active.min(self.tabs.len() - 1);
                    self.address = self.tabs[self.active].url.clone();
                }
                Task::none()
            }
            Message::NewTab => self.open("about:blank"),
            Message::Address(text) => {
                self.address = text;
                self.editing = true;
                self.page_focused = false;
                Task::none()
            }
            Message::Go => {
                let url = cdp::address_of(&self.address);
                self.editing = false;
                if url.is_empty() {
                    return Task::none();
                }
                if let (Some(engine), Some(tab)) = (&self.engine, self.tabs.get_mut(self.active)) {
                    tab.loading = true;
                    tab.console.clear();
                    tab.requests.clear();
                    if let Err(problem) = engine.call(Some(&tab.id), "Page.navigate", json!({"url": url})) {
                        self.problem = Some(problem);
                    }
                    tab.url = url.clone();
                    self.address = url;
                } else if self.engine.is_some() {
                    return self.open(&url);
                }
                self.page_focused = true;
                Task::none()
            }
            Message::Back | Message::Forward => {
                let (Some(engine), Some(tab)) = (&self.engine, self.tab()) else {
                    return Task::none();
                };
                let step: i64 = if matches!(message, Message::Back) { -1 } else { 1 };
                if let Ok(history) = engine.call(Some(&tab.id), "Page.getNavigationHistory", json!({})) {
                    let current = history["currentIndex"].as_i64().unwrap_or(0);
                    if let Some(entry) = history["entries"]
                        .as_array()
                        .and_then(|entries| entries.get((current + step).max(0) as usize))
                    {
                        if (current + step) >= 0 {
                            let _ = engine.call(
                                Some(&tab.id),
                                "Page.navigateToHistoryEntry",
                                json!({"entryId": entry["id"]}),
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::Reload => {
                if let (Some(engine), Some(tab)) = (&self.engine, self.tabs.get_mut(self.active)) {
                    tab.console.clear();
                    tab.requests.clear();
                    tab.loading = true;
                    let _ = engine.call(Some(&tab.id), "Page.reload", json!({}));
                }
                Task::none()
            }
            Message::Tool(tool) => {
                self.tool = tool;
                self.refresh_tool()
            }
            Message::Pointer(pointer) => {
                let (Some(engine), Some(tab)) = (self.engine.clone(), self.tab().map(|tab| tab.id.clone()))
                else {
                    return Task::none();
                };
                let take = !self.page_focused;
                self.page_focused = true;
                self.editing = false;
                let (kind, at, extra) = match pointer {
                    PagePointer::Move(at) => ("mouseMoved", at, json!({})),
                    PagePointer::Press(at) => {
                        ("mousePressed", at, json!({"button": "left", "clickCount": 1}))
                    }
                    PagePointer::Release(at) => {
                        ("mouseReleased", at, json!({"button": "left", "clickCount": 1}))
                    }
                    PagePointer::Wheel(at, x, y) => ("mouseWheel", at, json!({"deltaX": x, "deltaY": y})),
                };
                let mut params = json!({"type": kind, "x": at.x, "y": at.y});
                if let (Some(params), Some(extra)) = (params.as_object_mut(), extra.as_object()) {
                    params.extend(extra.clone());
                }
                engine.send(&tab, "Input.dispatchMouseEvent", params);
                if take {
                    // The window keeps the keyboard; the address field lets go of it.
                    return iced::widget::operation::focus("browser-nowhere");
                }
                Task::none()
            }
            Message::Key(key, modifiers, text, captured) => self.key(key, modifiers, text, captured),
            Message::AskPage => self.ask_page(),
            Message::AskWhy(index) => {
                let Some(tab) = self.tab() else {
                    return Task::none();
                };
                let Some(line) = tab.console.get(index) else {
                    return Task::none();
                };
                let context: Vec<String> = tab
                    .requests
                    .iter()
                    .filter(|request| {
                        request.failed.is_some() || request.status.is_some_and(|status| status >= 400)
                    })
                    .take(10)
                    .map(|request| {
                        format!(
                            "{} {} → {}",
                            request.method,
                            request.url,
                            request.failed.clone().unwrap_or_else(|| request
                                .status
                                .map(|status| status.to_string())
                                .unwrap_or_default())
                        )
                    })
                    .collect();
                let text = format!(
                    "Explain why this error happens on {} and how to fix it.\n\n{}{}\n\nFailed requests:\n{}",
                    tab.url,
                    line.text,
                    line.source
                        .as_ref()
                        .map(|source| format!(" ({source})"))
                        .unwrap_or_default(),
                    context.join("\n")
                );
                self.send_to_amity(text)
            }
            Message::Asked(result) => {
                self.asking = false;
                self.answer = Some(result);
                Task::none()
            }
            Message::Dismiss => {
                self.answer = None;
                Task::none()
            }
            Message::Elements(result) => {
                self.elements = result.unwrap_or_else(|problem| vec![problem]);
                Task::none()
            }
            Message::Metrics(result) => {
                self.metrics = result.unwrap_or_default();
                Task::none()
            }
            Message::Tick => self.refresh_tool(),
        }
    }

    fn engine_event(&mut self, event: cdp::Event) -> Task<Message> {
        let find = |tabs: &mut Vec<Tab>, id: &str| tabs.iter_mut().position(|tab| tab.id == id);
        match event {
            cdp::Event::Frame { tab, jpeg } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    if let Ok(picture) =
                        ::image::load_from_memory_with_format(&jpeg, ::image::ImageFormat::Jpeg)
                    {
                        let rgba = picture.to_rgba8();
                        let (width, height) = rgba.dimensions();
                        self.tabs[index].frame =
                            Some(image::Handle::from_rgba(width, height, rgba.into_raw()));
                        self.tabs[index].frames += 1;
                    }
                }
            }
            cdp::Event::Navigated { tab, url } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    self.tabs[index].url = url.clone();
                    if index == self.active && !self.editing {
                        self.address = if url == "about:blank" { String::new() } else { url };
                    }
                }
            }
            cdp::Event::Title { tab, title } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    self.tabs[index].title = title;
                }
            }
            cdp::Event::Loading { tab, loading } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    self.tabs[index].loading = loading;
                }
            }
            cdp::Event::Console {
                tab,
                level,
                text,
                source,
            } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    let console = &mut self.tabs[index].console;
                    if console.len() < 1000 {
                        console.push(Line { level, text, source });
                    }
                }
            }
            cdp::Event::Request {
                tab,
                id,
                method,
                url,
                kind,
            } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    let requests = &mut self.tabs[index].requests;
                    if requests.len() < 1000 {
                        requests.push(Request {
                            id,
                            method,
                            url,
                            kind,
                            status: None,
                            bytes: None,
                            failed: None,
                        });
                    }
                }
            }
            cdp::Event::Response {
                tab,
                id,
                status,
                mime,
            } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    if let Some(request) = self.tabs[index]
                        .requests
                        .iter_mut()
                        .rev()
                        .find(|request| request.id == id)
                    {
                        request.status = Some(status);
                        if request.kind.is_empty() {
                            request.kind = mime;
                        }
                        if status >= 400 {
                            // A failed request is an error of the page, as a browser's console says.
                            let line = Line {
                                level: "error".to_owned(),
                                text: format!("{} {} {status}", request.method, path_of(&request.url)),
                                source: None,
                            };
                            self.tabs[index].console.push(line);
                        }
                    }
                }
            }
            cdp::Event::Finished { tab, id, bytes } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    if let Some(request) = self.tabs[index]
                        .requests
                        .iter_mut()
                        .rev()
                        .find(|request| request.id == id)
                    {
                        request.bytes = Some(bytes);
                    }
                }
            }
            cdp::Event::Failed { tab, id, reason } => {
                if let Some(index) = find(&mut self.tabs, &tab) {
                    if let Some(request) = self.tabs[index]
                        .requests
                        .iter_mut()
                        .rev()
                        .find(|request| request.id == id)
                    {
                        request.failed = Some(reason);
                    }
                }
            }
            cdp::Event::Gone(why) => {
                if self.tabs.is_empty() || why.contains("engine") {
                    self.problem = Some(format!("The browser's engine stopped: {why}."));
                }
            }
        }
        Task::none()
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, text: Option<String>, captured: bool) -> Task<Message> {
        let letter = match key.as_ref() {
            Key::Character(letter) => letter.to_lowercase(),
            _ => String::new(),
        };
        if modifiers.control() {
            match letter.as_str() {
                "t" => return self.perform(Message::NewTab),
                "w" => return self.perform(Message::CloseTab(self.active)),
                "l" => {
                    self.editing = true;
                    self.page_focused = false;
                    return Task::batch([
                        iced::widget::operation::focus(ADDRESS_ID),
                        iced::widget::operation::select_all(ADDRESS_ID),
                    ]);
                }
                "r" => return self.perform(Message::Reload),
                _ => {}
            }
            if matches!(key.as_ref(), Key::Named(Named::Tab)) && !self.tabs.is_empty() {
                let count = self.tabs.len();
                self.active = if modifiers.shift() {
                    (self.active + count - 1) % count
                } else {
                    (self.active + 1) % count
                };
                self.address = self.tabs[self.active].url.clone();
                return Task::none();
            }
        }
        if modifiers.alt() {
            match key.as_ref() {
                Key::Named(Named::ArrowLeft) => return self.perform(Message::Back),
                Key::Named(Named::ArrowRight) => return self.perform(Message::Forward),
                _ => {}
            }
        }
        if matches!(key.as_ref(), Key::Named(Named::F5)) {
            return self.perform(Message::Reload);
        }
        if !self.page_focused || captured {
            return Task::none();
        }
        let (Some(engine), Some(tab)) = (&self.engine, self.tab()) else {
            return Task::none();
        };
        let named = match key.as_ref() {
            Key::Named(named) => cdp::key_names(&format!("{named:?}").replace("Arrow", "Arrow")),
            _ => None,
        };
        let modifier_bits = (if modifiers.alt() { 1 } else { 0 })
            | (if modifiers.control() { 2 } else { 0 })
            | (if modifiers.shift() { 8 } else { 0 });
        if let Some((code, name, physical)) = named {
            for kind in ["rawKeyDown", "keyUp"] {
                engine.send(&tab.id, "Input.dispatchKeyEvent", json!({"type": kind, "windowsVirtualKeyCode": code, "key": name, "code": physical, "modifiers": modifier_bits, "text": if name == "Enter" && kind == "rawKeyDown" { "\r" } else { "" }}));
            }
            if name == "Enter" {
                engine.send(
                    &tab.id,
                    "Input.dispatchKeyEvent",
                    json!({"type": "char", "text": "\r", "unmodifiedText": "\r"}),
                );
            }
        } else if let Some(text) =
            text.filter(|text| !text.chars().any(char::is_control) && !modifiers.control())
        {
            engine.send(&tab.id, "Input.insertText", json!({"text": text}));
        }
        Task::none()
    }

    /// Reads what the open tool shows: the document's outline, the performance metrics.
    fn refresh_tool(&self) -> Task<Message> {
        let (Some(engine), Some(tab)) = (self.engine.clone(), self.tab()) else {
            return Task::none();
        };
        let id = tab.id.clone();
        match self.tool {
            Tool::Elements => Task::perform(
                async move {
                    let (sender, receiver) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let result = engine
                            .call(Some(&id), "DOM.getDocument", json!({"depth": 4}))
                            .map(|document| {
                                let mut lines = Vec::new();
                                outline(&document["root"], 0, &mut lines);
                                lines
                            });
                        let _ = sender.send(result);
                    });
                    receiver.await.unwrap_or(Err("no answer".to_owned()))
                },
                Message::Elements,
            ),
            Tool::Performance => Task::perform(
                async move {
                    let (sender, receiver) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let result =
                            engine
                                .call(Some(&id), "Performance.getMetrics", json!({}))
                                .map(|metrics| {
                                    metrics["metrics"]
                                        .as_array()
                                        .map(|list| {
                                            list.iter()
                                                .filter_map(|metric| {
                                                    Some((
                                                        metric["name"].as_str()?.to_owned(),
                                                        metric["value"].as_f64()?,
                                                    ))
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default()
                                });
                        let _ = sender.send(result);
                    });
                    receiver.await.unwrap_or(Err("no answer".to_owned()))
                },
                Message::Metrics,
            ),
            _ => Task::none(),
        }
    }

    /// Asks Amity about the page: its address, title, words, and the console's errors.
    fn ask_page(&mut self) -> Task<Message> {
        let (Some(engine), Some(tab)) = (self.engine.clone(), self.tab()) else {
            return Task::none();
        };
        let id = tab.id.clone();
        let header = format!(
            "Tell me about this page and what is wrong with it: {} ({})",
            tab.url, tab.title
        );
        let problems: Vec<String> = tab
            .console
            .iter()
            .filter(|line| line.level != "log")
            .take(20)
            .map(|line| format!("{}: {}", line.level, line.text))
            .collect();
        self.asking = true;
        self.answer = None;
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let words = engine
                        .call(Some(&id), "Runtime.evaluate", json!({"expression": "document.body ? document.body.innerText.slice(0, 4000) : ''", "returnByValue": true}))
                        .ok()
                        .and_then(|result| result["result"]["value"].as_str().map(str::to_owned))
                        .unwrap_or_default();
                    let text = format!(
                        "{header}\n\nThe console says:\n{}\n\nThe page's words:\n{words}",
                        problems.join("\n")
                    );
                    let _ = sender.send(
                        amityd::provider()
                            .ask(&amityd::Request::new(text))
                            .map(|reply| reply.text)
                            .map_err(|error| error.to_string()),
                    );
                });
                receiver.await.unwrap_or(Err("Amity did not answer.".to_owned()))
            },
            Message::Asked,
        )
    }

    fn send_to_amity(&mut self, text: String) -> Task<Message> {
        self.asking = true;
        self.answer = None;
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(
                        amityd::provider()
                            .ask(&amityd::Request::new(text))
                            .map(|reply| reply.text)
                            .map_err(|error| error.to_string()),
                    );
                });
                receiver.await.unwrap_or(Err("Amity did not answer.".to_owned()))
            },
            Message::Asked,
        )
    }

    // ---------------------------------------------------------------- the window

    fn view(&self) -> Element<'_, Message> {
        let body = column![
            self.tab_strip(),
            self.toolbar(),
            rule(BAR_LINE),
            self.page(),
            rule(Color::from_rgb8(0x22, 0x21, 0x31)),
            self.tools()
        ];
        window::frame(body, Message::Window)
    }

    fn tab_strip(&self) -> Element<'_, Message> {
        let mut tabs = row![space().width(9)].align_y(Alignment::End).height(TAB_STRIP);
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = index == self.active;
            let colour = TAB_COLOURS
                [(host_of(&tab.url).bytes().map(u32::from).sum::<u32>() as usize) % TAB_COLOURS.len()];
            let title = if !tab.title.is_empty() {
                tab.title.clone()
            } else if tab.url.is_empty() || tab.url == "about:blank" {
                "New tab".to_owned()
            } else {
                host_of(&tab.url)
            };
            let mut inside = row![
                container(space().width(13).height(13)).style(move |_| container::Style {
                    background: Some(Background::Color(colour)),
                    border: Border::default().rounded(3.5),
                    ..container::Style::default()
                }),
                space().width(10),
                label(title, typography::BODY.size(14.5, 18.0))
                    .color(if active { theme::text() } else { theme::muted() })
                    .wrapping(Wrapping::None)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center);
            if active {
                inside = inside.push(
                    pressable(icon(Icon::X, 12.0, theme::muted()))
                        .padding(3)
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
                    .width(219)
                    .height(34)
                    .padding(Padding {
                        left: 12.0,
                        right: 10.0,
                        ..Padding::ZERO
                    })
                    .align_y(iced::alignment::Vertical::Center)
                    .on_press(Message::Tab(index))
                    .style(move |status| {
                        if active {
                            Appearance {
                                background: Some(Background::Color(BAR)),
                                border: Border {
                                    radius: iced::border::Radius {
                                        top_left: 10.0,
                                        top_right: 10.0,
                                        bottom_right: 0.0,
                                        bottom_left: 0.0,
                                    },
                                    ..Border::default()
                                },
                                ..Appearance::clear(0.0)
                            }
                        } else if status.hovered {
                            Appearance::filled(theme::hover_fill(), 8.0)
                        } else {
                            Appearance::clear(8.0)
                        }
                    }),
            );
            tabs = tabs.push(space().width(4));
        }
        tabs = tabs.push(
            container(
                pressable(icon(Icon::Plus, 15.0, theme::body()))
                    .width(30)
                    .height(30)
                    .center()
                    .on_press(Message::NewTab)
                    .style(|status| {
                        if status.hovered {
                            Appearance::filled(theme::hover_fill(), 7.0)
                        } else {
                            Appearance::clear(7.0)
                        }
                    }),
            )
            .height(34)
            .center_y(34),
        );
        let strip = row![
            tabs,
            iced::widget::mouse_area(container(space()).width(Length::Fill).height(TAB_STRIP))
                .on_press(Message::Window(WindowAction::Move))
                .on_double_click(Message::Window(WindowAction::ToggleMaximize)),
            container(window::controls(Controls::CLOSE, Message::Window))
                .height(TAB_STRIP)
                .center_y(TAB_STRIP),
            space().width(6),
        ];
        container(strip)
            .width(Length::Fill)
            .height(TAB_STRIP)
            .style(|_| container::Style {
                background: Some(Background::Color(STRIP)),
                border: Border {
                    radius: window::top_radius(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let button = |symbol: Icon, press: Message, enabled: bool| {
            pressable(icon(
                symbol,
                17.0,
                if enabled {
                    theme::body()
                } else {
                    Color::from_rgb8(0x6E, 0x6A, 0x96)
                },
            ))
            .width(32)
            .height(32)
            .center()
            .on_press_maybe(enabled.then_some(press))
            .style(|status| {
                if status.hovered {
                    Appearance::filled(theme::hover_fill(), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            })
        };
        let url = self.address.clone();
        let dev = cdp::is_dev(&url);
        let mut field_row = row![].align_y(Alignment::Center);
        if dev {
            field_row = field_row.push(space().width(12)).push(
                container(label("DEV", typography::LABEL_STRONG.size(12.5, 16.0)).color(DEV_INK))
                    .padding(Padding::from([3.0, 8.5]))
                    .style(|_| container::Style {
                        background: Some(Background::Color(DEV_FILL)),
                        border: Border::default().rounded(6),
                        ..container::Style::default()
                    }),
            );
        }
        let shown = if self.editing || !dev {
            url.clone()
        } else {
            url.split("://")
                .nth(1)
                .unwrap_or(&url)
                .trim_end_matches('/')
                .to_owned()
        };
        field_row = field_row.push(
            text_input("Search, or type an address", &shown)
                .id(ADDRESS_ID)
                .on_input(Message::Address)
                .on_submit(Message::Go)
                .font(font(typography::CODE))
                .size(15.0)
                .padding(Padding {
                    top: 8.0,
                    right: 12.0,
                    bottom: 8.0,
                    left: 10.0,
                })
                .style(|_, _| text_input::Style {
                    background: Background::Color(Color::TRANSPARENT),
                    border: Border::default(),
                    icon: theme::muted(),
                    placeholder: theme::placeholder(),
                    value: theme::text(),
                    selection: Color {
                        a: 0.35,
                        ..theme::accent_color()
                    },
                }),
        );
        let field = container(field_row)
            .width(Length::Fill)
            .height(34)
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
        let ask = pressable(
            row![
                emblem(16.0),
                label(
                    if self.asking {
                        "Amity is reading the page…"
                    } else {
                        "Ask Amity about this page"
                    },
                    typography::BODY.weight(500).size(15.0, 20.0)
                )
                .color(theme::text())
                .wrapping(Wrapping::None)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .height(34)
        .padding(Padding::from([0.0, 14.0]))
        .center()
        .on_press_maybe((self.tab().is_some() && !self.asking).then_some(Message::AskPage))
        .style(|status| {
            Appearance::filled(
                if status.hovered {
                    Color::from_rgb8(0x35, 0x28, 0x6B)
                } else {
                    ASK_FILL
                },
                10.0,
            )
        });
        let can_back = true;
        let bar = row![
            space().width(13),
            button(Icon::ChevronLeft, Message::Back, can_back),
            space().width(7),
            button(Icon::ChevronRight, Message::Forward, true),
            space().width(9),
            button(Icon::RotateCw, Message::Reload, self.tab().is_some()),
            space().width(14),
            field,
            space().width(7),
            ask,
            space().width(9),
        ]
        .align_y(Alignment::Center);
        container(bar)
            .width(Length::Fill)
            .height(TOOLBAR)
            .style(|_| container::Style {
                background: Some(Background::Color(BAR)),
                ..container::Style::default()
            })
            .into()
    }

    fn page(&self) -> Element<'_, Message> {
        let height = page_height();
        let base: Element<'_, Message> = if let Some(problem) = &self.problem {
            container(
                column![
                    label(
                        "The page cannot be shown",
                        typography::LABEL_STRONG.size(17.0, 22.0)
                    )
                    .color(Color::from_rgb8(0x14, 0x12, 0x2E)),
                    label(problem.clone(), typography::BODY.size(15.0, 22.0))
                        .color(Color::from_rgb8(0x48, 0x42, 0x66))
                ]
                .spacing(6)
                .max_width(560),
            )
            .width(Length::Fill)
            .height(height)
            .center(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(PAGE_BLANK)),
                ..container::Style::default()
            })
            .into()
        } else if let Some(frame) = self.tab().and_then(|tab| tab.frame.clone()) {
            image(frame)
                .width(Length::Fill)
                .height(height)
                .content_fit(iced::ContentFit::Fill)
                .filter_method(image::FilterMethod::Nearest)
                .into()
        } else {
            container(space())
                .width(Length::Fill)
                .height(height)
                .style(|_| container::Style {
                    background: Some(Background::Color(PAGE_BLANK)),
                    ..container::Style::default()
                })
                .into()
        };
        let mut layers = stack![base, canvas(PageInput).width(Length::Fill).height(height)];
        if self.answer.is_some() || self.asking {
            let words = match &self.answer {
                Some(Ok(text)) => text.clone(),
                Some(Err(problem)) => problem.clone(),
                None => "Amity is reading…".to_owned(),
            };
            let card = container(
                column![
                    row![
                        emblem(18.0),
                        label("Amity", typography::LABEL_STRONG.size(15.0, 20.0)).color(theme::text()),
                        space().width(Length::Fill),
                        pressable(icon(Icon::X, 13.0, theme::muted()))
                            .padding(4)
                            .on_press(Message::Dismiss)
                            .style(|_| Appearance::clear(5.0))
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                    scrollable(label(words, typography::BODY.size(14.5, 21.0)).color(LOG))
                        .height(Length::Shrink),
                ]
                .spacing(10),
            )
            .width(420)
            .max_height(height - 32.0)
            .padding(16)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0x15, 0x13, 0x30))),
                border: Border {
                    color: Color::from_rgb8(0x44, 0x39, 0x77),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color {
                        a: 0.35,
                        ..Color::BLACK
                    },
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 24.0,
                },
                ..container::Style::default()
            });
            layers = layers.push(
                container(card)
                    .width(Length::Fill)
                    .height(height)
                    .padding(16)
                    .align_x(iced::alignment::Horizontal::Right),
            );
        }
        layers.into()
    }

    fn tools(&self) -> Element<'_, Message> {
        let tab = |tool: Tool, words: &'static str| {
            let active = self.tool == tool;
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
                    space().height(Length::Fill),
                    label(
                        words,
                        if active {
                            typography::BODY.weight(500).size(14.0, 18.0)
                        } else {
                            typography::BODY.size(14.0, 18.0)
                        }
                    )
                    .color(if active { theme::text() } else { theme::muted() }),
                    space().height(9),
                    underline
                ]
                .width(Length::Shrink),
            )
            .height(TOOL_TABS)
            .on_press(Message::Tool(tool))
            .style(|_| Appearance::clear(0.0))
        };
        let (errors, warnings) = self.tab().map_or((0, 0), |tab| {
            (
                tab.console.iter().filter(|line| line.level == "error").count(),
                tab.console.iter().filter(|line| line.level == "warning").count(),
            )
        });
        let count = |n: usize,
                     one: &'static str,
                     many: &'static str,
                     dot: Color,
                     ink: Color|
         -> Element<'_, Message> {
            row![
                container(space().width(7).height(7)).style(move |_| container::Style {
                    background: Some(Background::Color(dot)),
                    border: Border::default().rounded(3.5),
                    ..container::Style::default()
                }),
                label(
                    format!("{n} {}", if n == 1 { one } else { many }),
                    typography::BODY.size(14.0, 18.0)
                )
                .color(ink)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        };
        let mut counts = row![].spacing(18).align_y(Alignment::Center);
        if errors > 0 {
            counts = counts.push(count(errors, "error", "errors", ERROR_DOT, ERROR));
        }
        if warnings > 0 {
            counts = counts.push(count(warnings, "warning", "warnings", WARN, WARN));
        }
        let tabs = row![
            space().width(15),
            tab(Tool::Console, "Console"),
            space().width(18),
            tab(Tool::Network, "Network"),
            space().width(18),
            tab(Tool::Elements, "Elements"),
            space().width(18),
            tab(Tool::Performance, "Performance"),
            space().width(Length::Fill),
            counts,
            space().width(16)
        ]
        .height(TOOL_TABS)
        .align_y(Alignment::Center);
        let mono = |text: String, ink: Color| {
            label(text, typography::CODE.size(13.5, 22.0))
                .color(ink)
                .wrapping(Wrapping::None)
        };
        let body: Element<'_, Message> = match (self.tool, self.tab()) {
            (_, None) => mono("No page is open.".to_owned(), theme::muted()).into(),
            (Tool::Console, Some(tab)) => {
                let mut lines = column![].padding(Padding {
                    top: 9.0,
                    left: 15.0,
                    right: 15.0,
                    bottom: 8.0,
                });
                if tab.console.is_empty() {
                    lines = lines.push(mono(
                        "The page has written nothing to the console.".to_owned(),
                        theme::muted(),
                    ));
                }
                for (index, line) in tab.console.iter().enumerate() {
                    let (mark, ink) = match line.level.as_str() {
                        "error" => ("✗ ", ERROR),
                        "warning" => ("⚠ ", WARN),
                        _ => ("", LOG),
                    };
                    let text = format!(
                        "{mark}{}{}",
                        line.text,
                        line.source
                            .as_ref()
                            .map(|source| format!(" ({source})"))
                            .unwrap_or_default()
                    );
                    let mut row_ = row![mono(text, ink)].spacing(40).align_y(Alignment::Center);
                    if line.level == "error" {
                        let link: iced::widget::text::Rich<'_, (), Message> =
                            iced::widget::rich_text![iced::widget::span("Ask Amity why")
                                .underline(true)
                                .color(LINK)];
                        row_ = row_.push(
                            pressable(link.size(14.0).font(font(typography::BODY)))
                                .on_press(Message::AskWhy(index))
                                .style(|_| Appearance::clear(3.0)),
                        );
                    }
                    lines = lines.push(row_);
                }
                scrollable(lines)
                    .anchor_bottom()
                    .style(amity_ui::scroll::style)
                    .height(Length::Fill)
                    .into()
            }
            (Tool::Network, Some(tab)) => {
                let mut lines = column![].padding(Padding {
                    top: 9.0,
                    left: 15.0,
                    right: 15.0,
                    bottom: 8.0,
                });
                if tab.requests.is_empty() {
                    lines = lines.push(mono(
                        "No requests yet: reload to see them.".to_owned(),
                        theme::muted(),
                    ));
                }
                for request in &tab.requests {
                    let status = request.failed.clone().unwrap_or_else(|| {
                        request.status.map_or("…".to_owned(), |status| status.to_string())
                    });
                    let ink =
                        if request.failed.is_some() || request.status.is_some_and(|status| status >= 400) {
                            ERROR
                        } else {
                            LOG
                        };
                    let size = request
                        .bytes
                        .map(|bytes| {
                            if bytes >= 1024 {
                                format!("{:.1} KB", bytes as f64 / 1024.0)
                            } else {
                                format!("{bytes} B")
                            }
                        })
                        .unwrap_or_default();
                    lines = lines.push(row![
                        container(mono(request.method.clone(), ink)).width(70),
                        container(mono(status, ink)).width(110),
                        container(mono(request.kind.clone(), theme::muted())).width(110),
                        container(mono(size, theme::muted())).width(90),
                        mono(path_of(&request.url), ink)
                    ]);
                }
                scrollable(lines)
                    .anchor_bottom()
                    .style(amity_ui::scroll::style)
                    .height(Length::Fill)
                    .into()
            }
            (Tool::Elements, Some(_)) => {
                let mut lines = column![].padding(Padding {
                    top: 9.0,
                    left: 15.0,
                    right: 15.0,
                    bottom: 8.0,
                });
                for line in &self.elements {
                    lines = lines.push(mono(line.clone(), LOG));
                }
                scrollable(lines)
                    .style(amity_ui::scroll::style)
                    .height(Length::Fill)
                    .into()
            }
            (Tool::Performance, Some(tab)) => {
                let mut lines = column![].padding(Padding {
                    top: 9.0,
                    left: 15.0,
                    right: 15.0,
                    bottom: 8.0,
                });
                lines = lines.push(mono(format!("Frames drawn: {}", tab.frames), LOG));
                for (name, value) in self.metrics.iter().filter(|(name, _)| {
                    [
                        "Nodes",
                        "Documents",
                        "JSHeapUsedSize",
                        "JSHeapTotalSize",
                        "LayoutCount",
                        "RecalcStyleCount",
                        "ScriptDuration",
                        "TaskDuration",
                    ]
                    .contains(&name.as_str())
                }) {
                    let shown = if name.contains("Heap") {
                        format!("{:.1} MB", value / 1_048_576.0)
                    } else if name.contains("Duration") {
                        format!("{:.0} ms", value * 1000.0)
                    } else {
                        format!("{value:.0}")
                    };
                    lines = lines.push(row![
                        container(mono(name.clone(), theme::muted())).width(220),
                        mono(shown, LOG)
                    ]);
                }
                scrollable(lines)
                    .style(amity_ui::scroll::style)
                    .height(Length::Fill)
                    .into()
            }
        };
        container(column![tabs, rule(TOOLS_LINE), body])
            .width(Length::Fill)
            .height(TOOLS)
            .style(|_| container::Style {
                background: Some(Background::Color(TOOLS_FILL)),
                border: Border {
                    radius: window::bottom_radius(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    /// For the tests: what the Browser shows, written to the file `AMITY_BROWSER_STATE_FILE`
    /// names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_BROWSER_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let tab = self.tab();
        let state = json!({
            "engine": self.engine.is_some(),
            "problem": self.problem,
            "tabs": self.tabs.iter().map(|tab| json!({"url": tab.url, "title": tab.title, "loading": tab.loading, "frames": tab.frames})).collect::<Vec<_>>(),
            "active": self.active,
            "address": self.address,
            "dev": cdp::is_dev(&self.address),
            "tool": format!("{:?}", self.tool),
            "console": tab.map(|tab| tab.console.iter().map(|line| json!({"level": line.level, "text": line.text, "source": line.source})).collect::<Vec<_>>()),
            "requests": tab.map(|tab| tab.requests.iter().map(|request| json!({"method": request.method, "url": request.url, "status": request.status, "failed": request.failed})).collect::<Vec<_>>()),
            "elements": self.elements.len(),
            "metrics": self.metrics.len(),
            "answer": self.answer.as_ref().map(|answer| answer.clone().unwrap_or_else(|problem| problem)),
            "page_focused": self.page_focused,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

static ENGINE: OnceLock<Mutex<Option<cdp::Engine>>> = OnceLock::new();

fn start_engine() -> Result<cdp::Engine, String> {
    let program = cdp::find_engine().ok_or_else(|| "No browser engine is installed: AmityOS's Browser draws pages with Chromium or Google Chrome. Install one of them (the Store, or your package manager), then open the Browser again.".to_owned())?;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let sender = channel().0.clone();
    cdp::Engine::start(&program, &data.join("amity-browser/profile"), move |event| {
        sender.unbounded_send(event).is_ok()
    })
}

fn page_height() -> f32 {
    HEIGHT - 2.0 - TAB_STRIP - TOOLBAR - 1.0 - 1.0 - TOOLS
}

/// The host of an address.
fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_owned()
}

/// The path of an address, for the console and the network list.
fn path_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    match rest.find('/') {
        Some(at) => rest[at..].to_owned(),
        None => "/".to_owned(),
    }
}

/// The document's outline: element names with their id and classes.
fn outline(node: &serde_json::Value, depth: usize, lines: &mut Vec<String>) {
    if lines.len() > 400 || depth > 12 {
        return;
    }
    if node["nodeType"] == 1 {
        let attributes = node["attributes"].as_array().cloned().unwrap_or_default();
        let mut attribute = String::new();
        for pair in attributes.chunks(2) {
            if let [name, value] = pair {
                if name == "id" || name == "class" {
                    attribute.push_str(&format!(
                        " {}=\"{}\"",
                        name.as_str().unwrap_or(""),
                        value.as_str().unwrap_or("")
                    ));
                }
            }
        }
        lines.push(format!(
            "{}<{}{attribute}>",
            "  ".repeat(depth),
            node["localName"].as_str().unwrap_or("?")
        ));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        outline(child, depth + usize::from(node["nodeType"] == 1), lines);
    }
}

/// The pointer on the page.
struct PageInput;

impl canvas::Program<Message> for PageInput {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let at = cursor.position_in(bounds)?;
        let pointer = match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => PagePointer::Move(at),
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => PagePointer::Press(at),
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                PagePointer::Release(at)
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let (x, y) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * 40.0, -y * 40.0),
                    mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
                };
                PagePointer::Wheel(at, x, y)
            }
            _ => return None,
        };
        let action = canvas::Action::publish(Message::Pointer(pointer));
        Some(if matches!(pointer, PagePointer::Move(_)) {
            action
        } else {
            action.and_capture()
        })
    }

    fn draw(
        &self,
        _state: &(),
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        Vec::new()
    }

    fn mouse_interaction(&self, _state: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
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

fn rule<'a>(color: Color) -> Element<'a, Message> {
    container(space().height(1))
        .width(Length::Fill)
        .style(move |_| filled(color))
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

#[allow(dead_code)]
fn unused(_: Column<'_, Message>, _: Size) {}
