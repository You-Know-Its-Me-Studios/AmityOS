//! Amity Store (design screenshot 11): kits, toolchains, applications by shelf, Amity's
//! models and skills, and what is installed. Applications come from the Flatpak remotes'
//! AppStream data and are installed through the shell's install dialog (screenshot 22),
//! which shows what each asks for; toolchains are installed and updated through PackageKit.

mod catalog;

use std::{path::PathBuf, time::Duration};

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, WindowAction},
};
use iced::{
    widget::{column, container, image, row, scrollable, space, stack, text::Wrapping, text_input, Column},
    Alignment, Background, Border, Color, Element, Length, Padding, Subscription, Task,
};

use catalog::{App, Kit, Shelf, Standing, Toolchain, TOOLCHAINS};

const APP_ID: &str = "org.amityos.Store";
const SEARCH_ID: &str = "store-search";
// Measured on screenshot 11.
const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 756.0;
const SIDEBAR: f32 = 229.0;
const CARD: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const CARD_EDGE: Color = Color::from_rgb8(0x25, 0x24, 0x40);
const FEATURE: Color = Color::from_rgb8(0x1A, 0x16, 0x40);
const FEATURE_EDGE: Color = Color::from_rgb8(0x44, 0x39, 0x77);
const FIELD: Color = Color::from_rgb8(0x1A, 0x19, 0x2D);
const FIELD_EDGE: Color = Color::from_rgb8(0x30, 0x30, 0x42);
const CHOSEN: Color = Color::from_rgb8(0x24, 0x1A, 0x47);
const LINK: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const INSTALLED_FILL: Color = Color::from_rgb8(0x17, 0x21, 0x36);
const INSTALLED_EDGE: Color = Color::from_rgb8(0x2F, 0x6B, 0x4A);
const INSTALLED_INK: Color = Color::from_rgb8(0x86, 0xEF, 0xAC);
const OUTLINE: Color = Color::from_rgb8(0x38, 0x36, 0x52);
const TILES: [Color; 4] = [
    Color::from_rgb8(0x1E, 0x3A, 0x8A),
    Color::from_rgb8(0x4A, 0x1D, 0x5E),
    Color::from_rgb8(0x13, 0x48, 0x48),
    Color::from_rgb8(0x2C, 0x0F, 0x61),
];
const TILE_INK: [Color; 4] = [
    Color::from_rgb8(0x93, 0xC5, 0xFD),
    Color::from_rgb8(0xF0, 0xAB, 0xFC),
    Color::from_rgb8(0x5E, 0xEA, 0xD4),
    Color::from_rgb8(0xC4, 0xB5, 0xFD),
];

fn main() -> iced::Result {
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(Store::new, Store::update, Store::view)
        .title(|_: &Store| "Amity Store".to_owned())
        .subscription(Store::subscription)
        .theme(|_: &Store| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// A page of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Discover,
    Toolchains,
    Shelf(Shelf),
    Models,
    Skills,
    Installed,
    /// What a kit holds, by its index.
    Kit(usize),
}

impl Page {
    const SIDEBAR: [(Page, &'static str); 7] = [
        (Page::Discover, "Discover"),
        (Page::Toolchains, "Toolchains"),
        (Page::Shelf(Shelf::GameDev), "Game dev"),
        (Page::Shelf(Shelf::Design), "Design"),
        (Page::Shelf(Shelf::Mobile), "Mobile"),
        (Page::Models, "Amity models"),
        (Page::Skills, "Amity skills"),
    ];

    fn name(self) -> String {
        match self {
            Page::Installed => "Installed".to_owned(),
            Page::Kit(index) => format!("Kit {index}"),
            other => Page::SIDEBAR
                .iter()
                .find(|(page, _)| *page == other)
                .map(|(_, name)| (*name).to_owned())
                .unwrap_or_default(),
        }
    }
}

/// What a sample of the system brings.
#[derive(Clone, Debug, Default)]
struct Loaded {
    apps: Vec<App>,
    installed: Vec<(String, String)>,
    standings: Vec<Standing>,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Page(Page),
    Search(String),
    SearchSubmit,
    Loaded(Box<Loaded>),
    Refresh,
    Connected(Option<zbus::Connection>),
    Install(String),
    InstallKit(usize),
    Asked(Result<(), String>),
    Remove(String),
    Removed(String, Result<(), String>),
    Toolchain(usize, bool),
    Applied(usize, Result<(), String>),
    Open(String),
    Answered(Result<amityd::Reply, amityd::Error>),
    Dismiss,
}

struct Store {
    page: Page,
    search: String,
    apps: Vec<App>,
    installed: Vec<(String, String)>,
    standings: Vec<Standing>,
    kits: Vec<Kit>,
    /// Toolchains being installed or updated.
    busy: Vec<usize>,
    loading: bool,
    loaded: bool,
    connection: Option<zbus::Connection>,
    amity: Option<amityd::Status>,
    answer: Option<Result<String, String>>,
    asking: bool,
    notice: Option<String>,
}

fn load() -> Task<Message> {
    Task::perform(
        async {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(Loaded {
                    apps: catalog::load_apps(),
                    installed: catalog::installed_apps(),
                    standings: catalog::standings(),
                });
            });
            receiver.await.unwrap_or_default()
        },
        |loaded| Message::Loaded(Box::new(loaded)),
    )
}

