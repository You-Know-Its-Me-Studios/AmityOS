//! AmityOS Settings (design screenshots 07 and 28 to 38).
//!
//! One window: a sidebar with the pages, and the chosen page. Each page is a module in
//! `pages` with its own model. `--page NAME` opens a page; `AMITY_FIXTURE=NN` shows the
//! content of design reference NN instead of the system's state (verification only).

mod developer;
mod pages;
mod system;

use amity_ui::{
    icon::{art, emblem, icon, Art, Icon},
    rows::{search_field, sidebar_row},
    text::tracked,
    theme,
    tokens::{metric, typography},
    window::{self, Controls, WindowAction},
};
use iced::{
    widget::{column, container, row, scrollable, space, Column},
    Background, Border, Element, Length, Padding, Task,
};

use pages::Page;

fn main() -> iced::Result {
    let arguments: Vec<String> = std::env::args().collect();
    let fixture = std::env::var("AMITY_FIXTURE").ok();
    let page = arguments
        .iter()
        .position(|argument| argument == "--page")
        .and_then(|at| arguments.get(at + 1))
        .and_then(|name| Page::from_name(name))
        .or_else(|| fixture.as_deref().and_then(Page::of_reference))
        .unwrap_or(Page::Amity);

    let mut application = iced::application(
        move || Settings::new(page, fixture.as_deref()),
        Settings::update,
        Settings::view,
    )
    .title("Settings")
    .theme(|_: &Settings| iced::Theme::Dark)
    .style(|_, _| window::style())
    .default_font(amity_ui::text::font(typography::BODY))
    .window(window::settings(1200.0, 756.0));
    for font in amity_ui::FONTS {
        application = application.font(font);
    }
    application.run()
}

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
}

struct Settings {
    page: Page,
    search: String,
    amity: pages::amity::Model,
    appearance: pages::appearance::Model,
    about: pages::about::Model,
    storage: pages::storage::Model,
    developer: pages::developer::Model,
}

impl Settings {
    fn new(page: Page, fixture: Option<&str>) -> (Self, Task<Message>) {
        let mut settings = Settings {
            page,
            search: String::new(),
            amity: pages::amity::Model::load(fixture),
            appearance: pages::appearance::Model::load(fixture),
            about: pages::about::Model::load(fixture),
            storage: pages::storage::Model::load(fixture),
            developer: pages::developer::Model::load(fixture),
        };
        let entered = settings.entered(page);
        (settings, entered)
    }

    /// What a page does when it comes into view.
    fn entered(&mut self, page: Page) -> Task<Message> {
        match page {
            Page::Storage => self.storage.shown().map(Message::Storage),
            Page::Developer => self.developer.shown().map(Message::Developer),
            _ => Task::none(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => return window::perform(action),
            Message::Go(page) => {
                self.page = page;
                return self.entered(page);
            }
            Message::Search(text) => self.search = text,
            Message::Amity(message) => self.amity.update(message),
            Message::Appearance(message) => self.appearance.update(message),
            Message::About(message) => return self.about.update(message).map(Message::About),
            Message::Storage(message) => return self.storage.update(message).map(Message::Storage),
            Message::Developer(message) => return self.developer.update(message).map(Message::Developer),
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
            other => pages::placeholder(other),
        };
        let content = scrollable(container(page).width(Length::Fill).padding(Padding {
            top: 32.0,
            right: 40.0,
            bottom: 28.0,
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
