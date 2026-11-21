//! Settings > Developer (design screenshot 36): the tool chains, the Git identity, the
//! shell and environment of terminals, and the SSH key.

use std::{path::PathBuf, time::Duration};

use amity_config::Settings as _;
use amity_ui::{
    controls::switch,
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, row_text, section, DropdownLook},
    surfaces::{card, panel, rows, separator},
    text::{font, label, shifted, tracked},
    theme,
    tokens::{radius, text as ink, typography, TypeStyle},
};
use iced::{
    alignment::{Horizontal, Vertical},
    widget::{column, container, pin, row, space, text::Wrapping, text_input, TextInput},
    Alignment, Background, Border, Color, Element, Length, Padding, Task,
};

use super::on_worker;
use crate::developer::{self, Facts, Shell, SshKey, Tools};

/// What was typed is stored when nothing more is typed for this long.
const PAUSE: Duration = Duration::from_millis(600);

#[derive(Clone, Debug)]
pub struct Model {
    settings: amity_config::Developer,
    facts: Facts,
    /// The facts were read from the system (or are a design fixture's).
    loaded: bool,
    loading: bool,
    home: PathBuf,
    /// Counts the edits of the text fields, to tell the last one from the others.
    edits: u64,
    git_changed: bool,
    variables_changed: bool,
    copied: bool,
    notice: Option<String>,
    /// Whether anything reaches the system: not in a design fixture, and not without a
    /// home directory.
    live: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    DeveloperMode,
    Loaded(Facts),
    GitName(String),
    GitEmail(String),
    Shell(Shell),
    VariableName(usize, String),
    VariableValue(usize, String),
    RemoveVariable(usize),
    AddVariable,
    /// The pause after edit number N is over.
    Settled(u64),
    /// Storing finished; the text says what went wrong, if anything.
    Stored(String),
    CopyKey,
    Manage(usize),
}

fn fixture() -> Facts {
    let shell = |name: &str| Shell {
        name: name.to_owned(),
        path: PathBuf::from("/bin").join(name),
    };
    let variable = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    Facts {
        tools: Tools {
            rust: Some("stable [VERSION]".into()),
            node: Some("LTS [VERSION]".into()),
            python: Some("[VERSION]".into()),
            git: Some("[VERSION]".into()),
        },
        git_name: "[NAME]".into(),
        git_email: "[EMAIL]".into(),
        // The reference names a shell that does not exist; AmityOS has the usual ones.
        shells: vec![shell("bash"), shell("sh"), shell("zsh")],
        login_shell: Some(PathBuf::from("/bin/bash")),
        variables: vec![
            variable("EDITOR", "amity-code --wait"),
            variable("CARGO_HOME", "~/.cargo"),
            variable("NODE_ENV", "development"),
        ],
        key: Some(SshKey {
            name: "id_ed25519".into(),
            fingerprint: "[KEY FINGERPRINT]".into(),
            public: String::new(),
        }),
    }
}

impl Model {
    pub fn load(fixture_name: Option<&str>) -> Model {
        let blank = Model {
            settings: amity_config::Developer::default(),
            facts: Facts::default(),
            loaded: false,
            loading: false,
            home: PathBuf::new(),
            edits: 0,
            git_changed: false,
            variables_changed: false,
            copied: false,
            notice: None,
            live: false,
        };
        if fixture_name == Some("36") {
            return Model {
                facts: fixture(),
                loaded: true,
                ..blank
            };
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute() && home.parent().is_some());
        match home {
            Some(home) => Model {
                settings: amity_config::Developer::load(),
                home,
                live: true,
                ..blank
            },
            None => Model {
                notice: Some("The home directory is not known, so nothing can be read or stored.".to_owned()),
                ..blank
            },
        }
    }

    /// The page came into view: the tools are asked for their versions once.
    pub fn shown(&mut self) -> Task<Message> {
        if !self.live || self.loaded || self.loading {
            return Task::none();
        }
        self.loading = true;
        let home = self.home.clone();
        on_worker(move || developer::facts(&home), Message::Loaded)
    }