impl Store {
    fn new() -> (Store, Task<Message>) {
        let store = Store {
            page: Page::Discover,
            search: String::new(),
            apps: Vec::new(),
            installed: Vec::new(),
            standings: vec![Standing::Unknown; TOOLCHAINS.len()],
            kits: catalog::load_kits(),
            busy: Vec::new(),
            loading: true,
            loaded: false,
            connection: None,
            amity: Some(amityd::provider().status()),
            answer: None,
            asking: false,
            notice: None,
        };
        store.write_state();
        let connect = Task::perform(
            async { zbus::Connection::session().await.ok() },
            Message::Connected,
        );
        (store, Task::batch([load(), connect]))
    }

    fn subscription(&self) -> Subscription<Message> {
        // What the install dialog installed shows here within seconds.
        iced::time::every(Duration::from_secs(4)).map(|_| Message::Refresh)
    }

    fn is_installed(&self, id: &str) -> bool {
        self.installed.iter().any(|(known, _)| known == id)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Page(page) => {
                self.page = page;
                self.search.clear();
                self.answer = None;
                Task::none()
            }
            Message::Search(words) => {
                self.search = words;
                self.answer = None;
                Task::none()
            }
            Message::SearchSubmit => {
                let words = self.search.trim().to_owned();
                if words.is_empty()
                    || self.matches(&words).0.len() + self.matches(&words).1.len() > 0
                    || !words.contains(' ')
                {
                    return Task::none();
                }
                // Nothing has that name, and it describes something: Amity is asked.
                self.asking = true;
                let request = amityd::Request::new(format!("What should I install to build this? {words}"));
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(amityd::provider().ask(&request));
                        });
                        receiver.await.unwrap_or(Err(amityd::Error::Offline))
                    },
                    Message::Answered,
                )
            }
            Message::Answered(result) => {
                self.asking = false;
                self.answer = Some(result.map(|reply| reply.text).map_err(|error| error.to_string()));
                Task::none()
            }
            Message::Dismiss => {
                self.answer = None;
                Task::none()
            }
            Message::Loaded(loaded) => {
                self.loading = false;
                self.loaded = true;
                self.apps = loaded.apps;
                self.installed = loaded.installed;
                // A toolchain being installed keeps its state until it is done.
                for (index, standing) in loaded.standings.into_iter().enumerate() {
                    if !self.busy.contains(&index) {
                        if let Some(known) = self.standings.get_mut(index) {
                            *known = standing;
                        }
                    }
                }
                Task::none()
            }
            Message::Refresh => {
                if self.loading {
                    return Task::none();
                }
                self.loading = true;
                load()
            }
            Message::Connected(connection) => {
                self.connection = connection;
                Task::none()
            }
            Message::Install(id) => self.ask_shell(vec![id]),
            Message::InstallKit(index) => {
                let Some(kit) = self.kits.get(index) else {
                    return Task::none();
                };
                let missing: Vec<String> = kit
                    .apps
                    .iter()
                    .filter(|id| !self.is_installed(id))
                    .cloned()
                    .collect();
                if missing.is_empty() {
                    self.notice = Some(format!("Everything in {} is installed.", kit.name));
                    return Task::none();
                }
                self.ask_shell(missing)
            }
            Message::Asked(result) => {
                if let Err(problem) = result {
                    self.notice = Some(problem);
                }
                Task::none()
            }
            Message::Remove(id) => {
                let name = self
                    .installed
                    .iter()
                    .find(|(known, _)| *known == id)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| id.clone());
                self.notice = Some(format!("Removing {name}…"));
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        let removing = id.clone();
                        std::thread::spawn(move || {
                            let _ = sender.send(catalog::uninstall(&removing));
                        });
                        (id, receiver.await.unwrap_or(Err("It did not finish.".to_owned())))
                    },
                    |(id, result)| Message::Removed(id, result),
                )
            }
            Message::Removed(id, result) => {
                self.notice = Some(match result {
                    Ok(()) => format!("{id} was removed."),
                    Err(problem) => format!("{id} could not be removed: {problem}"),
                });
                self.loading = true;
                load()
            }
            Message::Toolchain(index, update) => {
                let Some(toolchain) = TOOLCHAINS.get(index).copied() else {
                    return Task::none();
                };
                if self.busy.contains(&index) {
                    return Task::none();
                }
                self.busy.push(index);
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(catalog::apply(&toolchain, update));
                        });
                        receiver.await.unwrap_or(Err("It did not finish.".to_owned()))
                    },
                    move |result| Message::Applied(index, result),
                )
            }
            Message::Applied(index, result) => {
                self.busy.retain(|busy| *busy != index);
                let name = TOOLCHAINS[index].name;
                self.notice = Some(match result {
                    Ok(()) => format!("{name} is installed and up to date."),
                    Err(problem) => format!("{name} could not be installed: {problem}"),
                });
                self.loading = true;
                load()
            }
            Message::Open(id) => {
                let result = std::process::Command::new("flatpak")
                    .args(["run", &id])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                if let Err(error) = result {
                    self.notice = Some(format!("{id} could not be started: {error}"));
                }
                Task::none()
            }
        }
    }

    /// Asks the shell to show its install dialog for each application, one after another.
    fn ask_shell(&mut self, ids: Vec<String>) -> Task<Message> {
        let Some(connection) = self.connection.clone() else {
            self.notice =
                Some("Applications are installed through the session, which is not there.".to_owned());
            return Task::none();
        };
        Task::perform(
            async move {
                for id in ids {
                    connection
                        .call_method(
                            Some("org.amityos.Shell"),
                            "/org/amityos/Shell",
                            Some("org.amityos.Shell"),
                            "Install",
                            &(id.as_str(),),
                        )
                        .await
                        .map_err(|error| format!("The shell could not be asked: {error}"))?;
                }
                Ok(())
            },
            Message::Asked,
        )
    }

    /// The applications and toolchains whose names or words have the words searched for.
    fn matches(&self, words: &str) -> (Vec<&App>, Vec<usize>) {
        let words = words.to_lowercase();
        let apps = self
            .apps
            .iter()
            .filter(|app| {
                format!("{} {} {}", app.name, app.summary, app.keywords.join(" "))
                    .to_lowercase()
                    .contains(&words)
            })
            .collect();
        let toolchains = TOOLCHAINS
            .iter()
            .enumerate()
            .filter(|(_, toolchain)| {
                format!("{} {}", toolchain.name, toolchain.holds)
                    .to_lowercase()
                    .contains(&words)
            })
            .map(|(index, _)| index)
            .collect();
        (apps, toolchains)
    }

    fn view(&self) -> Element<'_, Message> {
        let body = row![
            container(self.sidebar())
                .width(SIDEBAR)
                .height(Length::Fill)
                .style(|_| container::Style {
                    border: Border {
                        radius: window::corners(true, false, false, true),
                        ..Border::default()
                    },
                    ..filled(theme::sunken())
                }),
            container(space().width(1).height(Length::Fill))
                .style(|_| filled(Color::from_rgb8(0x19, 0x18, 0x29))),
            container(self.content())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    border: Border {
                        radius: window::corners(false, true, true, false),
                        ..Border::default()
                    },
                    ..filled(theme::surface())
                }),
        ];
        let frame = window::frame(body, Message::Window);
        // The close button stands in the content's corner; the window has no title bar.
        stack![
            frame,
            container(window::controls(window::Controls::CLOSE, Message::Window))
                .width(Length::Fill)
                .padding(Padding {
                    top: 8.0,
                    right: 8.0,
                    ..Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let heading = iced::widget::mouse_area(
            row![
                emblem(23.0),
                label("Amity Store", typography::DISPLAY.size(19.5, 24.0)).color(theme::text())
            ]
            .spacing(11.5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::Window(WindowAction::Move));
        let entry = |page: Page, words: String, badge: Option<usize>| {
            let chosen = self.page == page || matches!((self.page, page), (Page::Kit(_), Page::Discover));
            let mut inside = row![
                label(words, typography::BODY.size(15.0, 20.0)).wrapping(Wrapping::None),
                space().width(Length::Fill)
            ]
            .align_y(Alignment::Center);
            if let Some(count) = badge.filter(|count| *count > 0) {
                inside = inside.push(
                    container(
                        label(count.to_string(), typography::LABEL_STRONG.size(12.5, 16.0))
                            .color(theme::on_accent()),
                    )
                    .width(20)
                    .height(20)
                    .center(20)
                    .style(|_| container::Style {
                        background: Some(Background::Color(theme::accent_color())),
                        border: Border::default().rounded(10),
                        ..container::Style::default()
                    }),
                );
            }
            pressable(inside)
                .width(Length::Fill)
                .height(33)
                .padding(Padding::from([0.0, 10.0]))
                .align_y(iced::alignment::Vertical::Center)
                .on_press(Message::Page(page))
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
        let mut list: Column<'_, Message> = column![
            container(heading).padding(Padding {
                left: 10.5,
                ..Padding::ZERO
            }),
            space().height(22)
        ]
        .spacing(0);
        for (page, words) in Page::SIDEBAR {
            list = list
                .push(entry(page, words.to_owned(), None))
                .push(space().height(5));
        }
        list = list
            .push(space().height(7))
            .push(
                container(
                    container(space().height(1).width(Length::Fill))
                        .style(|_| filled(Color::from_rgb8(0x1C, 0x1B, 0x2C))),
                )
                .padding(Padding {
                    left: 3.0,
                    right: 3.0,
                    ..Padding::ZERO
                }),
            )
            .push(space().height(17))
            .push(entry(
                Page::Installed,
                "Installed".to_owned(),
                Some(self.installed.len()),
            ));
        container(list)
            .padding(Padding {
                top: 19.0,
                right: 13.0,
                bottom: 16.0,
                left: 13.0,
            })
            .into()
    }

    fn content(&self) -> Element<'_, Message> {
        let search = text_input(
            "Search apps and toolchains, or describe what you want to build",
            &self.search,
        )
        .id(SEARCH_ID)
        .on_input(Message::Search)
        .on_submit(Message::SearchSubmit)
        .font(font(typography::BODY))
        .size(15.5)
        .padding(Padding {
            top: 11.5,
            right: 14.0,
            bottom: 10.5,
            left: 0.0,
        })
        .style(|_, _| iced::widget::text_input::Style {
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
            row![icon(Icon::Search, 15.0, theme::muted()), search]
                .spacing(12.5)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(42)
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
        let page: Element<'_, Message> = if !self.search.trim().is_empty() {
            self.results()
        } else {
            match self.page {
                Page::Discover => self.discover(),
                Page::Toolchains => self.toolchains(TOOLCHAINS.len()),
                Page::Shelf(shelf) => self.shelf(shelf),
                Page::Models => column![section("Amity models", None), self.models()]
                    .spacing(14)
                    .into(),
                Page::Skills => column![
                    section("Amity skills", None),
                    empty("Amity Cloud offers no skills yet. They will be listed here when it does.")
                ]
                .spacing(14)
                .into(),
                Page::Installed => self.installed_page(),
                Page::Kit(index) => self.kit_page(index),
            }
        };
        let parts = column![
            container(search).padding(Padding {
                right: 44.0,
                ..Padding::ZERO
            }),
            space().height(24),
            page
        ];
        let page = scrollable(container(parts).padding(Padding {
            top: 24.0,
            right: 32.0,
            bottom: 24.0,
            left: 32.0,
        }))
        .style(amity_ui::scroll::style)
        .height(Length::Fill);
        // What happened stands at the bottom, over the page, without moving it.
        match &self.notice {
            Some(notice) => stack![
                page,
                container(
                    container(label(notice.clone(), typography::BODY.size(14.0, 20.0)).color(theme::text()))
                        .padding(Padding::from([9.0, 16.0]))
                        .style(|_| container::Style {
                            background: Some(Background::Color(CARD)),
                            border: Border {
                                color: FEATURE_EDGE,
                                width: 1.0,
                                radius: 10.0.into()
                            },
                            shadow: iced::Shadow {
                                color: Color {
                                    a: 0.4,
                                    ..Color::BLACK
                                },
                                offset: iced::Vector::new(0.0, 6.0),
                                blur_radius: 18.0
                            },
                            ..container::Style::default()
                        }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    bottom: 18.0,
                    ..Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom),
            ]
            .into(),
            None => page.into(),
        }
    }

    fn discover(&self) -> Element<'_, Message> {
        let mut parts = column![].spacing(0);
        if let Some((index, kit)) = self.kits.iter().enumerate().next() {
            parts = parts.push(self.featured(index, kit)).push(space().height(21));
        }
        parts = parts
            .push(
                row![
                    section("Toolchains", None),
                    space().width(Length::Fill),
                    link("See all", Message::Page(Page::Toolchains))
                ]
                .align_y(Alignment::Center),
            )
            .push(space().height(13))
            .push(self.toolchains(TOOLCHAINS.len()))
            .push(space().height(21))
            .push(
                row![
                    section("Amity models", None),
                    space().width(Length::Fill),
                    link("See all", Message::Page(Page::Models))
                ]
                .align_y(Alignment::Center),
            )
            .push(space().height(14))
            .push(self.models());
        parts.into()
    }

    /// The first kit, with its applications' pictures.
    fn featured<'a>(&'a self, index: usize, kit: &'a Kit) -> Element<'a, Message> {
        let caption = if kit.kind.is_empty() {
            "FEATURED".to_owned()
        } else {
            format!("FEATURED · {}", kit.kind.to_uppercase())
        };
        let missing = kit.apps.iter().filter(|id| !self.is_installed(id)).count();
        let install = if missing == 0 { "Installed" } else { "Install kit" };
        let words = column![
            label(caption, typography::CAPTION.weight(600).size(12.5, 16.0)).color(LINK),
            space().height(8),
            label(kit.name.clone(), typography::DISPLAY.size(28.0, 34.0)).color(theme::text()),
            space().height(6),
            label(kit.description.clone(), typography::BODY.size(16.0, 23.0))
                .color(theme::body())
                .width(500),
            space().height(20),
            row![
                filled_button(install, (missing > 0).then_some(Message::InstallKit(index))),
                outline_button("See what's inside", Message::Page(Page::Kit(index))),
            ]
            .spacing(10),
        ];
        let mut tiles = column![].spacing(10);
        for pair in kit.apps.chunks(2).take(2).enumerate() {
            let mut line = row![].spacing(10);
            for (offset, id) in pair.1.iter().enumerate() {
                line = line.push(self.app_tile(id, pair.0 * 2 + offset, 72.0));
            }
            tiles = tiles.push(line);
        }
        container(row![words, space().width(Length::Fill), tiles].align_y(Alignment::Center))
            .width(Length::Fill)
            .padding(Padding {
                top: 28.5,
                right: 32.0,
                bottom: 28.5,
                left: 32.5,
            })
            .style(|_| container::Style {
                background: Some(Background::Color(FEATURE)),
                border: Border {
                    color: FEATURE_EDGE,
                    width: 1.0,
                    radius: 16.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// An application's picture on a coloured tile: its AppStream icon, or its initials.
    fn app_tile<'a>(&'a self, id: &str, colour: usize, size: f32) -> Element<'a, Message> {
        let app = self.apps.iter().find(|app| app.id == id);
        let inside: Element<'a, Message> = match app.and_then(|app| app.icon.clone()) {
            Some(path) => image(image::Handle::from_path(path))
                .width(size * 0.6)
                .height(size * 0.6)
                .into(),
            None => {
                let name = app.map_or(id.rsplit('.').next().unwrap_or(id), |app| app.name.as_str());
                label(
                    name.chars().take(2).collect::<String>(),
                    typography::LABEL_STRONG.size(size * 0.3, size * 0.4),
                )
                .color(TILE_INK[colour % 4])
                .into()
            }
        };
        container(inside)
            .width(size)
            .height(size)
            .center(size)
            .style(move |_| container::Style {
                background: Some(Background::Color(TILES[colour % 4])),
                border: Border::default().rounded(size / 4.0),
                ..container::Style::default()
            })
            .into()
    }

    fn toolchains(&self, count: usize) -> Element<'_, Message> {
        let mut cards = row![].spacing(13);
        for (index, toolchain) in TOOLCHAINS.iter().enumerate().take(count) {
            cards = cards.push(self.toolchain_card(index, toolchain));
        }
        cards.into()
    }

    fn toolchain_card<'a>(&'a self, index: usize, toolchain: &'a Toolchain) -> Element<'a, Message> {
        let hex = |value: u32| Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8);
        let (ink, tile) = (hex(toolchain.ink), hex(toolchain.tile));
        let badge =
            container(label(toolchain.letters, typography::CODE.weight(700).size(15.5, 20.0)).color(ink))
                .width(40)
                .height(40)
                .center(40)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tile)),
                    border: Border::default().rounded(9),
                    ..container::Style::default()
                });
        let busy = self.busy.contains(&index);
        let action: Element<'a, Message> = match (
            busy,
            self.standings.get(index).copied().unwrap_or(Standing::Unknown),
        ) {
            (true, _) => state_button("Working…", None),
            (_, Standing::Installed) => installed_button(),
            (_, Standing::Outdated) => wide_filled("Update", Some(Message::Toolchain(index, true))),
            (_, Standing::Missing) => wide_outline("Install", Some(Message::Toolchain(index, false))),
            (_, Standing::Unknown) => state_button(
                if self.loaded {
                    "PackageKit is not there"
                } else {
                    "…"
                },
                None,
            ),
        };
        container(column![
            badge,
            space().height(10),
            label(toolchain.name, typography::LABEL_STRONG.size(16.0, 20.0)).color(theme::text()),
            space().height(1),
            label(toolchain.holds, typography::BODY.size(13.5, 18.0))
                .color(theme::muted())
                .wrapping(Wrapping::None),
            space().height(9),
            action,
        ])
        .width(Length::Fill)
        .padding(Padding {
            top: 16.5,
            right: 16.5,
            bottom: 14.0,
            left: 16.5,
        })
        .style(|_| container::Style {
            background: Some(Background::Color(CARD)),
            border: Border {
                color: CARD_EDGE,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        })
        .into()
    }

    /// What answers Amity's requests: Amity Cloud, or its stand-in until it exists.
    fn models(&self) -> Element<'_, Message> {
        let (words, model) = match &self.amity {
            Some(status) => {
                let link = match status.link {
                    amityd::Link::Connected => "connected",
                    amityd::Link::Offline => "offline",
                    amityd::Link::SignedOut => "signed out",
                };
                match status.source {
                    amityd::Source::Cloud => (
                        format!(
                            "{} · cloud · {link} · default",
                            status.model.clone().unwrap_or_else(|| "General".to_owned())
                        ),
                        "Amity".to_owned(),
                    ),
                    amityd::Source::StandIn => (format!("Stand-in · {link} · default"), "Amity".to_owned()),
                }
            }
            None => (String::new(), "Amity".to_owned()),
        };
        let card = container(
            row![
                emblem(32.0),
                column![
                    label(model, typography::LABEL_STRONG.size(16.0, 20.0)).color(theme::text()),
                    label(words, typography::BODY.size(13.5, 18.0)).color(theme::muted())
                ]
                .spacing(4)
            ]
            .spacing(15)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(79)
        .padding(Padding {
            left: 18.0,
            right: 16.0,
            top: 4.0,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(Background::Color(CARD)),
            border: Border {
                color: FEATURE_EDGE,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        });
        row![
            container(card).width(Length::FillPortion(1)),
            space().width(Length::FillPortion(2))
        ]
        .spacing(13)
        .into()
    }

    fn shelf(&self, shelf: Shelf) -> Element<'_, Message> {
        let name = Page::Shelf(shelf).name();
        let key = match shelf {
            Shelf::GameDev => "game-dev",
            Shelf::Design => "design",
            Shelf::Mobile => "mobile",
        };
        let mut parts = column![section(&name, None), space().height(14)];
        for (index, kit) in self.kits.iter().enumerate().filter(|(_, kit)| kit.shelf == key) {
            parts = parts.push(self.featured(index, kit)).push(space().height(24));
        }
        let apps: Vec<&App> = self.apps.iter().filter(|app| shelf.holds(app)).collect();
        if apps.is_empty() {
            parts = parts.push(empty(if self.loaded {
                "No application of the remotes is on this shelf."
            } else {
                "Reading what the remotes offer…"
            }));
        } else {
            parts = parts.push(self.app_list(apps));
        }
        parts.into()
    }

    fn app_list<'a>(&'a self, apps: Vec<&'a App>) -> Element<'a, Message> {
        let mut list = column![].spacing(10);
        for (index, app) in apps.into_iter().enumerate() {
            let action: Element<'a, Message> = if self.is_installed(&app.id) {
                row![
                    compact_button("Open", Some(Message::Open(app.id.clone()))),
                    compact_button("Remove", Some(Message::Remove(app.id.clone())))
                ]
                .spacing(8)
                .into()
            } else {
                compact_button("Install", Some(Message::Install(app.id.clone())))
            };
            let mut words = column![
                label(app.name.clone(), typography::LABEL_STRONG.size(16.0, 20.0)).color(theme::text()),
                label(app.summary.clone(), typography::BODY.size(13.5, 18.0)).color(theme::muted())
            ]
            .spacing(3);
            if let Some(developer) = &app.developer {
                words = words.push(
                    label(
                        format!("by {developer} · {}", app.remote),
                        typography::BODY.size(12.5, 16.0),
                    )
                    .color(theme::muted()),
                );
            }
            list = list.push(
                container(
                    row![
                        self.app_tile(&app.id, index, 48.0),
                        words,
                        space().width(Length::Fill),
                        action
                    ]
                    .spacing(15)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([14.0, 16.0]))
                .style(|_| container::Style {
                    background: Some(Background::Color(CARD)),
                    border: Border {
                        color: CARD_EDGE,
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    ..container::Style::default()
                }),
            );
        }
        list.into()
    }

    fn kit_page(&self, index: usize) -> Element<'_, Message> {
        let Some(kit) = self.kits.get(index) else {
            return empty("That kit is not there.");
        };
        let apps: Vec<&App> = kit
            .apps
            .iter()
            .filter_map(|id| self.apps.iter().find(|app| &app.id == id))
            .collect();
        let unknown: Vec<&String> = kit
            .apps
            .iter()
            .filter(|id| !self.apps.iter().any(|app| &app.id == *id))
            .collect();
        let mut parts = column![
            row![
                link("Discover", Message::Page(Page::Discover)),
                label(format!("/ {}", kit.name), typography::BODY.size(15.0, 20.0)).color(theme::muted())
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            space().height(14),
            label(kit.name.clone(), typography::DISPLAY.size(26.0, 32.0)).color(theme::text()),
            label(kit.description.clone(), typography::BODY.size(15.0, 22.0)).color(theme::body()),
            space().height(16),
            self.app_list(apps),
        ];
        for id in unknown {
            parts = parts.push(space().height(8)).push(
                label(
                    format!("{id} is not offered by the remotes."),
                    typography::BODY.size(14.0, 20.0),
                )
                .color(theme::muted()),
            );
        }
        parts.into()
    }

    fn installed_page(&self) -> Element<'_, Message> {
        let mut parts = column![section("Installed", None), space().height(14)];
        let apps: Vec<App> = self
            .installed
            .iter()
            .map(|(id, name)| {
                self.apps
                    .iter()
                    .find(|app| &app.id == id)
                    .cloned()
                    .unwrap_or_else(|| App {
                        id: id.clone(),
                        name: if name.is_empty() { id.clone() } else { name.clone() },
                        ..App::default()
                    })
            })
            .collect();
        if apps.is_empty() {
            parts = parts.push(empty("No application is installed from the Store."));
        } else {
            let mut list = column![].spacing(10);
            for (index, app) in apps.into_iter().enumerate() {
                let tile = self.app_tile(&app.id, index, 48.0);
                list = list.push(
                    container(
                        row![
                            tile,
                            column![
                                label(app.name.clone(), typography::LABEL_STRONG.size(16.0, 20.0))
                                    .color(theme::text()),
                                label(app.id.clone(), typography::CODE.size(12.5, 18.0))
                                    .color(theme::muted())
                            ]
                            .spacing(3),
                            space().width(Length::Fill),
                            compact_button("Open", Some(Message::Open(app.id.clone()))),
                            compact_button("Remove", Some(Message::Remove(app.id.clone())))
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([14.0, 16.0]))
                    .style(|_| container::Style {
                        background: Some(Background::Color(CARD)),
                        border: Border {
                            color: CARD_EDGE,
                            width: 1.0,
                            radius: 14.0.into(),
                        },
                        ..container::Style::default()
                    }),
                );
            }
            parts = parts.push(list);
        }
        let toolchains: Vec<&str> = TOOLCHAINS
            .iter()
            .zip(&self.standings)
            .filter(|(_, standing)| matches!(standing, Standing::Installed | Standing::Outdated))
            .map(|(toolchain, _)| toolchain.name)
            .collect();
        parts = parts
            .push(space().height(26))
            .push(section("Toolchains", None))
            .push(space().height(10));
        parts = parts.push(
            label(
                if toolchains.is_empty() {
                    "None.".to_owned()
                } else {
                    toolchains.join(", ")
                },
                typography::BODY.size(15.0, 22.0),
            )
            .color(theme::body()),
        );
        parts.into()
    }

    fn results(&self) -> Element<'_, Message> {
        let words = self.search.trim();
        let (apps, toolchains) = self.matches(words);
        let mut parts = column![];
        if !toolchains.is_empty() {
            let mut cards = row![].spacing(13);
            for index in &toolchains {
                cards = cards.push(self.toolchain_card(*index, &TOOLCHAINS[*index]));
            }
            for _ in toolchains.len()..TOOLCHAINS.len() {
                cards = cards.push(space().width(Length::Fill));
            }
            parts = parts
                .push(section("Toolchains", None))
                .push(space().height(14))
                .push(cards)
                .push(space().height(26));
        }
        if !apps.is_empty() {
            parts = parts
                .push(section("Applications", None))
                .push(space().height(14))
                .push(self.app_list(apps));
        }
        if toolchains.is_empty() && self.matches(words).0.is_empty() {
            match (&self.answer, self.asking) {
                (_, true) => {
                    parts = parts.push(
                        label("Amity is thinking…", typography::BODY.size(15.0, 22.0)).color(theme::muted()),
                    )
                }
                (Some(answer), false) => {
                    let (text, ink) = match answer {
                        Ok(text) => (text.clone(), theme::body()),
                        Err(problem) => (problem.clone(), theme::warning()),
                    };
                    parts = parts.push(
                        container(
                            column![
                                row![
                                    emblem(18.0),
                                    label("Amity", typography::LABEL_STRONG.size(15.0, 20.0))
                                        .color(theme::text()),
                                    space().width(Length::Fill),
                                    compact_button("Dismiss", Some(Message::Dismiss))
                                ]
                                .spacing(9)
                                .align_y(Alignment::Center),
                                label(text, typography::BODY.size(15.0, 22.0)).color(ink)
                            ]
                            .spacing(10),
                        )
                        .width(Length::Fill)
                        .padding(18)
                        .style(|_| container::Style {
                            background: Some(Background::Color(FEATURE)),
                            border: Border {
                                color: FEATURE_EDGE,
                                width: 1.0,
                                radius: 14.0.into(),
                            },
                            ..container::Style::default()
                        }),
                    );
                }
                (None, false) => {
                    let hint = if words.contains(' ') {
                        "Nothing has that name. Press Enter to ask Amity what to install for it."
                    } else {
                        "Nothing has that name."
                    };
                    parts = parts.push(empty(hint));
                }
            }
        }
        parts.into()
    }

    /// For the tests: what the Store shows, written to the file `AMITY_STORE_STATE_FILE`
    /// names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_STORE_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "page": self.page.name(),
            "loaded": self.loaded,
            "apps": self.apps.iter().map(|app| app.id.clone()).collect::<Vec<_>>(),
            "installed": self.installed.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
            "kits": self.kits.iter().map(|kit| kit.name.clone()).collect::<Vec<_>>(),
            "toolchains": TOOLCHAINS.iter().zip(&self.standings).map(|(toolchain, standing)| (toolchain.name, format!("{standing:?}"))).collect::<Vec<_>>(),
            "busy": self.busy,
            "search": self.search,
            "results": (!self.search.trim().is_empty()).then(|| {
                let (apps, toolchains) = self.matches(self.search.trim());
                (apps.iter().map(|app| app.id.clone()).collect::<Vec<_>>(), toolchains.iter().map(|index| TOOLCHAINS[*index].name).collect::<Vec<_>>())
            }),
            "shelf": match self.page { Page::Shelf(shelf) => self.apps.iter().filter(|app| shelf.holds(app)).map(|app| app.id.clone()).collect::<Vec<_>>(), _ => Vec::new() },
            "answer": self.answer.as_ref().map(|answer| answer.clone().unwrap_or_else(|problem| problem)),
            "notice": self.notice,
            "connected": self.connection.is_some(),
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

