//! AmityOS Settings (design screenshots 07 and 28 to 38).
//!
//! One window: a sidebar with the pages, and the chosen page. Each page is a module in
//! `pages` with its own model. `--page NAME` opens a page.

mod connection;
mod developer;
mod pages;
mod privacy;
mod sound;
mod system;
mod updates;

use amity_ui::{
    icon::{art, emblem, icon, Art, Icon},
    rows::{search_field, sidebar_row},
    text::tracked,
    theme,
    tokens::{metric, typography},
    window::{self, Controls, WindowAction},
};
use iced::{
    widget::{column, container, row, space, Column},
    Background, Border, Element, Length, Padding, Task,
};

use pages::Page;

fn main() -> iced::Result {
    let arguments: Vec<String> = std::env::args().collect();
    let page = arguments
        .iter()
        .position(|argument| argument == "--page")
        .and_then(|at| arguments.get(at + 1))
        .and_then(|name| Page::from_name(name))
        .unwrap_or(Page::Amity);
    // The overview's "New" opens the editor of a new workspace.
    let new_workspace = arguments.iter().any(|argument| argument == "--new-workspace");

    let mut application = iced::application(
        move || {
            let (mut settings, task) = Settings::new(page);
            if new_workspace && page == Page::Desktops {
                let _ = settings.desktops.update(pages::desktops::Message::New);
            }
            (settings, task)
        },
        Settings::update,
        Settings::view,
    )
    .title("Settings")
    .subscription(Settings::subscription)
    .theme(|_: &Settings| iced::Theme::Dark)
    .style(|_, _| window::style())
    .default_font(amity_ui::text::font(typography::BODY))
    .window({
        let mut settings = window::settings(1200.0, 756.0);
        // The id its desktop entry names (org.amityos.Settings.desktop).
        settings.platform_specific.application_id = "org.amityos.Settings".to_owned();
        settings
    });
    for font in amity_ui::FONTS {
        application = application.font(font);
    }
    application.run()
}

/// Names a file that Settings writes what it shows to (tests only).
const STATE_FILE_ENV: &str = "AMITY_SETTINGS_STATE_FILE";

#[derive(Clone, Debug)]
pub enum Message {
    Window(WindowAction),
    Go(Page),
    Search(String),
    Amity(pages::amity::Message),
    Appearance(pages::appearance::Message),
    About(pages::about::Message),
    Storage(pages::storage::Message),
    Developer(pages::developer::Message),
    Network(pages::network::Message),
    Sound(pages::sound::Message),
    Displays(pages::displays::Message),
    Privacy(pages::privacy::Message),
    Updates(pages::updates::Message),
    Desktops(pages::desktops::Message),
    Keyboard(pages::keyboard::Message),
}

struct Settings {
    page: Page,
    search: String,
    amity: pages::amity::Model,
    appearance: pages::appearance::Model,
    about: pages::about::Model,
    storage: pages::storage::Model,
    developer: pages::developer::Model,
    network: pages::network::Model,
    sound: pages::sound::Model,
    displays: pages::displays::Model,
    privacy: pages::privacy::Model,
    updates: pages::updates::Model,
    desktops: pages::desktops::Model,
    keyboard: pages::keyboard::Model,
}

/// What the window tells the Keyboard page while that waits for the new keys of a
/// shortcut: every key press, taken by a widget or not, and the loss of the keyboard.
fn recorded(event: iced::Event, _status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    use pages::keyboard::Message as Keyboard;
    match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
            ..
        }) => Some(Message::Keyboard(Keyboard::Key(pages::keyboard::Pressed {
            key,
            typed: modified_key,
            place: physical_key,
            number_pad: location == iced::keyboard::Location::Numpad,
            modifiers,
        }))),
        iced::Event::Window(iced::window::Event::Unfocused) => {
            Some(Message::Keyboard(Keyboard::StopRecording))
        }
        _ => None,
    }
}

impl Settings {
    fn new(page: Page) -> (Self, Task<Message>) {
        let mut settings = Settings {
            page,
            search: String::new(),
            amity: pages::amity::Model::load(),
            appearance: pages::appearance::Model::load(),
            about: pages::about::Model::load(),
            storage: pages::storage::Model::load(),
            developer: pages::developer::Model::load(),
            network: pages::network::Model::load(),
            sound: pages::sound::Model::load(),
            displays: pages::displays::Model::load(),
            privacy: pages::privacy::Model::load(),
            updates: pages::updates::Model::load(),
            desktops: pages::desktops::Model::load(),
            keyboard: pages::keyboard::Model::load(),
        };
        let entered = settings.entered(page);
        settings.write_state();
        (settings, entered)
    }