    /// The shell terminals start: the chosen one, or the one of the user's account.
    fn shell(&self) -> Option<Shell> {
        let shells = &self.facts.shells;
        let named_like = |path: &PathBuf| {
            shells
                .iter()
                .find(|shell| shell.path == *path || shell.path.file_name() == path.file_name())
        };
        self.settings
            .shell
            .as_ref()
            .and_then(named_like)
            .or_else(|| self.facts.login_shell.as_ref().and_then(named_like))
            .or(shells.first())
            .cloned()
    }

    fn store_settings(&mut self) {
        if self.live {
            if let Err(error) = self.settings.save() {
                self.notice = Some(format!("The setting was not saved: {error}"));
            }
        }
    }

    /// Starts the pause after an edit of a text field.
    fn settle(&mut self) -> Task<Message> {
        self.edits += 1;
        if !self.live {
            return Task::none();
        }
        let edit = self.edits;
        on_worker(
            move || {
                std::thread::sleep(PAUSE);
                edit
            },
            Message::Settled,
        )
    }

    /// What has to be stored, taken out of the model: the Git identity and the variables.
    #[allow(clippy::type_complexity)]
    fn take_changes(&mut self) -> (Option<(String, String)>, Option<Vec<(String, String)>>) {
        let git = std::mem::take(&mut self.git_changed)
            .then(|| (self.facts.git_name.clone(), self.facts.git_email.clone()));
        let variables = std::mem::take(&mut self.variables_changed).then(|| self.facts.variables.clone());
        (git, variables)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.copied = false;
        match message {
            Message::DeveloperMode => {
                self.settings.developer_mode = !self.settings.developer_mode;
                self.store_settings();
            }
            Message::Loaded(facts) => {
                self.loading = false;
                self.loaded = true;
                self.facts = facts;
            }
            Message::GitName(name) => {
                self.facts.git_name = name;
                self.git_changed = true;
                return self.settle();
            }
            Message::GitEmail(email) => {
                self.facts.git_email = email;
                self.git_changed = true;
                return self.settle();
            }
            Message::Shell(shell) => {
                self.settings.shell = Some(shell.path);
                self.store_settings();
            }
            Message::VariableName(index, name) => {
                if let Some(variable) = self.facts.variables.get_mut(index) {
                    variable.0 = name;
                    self.variables_changed = true;
                    return self.settle();
                }
            }
            Message::VariableValue(index, value) => {
                if let Some(variable) = self.facts.variables.get_mut(index) {
                    variable.1 = value;
                    self.variables_changed = true;
                    return self.settle();
                }
            }
            Message::RemoveVariable(index) => {
                if index < self.facts.variables.len() {
                    self.facts.variables.remove(index);
                    self.variables_changed = true;
                    return self.settle();
                }
            }
            // An empty row is nothing to store yet.
            Message::AddVariable => self.facts.variables.push((String::new(), String::new())),
            Message::Settled(edit) => {
                if edit != self.edits || !self.live {
                    return Task::none();
                }
                let (git, variables) = self.take_changes();
                let home = self.home.clone();
                return on_worker(move || store(&home, git, variables), Message::Stored);
            }
            Message::Stored(problem) => self.notice = (!problem.is_empty()).then_some(problem),
            Message::CopyKey => {
                if let Some(key) = self.facts.key.as_ref().filter(|key| !key.public.is_empty()) {
                    self.copied = true;
                    return iced::clipboard::write(key.public.clone());
                }
            }
            // Installing and updating tool chains comes with the first-run setup.
            Message::Manage(_) => {}
        }
        Task::none()
    }
}

