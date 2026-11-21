//! The pages of Settings.

pub mod about;
pub mod amity;
pub mod appearance;
pub mod developer;
pub mod storage;

use amity_ui::{
    controls::{button_appearance, ButtonKind},
    pressable::{pressable, Pressable},
    text::label,
    theme,
    tokens::{radius, typography},
};
use iced::{
    widget::{column, space},
    Element, Padding, Task,
};

/// Runs `work` on a thread of its own and delivers what it returns. A worker that dies
/// delivers the default.
pub fn on_worker<T, Message>(
    work: impl FnOnce() -> T + Send + 'static,
    done: fn(T) -> Message,
) -> Task<Message>
where
    T: Default + Send + 'static,
    Message: Send + 'static,
{
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(work());
            });
            receiver.await.unwrap_or_default()
        },
        done,
    )
}

/// An outlined button as the Settings pages draw it: a label of regular weight and a
/// height that includes the border. Buttons of 36 and more have the radius of controls,
/// smaller ones the small radius; those below 32 have a smaller label.
pub fn outlined<'a, Message: Clone + 'a>(text: impl Into<String>, height: f32) -> Pressable<'a, Message> {
    // The smallest ones, inside rows of a list, have a smaller label too.
    let (corner, padding, size) = if height >= 36.0 {
        (radius::CONTROL, 15.4, 13.0)
    } else if height >= 32.0 {
        (radius::SMALL, 12.8, 13.0)
    } else {
        (radius::SMALL, 10.9, 12.0)
    };
    pressable(label(text, typography::BUTTON.weight(400).size(size, 18.0)))
        .height(height)
        .padding(Padding::from([0.0, padding]))
        .center()
        .style(move |status| button_appearance(ButtonKind::Secondary, corner, status))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Amity,
    Appearance,
    Desktops,
    Displays,
    Network,
    Sound,
    Keyboard,
    Privacy,
    Storage,
    Developer,
    Updates,
    About,
}

impl Page {
    /// In sidebar order (design screenshot 07).
    pub const ALL: [Page; 12] = [
        Page::Amity,
        Page::Appearance,
        Page::Desktops,
        Page::Displays,
        Page::Network,
        Page::Sound,
        Page::Keyboard,
        Page::Privacy,
        Page::Storage,
        Page::Developer,
        Page::Updates,
        Page::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Amity => "Amity",
            Page::Appearance => "Appearance",
            Page::Desktops => "Desktops & workspaces",
            Page::Displays => "Displays",
            Page::Network => "Network & Wi-Fi",
            Page::Sound => "Sound",
            Page::Keyboard => "Keyboard & shortcuts",
            Page::Privacy => "Privacy & permissions",
            Page::Storage => "Storage",
            Page::Developer => "Developer",
            Page::Updates => "Updates",
            Page::About => "About AmityOS",
        }
    }

    /// The name used on the command line: `--page displays`.
    pub fn name(self) -> &'static str {
        match self {
            Page::Amity => "amity",
            Page::Appearance => "appearance",
            Page::Desktops => "desktops",
            Page::Displays => "displays",
            Page::Network => "network",
            Page::Sound => "sound",
            Page::Keyboard => "keyboard",
            Page::Privacy => "privacy",
            Page::Storage => "storage",
            Page::Developer => "developer",
            Page::Updates => "updates",
            Page::About => "about",
        }
    }

    pub fn from_name(name: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.name() == name)
    }

    /// The page a design reference shows, by the reference's number.
    pub fn of_reference(number: &str) -> Option<Page> {
        Some(match number {
            "07" => Page::Amity,
            "28" => Page::Appearance,
            "29" => Page::Desktops,
            "30" => Page::Displays,
            "31" => Page::Network,
            "32" => Page::Sound,
            "33" => Page::Keyboard,
            "34" => Page::Privacy,
            "35" => Page::Storage,
            "36" => Page::Developer,
            "37" => Page::Updates,
            "38" => Page::About,
            _ => return None,
        })
    }
}

/// A page that is not built yet: its title only.
pub fn placeholder<'a, Message: 'a>(page: Page) -> Element<'a, Message> {
    column![
        crate::page_title(page.title()),
        space().height(24),
        label("This page is being built.", typography::BODY).color(theme::muted()),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_found_by_name_and_by_reference() {
        for page in Page::ALL {
            assert_eq!(Page::from_name(page.name()), Some(page));
        }
        assert_eq!(Page::from_name("nope"), None);
        assert_eq!(Page::of_reference("07"), Some(Page::Amity));
        assert_eq!(Page::of_reference("38"), Some(Page::About));
        assert_eq!(Page::of_reference("01"), None);
    }
}