fn section<'a>(words: &str, _more: Option<Message>) -> Element<'a, Message> {
    label(words.to_owned(), typography::LABEL_STRONG.size(18.0, 24.0))
        .color(theme::text())
        .into()
}

fn empty<'a>(words: &str) -> Element<'a, Message> {
    label(words.to_owned(), typography::BODY.size(15.0, 22.0))
        .color(theme::muted())
        .into()
}

fn link<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    let words: iced::widget::text::Rich<'a, (), Message> =
        iced::widget::rich_text![iced::widget::span(words).underline(true).color(LINK)];
    pressable(words.size(15.0).font(font(typography::BODY)))
        .on_press(press)
        .style(|_| Appearance::clear(4.0))
        .into()
}

fn filled_button<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(label(words, typography::LABEL_STRONG.size(15.5, 20.0)).color(theme::on_accent()))
        .height(40)
        .padding(Padding::from([0.0, 17.0]))
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let mut look = Appearance::filled(
                if status.hovered && enabled {
                    theme::accent_mid()
                } else {
                    theme::accent_action()
                },
                10.0,
            );
            if !enabled {
                look.opacity = 0.55;
            }
            look
        })
        .into()
}

fn outline_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.5, 20.0)).color(theme::text()))
        .height(40)
        .padding(Padding::from([0.0, 19.0]))
        .center()
        .on_press(press)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: OUTLINE,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Appearance::clear(10.0)
        })
        .into()
}