/// Stores the Git identity and the variables that changed. Says what went wrong.
fn store(
    home: &std::path::Path,
    git: Option<(String, String)>,
    variables: Option<Vec<(String, String)>>,
) -> String {
    let mut problems = Vec::new();
    if let Some((name, email)) = git {
        if let Err(error) = developer::set_git_identity(home, &name, &email) {
            problems.push(format!("The Git identity was not stored: {error}"));
        }
    }
    if let Some(variables) = variables {
        if let Err(error) = developer::save_environment(home, &variables) {
            problems.push(format!("The variables were not stored: {error}"));
        }
    }
    problems.join(" ")
}

/// A long fingerprint with its middle left out, so that it stays on its line.
fn shortened(text: &str, most: usize) -> String {
    let characters: Vec<char> = text.chars().collect();
    if characters.len() <= most {
        return text.to_owned();
    }
    let tail = 6.min(most / 3);
    let head: String = characters[..most - tail - 1].iter().collect();
    let tail: String = characters[characters.len() - tail..].iter().collect();
    format!("{head}…{tail}")
}

/// The square with two or three letters in front of a tool chain.
fn tile<'a>(letters: &'static str, fill: Color, letter: Color) -> Element<'a, Message> {
    container(label(letters, typography::CODE.size(12.0, 16.0).weight(700)).color(letter))
        .width(30)
        .height(30)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: iced::border::rounded(8.0),
            ..container::Style::default()
        })
        .into()
}

fn tool_row<'a>(index: usize, version: Option<&str>, loaded: bool, can_manage: bool) -> Element<'a, Message> {
    // Letters, name, the tile's fill and the colour of its letters (from the reference).
    const TOOLS: [(&str, &str, u32, u32); 4] = [
        ("Rs", "Rust", 0x372632, 0xFDBA74),
        ("JS", "Node.js", 0x1A2E3B, 0x86EFAC),
        ("Py", "Python", 0x1E2A50, 0x93C5FD),
        ("Git", "Git", 0x331F39, 0xFCA5A5),
    ];
    let rgb = |value: u32| Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8);
    let (letters, name, fill, letter) = TOOLS[index];
    let version = match version {
        Some(version) => version.to_owned(),
        None if loaded => "Not installed".to_owned(),
        None => String::new(),
    };
    container(
        row![
            tile(letters, rgb(fill), rgb(letter)),
            space().width(12),
            label(name, typography::LABEL.size(14.0, 20.0)).color(theme::text()),
            space().width(Length::Fill),
            label(version, typography::CODE.size(12.0, 18.0)).color(theme::muted()),
            space().width(11.8),
            super::outlined("Manage", 30.0)
                .width(68)
                .padding(0)
                .on_press_maybe(can_manage.then_some(Message::Manage(index))),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(52)
    .padding(Padding {
        left: 16.0,
        right: 16.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

/// A text field on the page's own ground: darker than the card it is in.
fn field<'a>(
    value: &str,
    on_input: Option<Box<dyn Fn(String) -> Message + 'a>>,
    style: TypeStyle,
    height: f32,
    inset: f32,
    corner: f32,
    edge: u8,
) -> TextInput<'a, Message> {
    const LINE: f32 = 20.0;
    let input = text_input("", value)
        .font(font(style))
        .size(style.size)
        .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(LINE)))
        .padding(Padding {
            top: (height - LINE) / 2.0,
            bottom: (height - LINE) / 2.0,
            left: inset,
            right: inset,
        })
        .style(move |_, status| {
            let fill = theme::surface();
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(fill),
                border: Border {
                    color: if focused {
                        theme::accent_soft()
                    } else {
                        theme::over(theme::tinted(ink::TEXT, edge), fill)
                    },
                    width: 1.0,
                    radius: corner.into(),
                },
                icon: theme::muted(),
                placeholder: theme::muted(),
                value: theme::text(),
                selection: theme::selection_strong(),
            }
        });
    match on_input {
        Some(on_input) => input.on_input(on_input),
        None => input,
    }
}

