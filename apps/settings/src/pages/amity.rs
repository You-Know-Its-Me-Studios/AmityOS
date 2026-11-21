//! Settings > Amity (design screenshot 07): the assistant's account, what it may do
//! without asking, and its memory.

use amity_ui::{
    controls::{button, dot, switch, ButtonKind, ButtonSize},
    icon::emblem,
    rows::{dropdown, section, setting},
    surfaces::{card, rows},
    text::label,
    theme,
    tokens::typography,
};
use iced::{
    widget::{column, container, row, space},
    Alignment, Element, Length, Padding,
};

use amity_config::{Allowance, Settings as _};

use super::CloudState;

#[derive(Clone, Debug)]
pub struct Model {
    pub cloud: CloudState,
    pub model_name: String,
    pub user: String,
    pub response_time: String,
    pub usage: String,
    pub files: Allowance,
    pub commands: Allowance,
    pub packages: Allowance,
    pub control_windows: bool,
    pub remember_context: bool,
    pub clipboard_and_screen: bool,
    /// Why the last change was not stored.
    pub problem: Option<String>,
    /// Whether changes are stored: not in a design fixture.
    live: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    ChangeModel,
    Files(Allowance),
    Commands(Allowance),
    Packages(Allowance),
    ControlWindows,
    RememberContext,
    ClipboardAndScreen,
}

impl Model {
    /// The page's state: of design reference 07 for the verification, otherwise what
    /// is known without the Amity service, which does not exist yet.
    pub fn load(fixture: Option<&str>) -> Model {
        if fixture == Some("07") {
            return Model {
                cloud: CloudState::Connected,
                model_name: "[MODEL NAME]".into(),
                user: "Amity User".into(),
                response_time: "120 ms".into(),
                usage: "[USAGE]".into(),
                files: Allowance::Allowed,
                commands: Allowance::Ask,
                packages: Allowance::Ask,
                control_windows: true,
                remember_context: true,
                clipboard_and_screen: false,
                problem: None,
                live: false,
            };
        }
        let stored = amity_config::Amity::load();
        // Amity Cloud does not exist yet: what answers is its stand-in, which has no
        // model, no accounts and no usage to report.
        let status = amityd::provider().status();
        Model {
            cloud: CloudState::of(&status),
            model_name: status.model.unwrap_or_else(|| "none".into()),
            user: status
                .account
                .map(|account| account.user)
                .unwrap_or_else(|| "not signed in".into()),
            response_time: status
                .response_time
                .map(|time| format!("{} ms", time.as_millis()))
                .unwrap_or_else(|| "–".into()),
            usage: status.usage.unwrap_or_else(|| "–".into()),
            files: stored.files,
            commands: stored.commands,
            packages: stored.packages,
            control_windows: stored.control_windows,
            remember_context: stored.remember_context,
            clipboard_and_screen: stored.clipboard_and_screen,
            problem: None,
            live: true,
        }
    }

    /// The page's values as they are stored.
    fn stored(&self) -> amity_config::Amity {
        amity_config::Amity {
            files: self.files,
            commands: self.commands,
            packages: self.packages,
            control_windows: self.control_windows,
            remember_context: self.remember_context,
            clipboard_and_screen: self.clipboard_and_screen,
        }
    }

    pub fn update(&mut self, message: Message) {
        let before = self.stored();
        match message {
            Message::ChangeModel => {}
            Message::Files(allowance) => self.files = allowance,
            Message::Commands(allowance) => self.commands = allowance,
            Message::Packages(allowance) => self.packages = allowance,
            Message::ControlWindows => self.control_windows = !self.control_windows,
            Message::RememberContext => self.remember_context = !self.remember_context,
            Message::ClipboardAndScreen => self.clipboard_and_screen = !self.clipboard_and_screen,
        }
        if self.live {
            let stored = self.stored().save();
            self.settle(before, stored);
        }
    }