fn wide_filled<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.0, 20.0)).color(theme::on_accent()))
        .width(Length::Fill)
        .height(36)
        .center()
        .on_press_maybe(press)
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

fn wide_outline<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.0, 20.0)).color(theme::text()))
        .width(Length::Fill)
        .height(36)
        .center()
        .on_press_maybe(press)
        .style(|status| Appearance {
            background: Some(Background::Color(if status.hovered {
                theme::hover_fill()
            } else {
                Color::from_rgb8(0x0E, 0x0D, 0x22)
            })),
            border: Border {
                color: OUTLINE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Appearance::clear(9.0)
        })
        .into()
}

fn installed_button<'a>() -> Element<'a, Message> {
    container(label("Installed", typography::BODY.weight(500).size(15.0, 20.0)).color(INSTALLED_INK))
        .width(Length::Fill)
        .height(36)
        .center_x(Length::Fill)
        .center_y(36)
        .style(|_| container::Style {
            background: Some(Background::Color(INSTALLED_FILL)),
            border: Border {
                color: INSTALLED_EDGE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn state_button<'a>(words: &'static str, _press: Option<Message>) -> Element<'a, Message> {
    container(label(words, typography::BODY.size(14.0, 20.0)).color(theme::muted()))
        .width(Length::Fill)
        .height(36)
        .center_x(Length::Fill)
        .center_y(36)
        .style(|_| container::Style {
            border: Border {
                color: OUTLINE,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn compact_button<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(14.5, 20.0)).color(theme::text()))
        .height(32)
        .padding(Padding::from([0.0, 16.0]))
        .center()
        .on_press_maybe(press)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: OUTLINE,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Appearance::clear(8.0)
        })
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}