fn git_card<'a>(model: &'a Model, enabled: bool) -> Element<'a, Message> {
    let labelled = |title: &'static str, value: &'a str, on_input: fn(String) -> Message| {
        let on_input = enabled.then(|| Box::new(on_input) as Box<dyn Fn(String) -> Message + 'a>);
        column![
            label(title, typography::CAPTION.weight(400).size(12.0, 18.0)).color(theme::muted()),
            space().height(5),
            field(
                value,
                on_input,
                typography::BODY.size(13.0, 20.0),
                36.0,
                11.0,
                8.0,
                15
            ),
        ]
        .width(Length::Fill)
    };
    container(row![
        labelled("Name", &model.facts.git_name, Message::GitName),
        space().width(12),
        labelled("Email", &model.facts.git_email, Message::GitEmail),
    ])
    .width(Length::Fill)
    .padding(Padding {
        top: 13.0,
        right: 17.0,
        bottom: 15.0,
        left: 17.0,
    })
    .style(|_| panel(theme::raised(), theme::hairline(), radius::CARD))
    .into()
}

fn shell_card<'a>(model: &'a Model, enabled: bool) -> Element<'a, Message> {
    let look = DropdownLook {
        text: typography::CODE.size(12.0, 18.0),
        height: 31.0,
        chevron: 14.0,
        corner: 7.0,
        spacing: 8.0,
        left: 13.5,
        right: 12.7,
    };
    let shell_row = container(
        row![
            label("Default shell", typography::LABEL.size(14.0, 20.0)).color(theme::text()),
            space().width(Length::Fill),
            dropdown_with(look, &model.facts.shells, model.shell(), Message::Shell),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(56)
    .padding(Padding {
        left: 16.0,
        right: 16.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center);

    // Smaller and less widely spaced than the labels of sections.
    let heading = |text: &'static str| {
        tracked(
            text,
            TypeStyle {
                letter_spacing: 0.04,
                ..typography::OVERLINE.size(11.0, 16.5)
            },
        )
        .color(theme::muted())
    };
    let mut table = column![
        space().height(8.7),
        // As in the reference, "Value" does not stand over its column.
        row![container(heading("Variable")).width(149), heading("Value")],
        space().height(4.8),
    ];
    let mut fields = column![].spacing(6);
    for (index, (name, value)) in model.facts.variables.iter().enumerate() {
        let on_name = enabled.then(|| {
            Box::new(move |text| Message::VariableName(index, text)) as Box<dyn Fn(String) -> Message>
        });
        let on_value = enabled.then(|| {
            Box::new(move |text| Message::VariableValue(index, text)) as Box<dyn Fn(String) -> Message>
        });
        let code = typography::CODE.size(12.0, 20.0);
        // As in the reference, the cross stands flush with the card's edge: it is
        // drawn 4 px beyond the place it has.
        let remove = pressable(shifted(icon(Icon::X, 16.0, theme::muted()), 4.0, 0.0))
            .width(20)
            .height(32)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Center)
            .on_press_maybe(enabled.then_some(Message::RemoveVariable(index)))
            .style(|status| {
                if status.hovered {
                    Appearance::clear(radius::KEY).text(theme::text())
                } else {
                    Appearance::clear(radius::KEY)
                }
            });
        fields = fields.push(
            row![
                field(name, on_name, code, 32.0, 9.0, 7.0, 13).width(183),
                space().width(8),
                field(value, on_value, code, 32.0, 9.0, 7.0, 13).width(183),
                space().width(8),
                remove,
            ]
            .align_y(Alignment::Center),
        );
    }
    let add = pressable(label("+ Add variable", typography::BUTTON.weight(400)).color(theme::accent_soft()))
        .height(33.5)
        .padding(Padding::from([0.0, 10.5]))
        .align_y(Vertical::Center)
        .on_press_maybe(enabled.then_some(Message::AddVariable))
        .style(|status| {
            if status.hovered || status.pressed {
                Appearance::filled(theme::hover_fill(), radius::KEY)
            } else {
                Appearance::clear(radius::KEY)
            }
        });
    table = table
        .push(fields)
        .push(space().height(6))
        .push(add)
        .push(space().height(10.5));
    card(column![
        shell_row,
        separator(),
        container(table).padding(Padding {
            left: 16.0,
            ..Padding::ZERO
        }),
    ])
    .width(Length::Fill)
    .into()
}