    /// For the tests that press and type at Settings: what the window shows of itself is
    /// written to the file `AMITY_SETTINGS_STATE_FILE` names, after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os(STATE_FILE_ENV).filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "page": self.page.name(),
            "keyboard": self.keyboard.state(),
            "network": (self.page == Page::Network).then(|| self.network.state()),
            "sound": (self.page == Page::Sound).then(|| self.sound.state()),
            "displays": (self.page == Page::Displays).then(|| self.displays.state()),
            "privacy": (self.page == Page::Privacy).then(|| self.privacy.state()),
            "updates": (self.page == Page::Updates).then(|| self.updates.state()),
            "desktops": (self.page == Page::Desktops).then(|| self.desktops.state()),
        });
        // In one step, so that a reader never sees half of it.
        let path = std::path::PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        self.write_state();
        task
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        if self.page == Page::Keyboard && self.keyboard.is_recording() {
            iced::event::listen_with(recorded)
        } else if self.page == Page::Network {
            // What the network page shows is read again every three seconds.
            iced::time::every(std::time::Duration::from_secs(3))
                .map(|_| Message::Network(pages::network::Message::Tick))
        } else if self.page == Page::Desktops {
            // The shell writes the workspaces when the user switches.
            iced::time::every(std::time::Duration::from_secs(2))
                .map(|_| Message::Desktops(pages::desktops::Message::Tick))
        } else if self.page == Page::Displays {
            // What the compositor says of the displays is read every second.
            iced::time::every(std::time::Duration::from_secs(1))
                .map(|_| Message::Displays(pages::displays::Message::Tick))
        } else if self.page == Page::Sound {
            // The sound server is read every three seconds; the meters move ten times a
            // second.
            iced::Subscription::batch([
                iced::time::every(std::time::Duration::from_secs(3))
                    .map(|_| Message::Sound(pages::sound::Message::Tick)),
                iced::time::every(std::time::Duration::from_millis(100))
                    .map(|_| Message::Sound(pages::sound::Message::Level)),
            ])
        } else {
            iced::Subscription::none()
        }
    }

    /// What a page does when it comes into view.
    fn entered(&mut self, page: Page) -> Task<Message> {
        match page {
            Page::Storage => self.storage.shown().map(Message::Storage),
            Page::Developer => self.developer.shown().map(Message::Developer),
            Page::Network => self.network.shown().map(Message::Network),
            Page::Sound => self.sound.shown().map(Message::Sound),
            Page::Displays => self.displays.shown().map(Message::Displays),
            Page::Privacy => self.privacy.shown().map(Message::Privacy),
            Page::Updates => self.updates.shown().map(Message::Updates),
            Page::Desktops => self.desktops.shown().map(Message::Desktops),
            // Another page may have changed Amity's settings since this one was made.
            Page::Amity => {
                self.amity = pages::amity::Model::load();
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => {
                // A shortcut that waits for keys waits no more when the window goes: the
                // system's shortcuts are on again at once, not when the wait runs out.
                if matches!(action, WindowAction::Close) {
                    let _ = self.keyboard.update(pages::keyboard::Message::StopRecording);
                }
                return window::perform(action);
            }
            Message::Go(page) => {
                // A shortcut that waited for keys on the page that is left waits no more.
                let left = if self.page == Page::Keyboard && page != Page::Keyboard {
                    self.keyboard
                        .update(pages::keyboard::Message::StopRecording)
                        .map(Message::Keyboard)
                } else {
                    Task::none()
                };
                // The sound page's meters stop when it is left.
                if self.page == Page::Sound && page != Page::Sound {
                    self.sound.hidden();
                }
                self.page = page;
                return Task::batch([left, self.entered(page)]);
            }
            Message::Search(text) => self.search = text,
            Message::Amity(message) => self.amity.update(message),
            Message::Appearance(message) => self.appearance.update(message),
            Message::About(message) => return self.about.update(message).map(Message::About),
            Message::Storage(message) => return self.storage.update(message).map(Message::Storage),
            Message::Developer(message) => return self.developer.update(message).map(Message::Developer),
            Message::Network(message) => return self.network.update(message).map(Message::Network),
            Message::Sound(message) => return self.sound.update(message).map(Message::Sound),
            Message::Displays(message) => return self.displays.update(message).map(Message::Displays),
            Message::Privacy(message) => return self.privacy.update(message).map(Message::Privacy),
            Message::Updates(message) => return self.updates.update(message).map(Message::Updates),
            Message::Desktops(message) => return self.desktops.update(message).map(Message::Desktops),
            Message::Keyboard(message) => return self.keyboard.update(message).map(Message::Keyboard),
        }
        Task::none()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let query = self.search.trim().to_lowercase();
        let mut rows: Column<'_, Message> = column![].spacing(2);
        for page in Page::ALL {
            if !query.is_empty() && !page.title().to_lowercase().contains(&query) {
                continue;
            }
            let symbol: Element<'_, Message> = match page.icon() {
                Some(symbol) => icon(symbol, 16.0, theme::accent_soft()).into(),
                None => emblem(17.0).into(),
            };
            rows =
                rows.push(sidebar_row(symbol, page.title(), page == self.page).on_press(Message::Go(page)));
        }
        container(
            column![
                search_field("Search settings", &self.search, Message::Search),
                space().height(12),
                rows,
            ]
            .padding(Padding {
                top: 16.0,
                right: 12.0,
                bottom: 12.0,
                left: 12.0,
            }),
        )
        .width(metric::SIDEBAR_WIDTH - 1.0)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(theme::sunken())),
            border: Border {
                radius: window::bottom_left_radius(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let title = window::title_bar(
            Some(art(Art::SettingsMark, 14.0).into()),
            "Settings",
            None,
            Controls::ALL,
            Message::Window,
        );
        let page: Element<'_, Message> = match self.page {
            Page::Amity => pages::amity::view(&self.amity).map(Message::Amity),
            Page::Appearance => pages::appearance::view(&self.appearance).map(Message::Appearance),
            Page::About => pages::about::view(&self.about).map(Message::About),
            Page::Storage => pages::storage::view(&self.storage).map(Message::Storage),
            Page::Developer => pages::developer::view(&self.developer).map(Message::Developer),
            Page::Network => pages::network::view(&self.network).map(Message::Network),
            Page::Sound => pages::sound::view(&self.sound).map(Message::Sound),
            Page::Displays => pages::displays::view(&self.displays).map(Message::Displays),
            Page::Privacy => pages::privacy::view(&self.privacy).map(Message::Privacy),
            Page::Updates => pages::updates::view(&self.updates).map(Message::Updates),
            Page::Desktops => pages::desktops::view(&self.desktops).map(Message::Desktops),
            Page::Keyboard => pages::keyboard::view(&self.keyboard).map(Message::Keyboard),
        };
        // 18 below a page's last card: with that the Keyboard page ends at the window's
        // lower edge, as in its reference (33). A longer page scrolls; nothing is drawn at
        // the window's edge until the pointer is over the page (`amity_ui::scroll`).
        let content = amity_ui::scroll::scroll(container(page).width(Length::Fill).padding(Padding {
            top: 32.0,
            right: 40.0,
            bottom: 18.0,
            left: 40.0,
        }))
        .height(Length::Fill);
        // 1 px between the sidebar and the page.
        let divider = container(space())
            .width(1)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(theme::separator())),
                ..container::Style::default()
            });
        window::frame(
            column![title, row![self.sidebar(), divider, content].height(Length::Fill)],
            Message::Window,
        )
    }
}

/// The title of a page: Space Grotesk 28.
pub fn page_title<'a, Message: 'a>(title: &str) -> Element<'a, Message> {
    tracked(title, typography::PAGE_TITLE).color(theme::text()).into()
}

impl Page {
    fn icon(self) -> Option<Icon> {
        Some(match self {
            Page::Amity => return None,
            Page::Appearance => Icon::Contrast,
            Page::Desktops => Icon::GridRound,
            Page::Displays => Icon::Monitor,
            Page::Network => Icon::Wifi,
            Page::Sound => Icon::Volume,
            Page::Keyboard => Icon::Keyboard,
            Page::Privacy => Icon::Shield,
            Page::Storage => Icon::Database,
            Page::Developer => Icon::Code,
            Page::Updates => Icon::RotateCw,
            Page::About => Icon::Info,
        })
    }
}