    /// After a change was written, or was not: the page shows what is stored. A change
    /// that could not be stored is taken back and said, as these are permissions.
    fn settle(&mut self, before: amity_config::Amity, stored: std::io::Result<()>) {
        match stored {
            Ok(()) => self.problem = None,
            Err(error) => {
                self.files = before.files;
                self.commands = before.commands;
                self.packages = before.packages;
                self.control_windows = before.control_windows;
                self.remember_context = before.remember_context;
                self.clipboard_and_screen = before.clipboard_and_screen;
                self.problem = Some(format!("The setting was not saved: {error}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_that_was_not_stored_is_taken_back_and_said() {
        // The fixture's values, with nothing written anywhere.
        let mut page = Model::load(Some("07"));
        let before = page.stored();
        page.clipboard_and_screen = true;
        page.files = Allowance::Never;
        page.settle(before, Err(std::io::Error::other("read-only")));
        assert!(!page.clipboard_and_screen);
        assert_eq!(page.files, Allowance::Allowed);
        assert_eq!(
            page.problem.as_deref(),
            Some("The setting was not saved: read-only")
        );

        // A later change that is stored clears what was said.
        let before = page.stored();
        page.clipboard_and_screen = true;
        page.settle(before, Ok(()));
        assert!(page.clipboard_and_screen && page.problem.is_none());
    }
}

fn figure<'a>(caption: &str, value: &str) -> Element<'a, Message> {
    column![
        label(caption, typography::CAPTION.weight(400).size(12.0, 16.0)).color(theme::muted()),
        space().height(2),
        label(value, typography::LABEL_STRONG.size(16.0, 20.0)).color(theme::text()),
    ]
    .into()
}

fn account<'a>(model: &Model) -> Element<'a, Message> {
    let (state_color, state_text) = model.cloud.colors();
    let state = model.cloud.label();
    let heading = row![
        label("Amity Cloud", typography::SUBHEADING)
            .color(theme::text())
            .nudge(-1.5),
        space().width(11),
        dot(state_color, 7.0),
        space().width(6),
        label(state, typography::CAPTION).color(state_text),
    ]
    .align_y(Alignment::Center);
    let detail = label(
        match model.cloud {
            CloudState::Connected => format!(
                "Default model: {} · signed in as {}",
                model.model_name, model.user
            ),
            other => other.explanation().to_owned(),
        },
        typography::CODE.size(13.0, 17.0),
    )
    .color(theme::muted())
    .width(360);
    card(
        row![
            emblem(50.0),
            space().width(24),
            column![heading, space().height(2), detail],
            space().width(Length::Fill),
            figure("Response time", &model.response_time),
            space().width(28),
            figure("Usage this month", &model.usage),
            space().width(28.2),
            button("Change model", ButtonKind::Secondary, ButtonSize::Default).on_press(Message::ChangeModel),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(101)
    .padding(Padding {
        left: 23.0,
        right: 21.0,
        ..Padding::ZERO
    })
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let allowance =
        |value: Allowance, message: fn(Allowance) -> Message| dropdown(&Allowance::ALL, Some(value), message);
    let may_do = card(rows([
        setting(
            "Read and edit files",
            Some("Only inside the active workspace folder"),
            allowance(model.files, Message::Files),
        )
        .into(),
        setting(
            "Run terminal commands",
            Some("Tests and builds are allowed; everything else asks"),
            allowance(model.commands, Message::Commands),
        )
        .into(),
        setting(
            "Install packages",
            Some("npm, cargo, pip and system packages"),
            allowance(model.packages, Message::Packages),
        )
        .into(),
        setting(
            "Control windows and apps",
            Some("Open, arrange and close windows for you"),
            switch(model.control_windows).on_press(Message::ControlWindows),
        )
        .into(),
    ]))
    .width(Length::Fill);
    let memory = card(rows([
        setting(
            "Remember project context",
            Some("Amity keeps notes about each workspace between sessions"),
            switch(model.remember_context).on_press(Message::RememberContext),
        )
        .into(),
        setting(
            "Use clipboard and screen",
            Some("Lets Amity see what you copy or point at"),
            switch(model.clipboard_and_screen).on_press(Message::ClipboardAndScreen),
        )
        .into(),
    ]))
    .width(Length::Fill);

    let mut page = column![
        container(crate::page_title("Amity")).height(36),
        space().height(24),
        account(model),
        space().height(24.2),
        container(section("What Amity may do without asking")).height(16),
        space().height(9.8),
        may_do,
        space().height(24.2),
        container(section("Memory")).height(16),
        space().height(9.8),
        memory,
    ];
    // These are permissions: a change that was not stored must not look as if it was.
    if let Some(problem) = &model.problem {
        page = page
            .push(space().height(12))
            .push(label(problem.clone(), typography::SMALL).color(theme::danger()));
    }
    page.into()
}