fn ssh_card<'a>(model: &'a Model, fixture: bool) -> Element<'a, Message> {
    let (name, detail, can_copy) = match &model.facts.key {
        Some(key) => (
            key.name.clone(),
            if key.fingerprint.is_empty() {
                "The fingerprint could not be read".to_owned()
            } else {
                shortened(&key.fingerprint, 30)
            },
            !key.public.is_empty(),
        ),
        None if model.loaded => (
            "No SSH key".to_owned(),
            "~/.ssh has no public key".to_owned(),
            false,
        ),
        None => (String::new(), String::new(), false),
    };
    // The button keeps its width when its label changes.
    let copy = super::outlined(if model.copied { "Copied" } else { "Copy public key" }, 30.0)
        .width(113)
        .padding(0)
        .on_press_maybe((can_copy || fixture).then_some(Message::CopyKey));
    let key_row = container(
        row![
            icon(Icon::Key, 16.0, theme::accent_soft()),
            space().width(13),
            column![
                label(name, typography::LABEL.size(14.0, 19.0))
                    .color(theme::text())
                    .nudge(-1.0),
                label(detail, typography::CODE.size(12.0, 17.0))
                    .color(theme::muted())
                    .wrapping(Wrapping::None),
            ],
            space().width(Length::Fill),
            // Half a pixel below the middle of its row, where the reference has it.
            column![space().height(1), copy],
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(59)
    .padding(Padding {
        left: 17.0,
        right: 16.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center);

    // Changing what the kernel logs needs the rights of the system's administrator: the
    // switch waits for the part of AmityOS that asks for them. In a fixture it is drawn
    // as the reference has it.
    let log = container(
        row![
            row_text(
                "Kernel debug log",
                Some("Write verbose kernel messages to the system journal")
            ),
            space().width(Length::Fill),
            switch(false).on_press_maybe(fixture.then_some(Message::Manage(usize::MAX))),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(59)
    .padding(Padding {
        left: 16.5,
        right: 16.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center);
    card(rows([key_row.into(), log.into()]))
        .width(Length::Fill)
        .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let fixture = !model.live && model.loaded;
    // With developer mode off the page shows what there is and changes nothing.
    let enabled = model.settings.developer_mode && (model.live || fixture);
    let header = row![
        // On this page the title stands 4 px higher than on the others: its line and
        // the switch share their middle.
        container(pin(crate::page_title("Developer")).y(-4.0))
            .width(400)
            .height(36),
        space().width(Length::Fill),
        // The switch starts where the title's line starts.
        row![
            label("Developer mode", typography::LABEL.size(14.0, 20.0)).color(theme::text()),
            switch(model.settings.developer_mode)
                .on_press_maybe((model.live || fixture).then_some(Message::DeveloperMode)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    ]
    .align_y(Alignment::Start);

    let tools = &model.facts.tools;
    let versions = [&tools.rust, &tools.node, &tools.python, &tools.git];
    let tool_rows = versions
        .iter()
        .enumerate()
        .map(|(index, version)| tool_row(index, version.as_deref(), model.loaded, fixture && enabled));
    let left = column![
        container(section("Toolchains")).height(16),
        space().height(9.8),
        card(rows(tool_rows)).width(Length::Fill),
        space().height(18.2),
        container(section("Git identity")).height(16),
        space().height(9.8),
        git_card(model, enabled),
    ]
    .width(420);
    let right = column![
        container(section("Shell & environment")).height(16),
        space().height(9.8),
        shell_card(model, enabled),
        space().height(18.2),
        container(section("SSH & debugging")).height(16),
        space().height(9.8),
        ssh_card(model, fixture),
    ]
    .width(420);

    let mut page = column![header, space().height(14.2), row![left, space().width(18), right]];
    if let Some(notice) = &model.notice {
        page = page
            .push(space().height(12))
            .push(label(notice.clone(), typography::SMALL).color(theme::body()));
    }
    page.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model {
            live: true,
            home: std::env::temp_dir(),
            ..Model::load(Some("36"))
        }
    }

    #[test]
    fn what_is_typed_is_stored_once_typing_pauses() {
        let mut model = model();
        let _ = model.update(Message::GitName("A".into()));
        let _ = model.update(Message::GitName("Ada".into()));
        let _ = model.update(Message::VariableValue(2, "production".into()));
        assert_eq!(model.edits, 3);

        // The pauses of the first two edits end: more was typed since.
        let _ = model.update(Message::Settled(1));
        let _ = model.update(Message::Settled(2));
        assert!(model.git_changed && model.variables_changed);

        // The pause of the last edit ends: both are taken to be stored, once.
        let (git, variables) = model.take_changes();
        assert_eq!(git, Some(("Ada".to_owned(), "[EMAIL]".to_owned())));
        assert_eq!(
            variables.unwrap()[2],
            ("NODE_ENV".to_owned(), "production".to_owned())
        );
        assert_eq!(model.take_changes(), (None, None));
    }

    #[test]
    fn rows_of_variables_are_added_and_removed() {
        let mut model = model();
        let _ = model.update(Message::AddVariable);
        assert_eq!(model.facts.variables.len(), 4);
        assert!(!model.variables_changed, "an empty row is nothing to store");
        let _ = model.update(Message::VariableName(3, "LANG".into()));
        let _ = model.update(Message::RemoveVariable(0));
        let names: Vec<&str> = model
            .facts
            .variables
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["CARGO_HOME", "NODE_ENV", "LANG"]);
        // Rows that are not there are left alone.
        let _ = model.update(Message::RemoveVariable(9));
        let _ = model.update(Message::VariableName(9, "X".into()));
        assert_eq!(model.facts.variables.len(), 3);
    }

    #[test]
    fn the_shell_is_the_chosen_one_or_the_accounts() {
        let mut model = model();
        assert_eq!(model.shell().unwrap().name, "bash");
        // The account's shell is found by name when its path differs from the list's.
        model.facts.login_shell = Some(PathBuf::from("/usr/bin/zsh"));
        assert_eq!(model.shell().unwrap().name, "zsh");
        model.settings.shell = Some(PathBuf::from("/bin/sh"));
        assert_eq!(model.shell().unwrap().name, "sh");
        // A chosen shell that was removed falls back to the account's.
        model.settings.shell = Some(PathBuf::from("/opt/fish"));
        assert_eq!(model.shell().unwrap().name, "zsh");
        model.facts.shells.clear();
        assert_eq!(model.shell(), None);
    }

    #[test]
    fn a_design_fixture_stores_nothing() {
        let mut fixture = Model::load(Some("36"));
        assert!(!fixture.live && fixture.loaded);
        let _ = fixture.update(Message::GitName("Ada".into()));
        let _ = fixture.update(Message::Settled(fixture.edits));
        // Nothing was taken to be stored.
        assert!(fixture.git_changed);
    }

    #[test]
    fn long_fingerprints_keep_their_ends() {
        let fingerprint = "SHA256:AbCdEf0123456789AbCdEf0123456789AbCdEf01234";
        let short = shortened(fingerprint, 30);
        assert_eq!(short.chars().count(), 30);
        assert!(short.starts_with("SHA256:AbCdEf") && short.ends_with("f01234") && short.contains('…'));
        assert_eq!(shortened("[KEY FINGERPRINT]", 30), "[KEY FINGERPRINT]");
    }
}
