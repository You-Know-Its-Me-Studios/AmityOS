//! The installer (decision 0010): started from the release image on a USB stick, it lays
//! out one of the computer's disks with the running image (systemd-repart: the boot
//! partition and /usr slot A copied block for block, slot B empty, a new root partition,
//! encrypted if chosen). Its screens follow the first-run setup's (design screenshot 06):
//! none of the references shows an installer.
//!
//! `amity-install`, or `amity-install --apply CHOICE` (as root; a passphrase on standard
//! input when encrypting with one).

mod disk;
#[path = "../../setup/src/system.rs"]
#[allow(dead_code)]
mod system;

use std::path::PathBuf;

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, WindowAction},
};
use iced::{
    widget::{column, container, pick_list, row, scrollable, space, text::Wrapping, text_input, Column},
    Alignment, Background, Border, Color, Element, Length, Padding, Task,
};

use disk::{Choice, Disk};
use system::{Language, Layout};

const APP_ID: &str = "org.amityos.Install";
const WIDTH: f32 = 1042.0;
const HEIGHT: f32 = 681.0;
const SIDEBAR: f32 = 279.0;
const RADIUS: f32 = 24.0;
const STEPS: [&str; 6] = ["Welcome", "Disk", "Encryption", "Summary", "Installing", "Done"];
const SIDEBAR_FILL: Color = Color::from_rgb8(0x15, 0x14, 0x2A);
const CONTENT_FILL: Color = Color::from_rgb8(0x0E, 0x0D, 0x24);
const CHOSEN: Color = Color::from_rgb8(0x2A, 0x21, 0x4E);
const CARD: Color = Color::from_rgb8(0x16, 0x16, 0x2E);
const CARD_EDGE: Color = Color::from_rgb8(0x2A, 0x29, 0x42);
const PICKED: Color = Color::from_rgb8(0x1D, 0x16, 0x3E);
const FIELD: Color = Color::from_rgb8(0x1A, 0x19, 0x2D);
const FIELD_EDGE: Color = Color::from_rgb8(0x34, 0x33, 0x45);
const DONE: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);
const DANGER: Color = Color::from_rgb8(0xFC, 0xA5, 0xA5);

fn main() -> iced::Result {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.get(1).map(String::as_str) == Some("--apply") {
        std::process::exit(apply_from(arguments.get(2)));
    }
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    settings.resizable = false;
    let mut application = iced::application(Installer::new, Installer::update, Installer::view)
        .title(|_: &Installer| "Install AmityOS".to_owned())
        .theme(|_: &Installer| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// The privileged part: lays out the chosen disk.
fn apply_from(path: Option<&String>) -> i32 {
    use std::io::Read;
    let Some(choice) = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Choice>(&text).ok())
    else {
        eprintln!("amity-install: the choice could not be read");
        return 2;
    };
    let mut passphrase = String::new();
    if choice.encrypt == "key-file"
        && std::io::stdin()
            .take(4096)
            .read_to_string(&mut passphrase)
            .is_err()
    {
        return 2;
    }
    match apply(&choice, passphrase.trim_end_matches('\n')) {
        Ok(()) => 0,
        Err(problem) => {
            eprintln!("{problem}");
            1
        }
    }
}

fn apply(choice: &Choice, passphrase: &str) -> Result<(), String> {
    // Root may be asked for this without a password (the setup session's user): only
    // while AmityOS runs from its stick.
    if std::env::var_os("AMITY_INSTALL_TEST").is_none() && !disk::running_live() {
        return Err("AmityOS is installed already: the installer lays out a disk only when AmityOS runs from its USB stick.".to_owned());
    }
    disk::check_disk(&choice.disk, &disk::disks())?;
    let work = std::env::temp_dir().join(format!("amity-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&work)
            .map_err(|error| error.to_string())?;
    }
    let esp = disk::boot_partition().unwrap_or_else(|| "auto".to_owned());
    disk::prepare(
        &disk::definitions_source(),
        &work.join("definitions"),
        &work.join("settings"),
        choice,
        &esp,
    )?;
    let key = (choice.encrypt == "key-file").then(|| work.join("key"));
    if let Some(key) = &key {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(key)
            .map_err(|error| error.to_string())?;
        file.write_all(passphrase.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    let line = disk::repart_command(
        &choice.disk,
        &work.join("definitions"),
        key.as_deref(),
        choice.encrypt == "tpm2",
    );
    let output = std::process::Command::new(&line[0])
        .args(&line[1..])
        .stdin(std::process::Stdio::null())
        .output();
    let _ = std::fs::remove_dir_all(&work);
    let output = output.map_err(|error| format!("systemd-repart could not be run: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "The disk could not be laid out: {}",
            said.lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("systemd-repart failed")
                .trim()
        ))
    }
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Step(usize),
    Back,
    Continue,
    Language(Language),
    Layout(Layout),
    Disk(usize),
    Encrypt(bool),
    Tpm(bool),
    Passphrase(String),
    Again(String),
    Erase(bool),
    Done(Result<(), String>),
    Restart,
}

struct Installer {
    step: usize,
    languages: Vec<Language>,
    layouts: Vec<Layout>,
    language: Option<Language>,
    layout: Option<Layout>,
    disks: Vec<Disk>,
    disk: Option<usize>,
    encrypt: bool,
    tpm: bool,
    has_tpm: bool,
    passphrase: String,
    again: String,
    erase: bool,
    problem: Option<String>,
}

impl Installer {
    fn new() -> (Installer, Task<Message>) {
        let root = system::root();
        let languages = system::languages(&root);
        let layouts = system::layouts(&root);
        let (locale, layout, _) = system::current(&root);
        let language = locale
            .as_ref()
            .and_then(|locale| languages.iter().find(|known| &known.locale == locale))
            .or_else(|| languages.iter().find(|known| known.locale == "en_US.UTF-8"))
            .cloned();
        let layout = layout
            .or_else(|| Some("us".to_owned()))
            .and_then(|code| layouts.iter().find(|known| known.code == code).cloned());
        let installer = Installer {
            step: 0,
            languages,
            layouts,
            language,
            layout,
            disks: disk::disks(),
            disk: None,
            encrypt: true,
            tpm: false,
            has_tpm: std::path::Path::new("/dev/tpmrm0").exists(),
            passphrase: String::new(),
            again: String::new(),
            erase: false,
            problem: None,
        };
        installer.write_state();
        (installer, Task::none())
    }

    fn chosen(&self) -> Option<&Disk> {
        self.disk.and_then(|index| self.disks.get(index))
    }

    fn blocked(&self) -> Option<String> {
        match self.step {
            1 if self.chosen().is_none() => Some("Choose the disk to install AmityOS on.".to_owned()),
            2 if self.encrypt && !self.tpm && self.passphrase.chars().count() < 8 => {
                Some("A passphrase needs at least 8 characters.".to_owned())
            }
            2 if self.encrypt && !self.tpm && self.passphrase != self.again => {
                Some("The two passphrases are not the same.".to_owned())
            }
            3 if !self.erase => Some("Confirm that the disk may be erased.".to_owned()),
            _ => None,
        }
    }

    fn choice(&self) -> Choice {
        Choice {
            disk: self.chosen().map(|disk| disk.path.clone()).unwrap_or_default(),
            locale: self.language.as_ref().map(|language| language.locale.clone()),
            layout: self.layout.as_ref().map(|layout| layout.code.clone()),
            encrypt: match (self.encrypt, self.tpm) {
                (false, _) => "off",
                (true, true) => "tpm2",
                (true, false) => "key-file",
            }
            .to_owned(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Step(step) => {
                if step < self.step && self.step < 4 {
                    self.step = step;
                    self.problem = None;
                }
                Task::none()
            }
            Message::Back => {
                if self.step > 0 && self.step < 4 {
                    self.step -= 1;
                }
                self.problem = None;
                Task::none()
            }
            Message::Continue => {
                if let Some(problem) = self.blocked() {
                    self.problem = Some(problem);
                    return Task::none();
                }
                self.problem = None;
                if self.step == 3 {
                    self.step = 4;
                    return self.install();
                }
                if self.step < 3 {
                    self.step += 1;
                    if self.step == 1 {
                        self.disks = disk::disks();
                    }
                }
                Task::none()
            }
            Message::Language(language) => {
                self.language = Some(language);
                Task::none()
            }
            Message::Layout(layout) => {
                self.layout = Some(layout);
                Task::none()
            }
            Message::Disk(index) => {
                if self.disks.get(index).is_some_and(|disk| disk.refused.is_none()) {
                    self.disk = Some(index);
                    self.erase = false;
                    self.problem = None;
                }
                Task::none()
            }
            Message::Encrypt(on) => {
                self.encrypt = on;
                Task::none()
            }
            Message::Tpm(on) => {
                self.tpm = on && self.has_tpm;
                Task::none()
            }
            Message::Passphrase(text) => {
                self.passphrase = text;
                Task::none()
            }
            Message::Again(text) => {
                self.again = text;
                Task::none()
            }
            Message::Erase(on) => {
                self.erase = on;
                Task::none()
            }
            Message::Done(result) => {
                match result {
                    Ok(()) => self.step = 5,
                    Err(problem) => {
                        self.step = 3;
                        self.problem = Some(problem);
                    }
                }
                Task::none()
            }
            Message::Restart => {
                if std::env::var_os("AMITY_INSTALL_TEST").is_none() {
                    let _ = std::process::Command::new("systemctl").arg("reboot").status();
                }
                iced::exit()
            }
        }
    }

    /// Lays out the disk: as root through pkexec, or here in a check (`AMITY_INSTALL_TEST`).
    fn install(&self) -> Task<Message> {
        let choice = self.choice();
        let passphrase = if choice.encrypt == "key-file" {
            self.passphrase.clone()
        } else {
            String::new()
        };
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = if std::env::var_os("AMITY_INSTALL_TEST").is_some() {
                        apply(&choice, &passphrase)
                    } else {
                        through_pkexec(&choice, &passphrase)
                    };
                    let _ = sender.send(result);
                });
                receiver.await.unwrap_or(Err("It did not finish.".to_owned()))
            },
            Message::Done,
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let body = row![
            container(self.sidebar())
                .width(SIDEBAR)
                .height(Length::Fill)
                .style(|_| container::Style {
                    border: Border {
                        radius: window::corners_of(RADIUS - 1.0, true, false, false, true),
                        ..Border::default()
                    },
                    ..filled(SIDEBAR_FILL)
                }),
            container(space().width(1).height(Length::Fill))
                .style(|_| filled(Color::from_rgb8(0x25, 0x24, 0x39))),
            container(self.content())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    border: Border {
                        radius: window::corners_of(RADIUS - 1.0, false, true, true, false),
                        ..Border::default()
                    },
                    ..filled(CONTENT_FILL)
                }),
        ];
        window::rounded_frame(body, Message::Window, RADIUS)
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let heading = iced::widget::mouse_area(
            row![
                emblem(32.0),
                label("AmityOS", typography::DISPLAY.size(20.0, 28.0)).color(theme::text())
            ]
            .spacing(11.7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::Window(WindowAction::Move));
        let mut list: Column<'_, Message> = column![
            container(heading).padding(Padding {
                left: 3.8,
                ..Padding::ZERO
            }),
            space().height(35)
        ];
        for (index, name) in STEPS.iter().enumerate() {
            let current = index == self.step;
            let done = index < self.step;
            let mark: Element<'_, Message> = if done {
                container(icon(Icon::Check, 14.0, SIDEBAR_FILL))
                    .width(25)
                    .height(25)
                    .center(25)
                    .style(|_| container::Style {
                        background: Some(Background::Color(DONE)),
                        border: Border::default().rounded(12.5),
                        ..container::Style::default()
                    })
                    .into()
            } else {
                container(
                    label((index + 1).to_string(), typography::LABEL_STRONG.size(12.5, 16.0))
                        .color(if current { theme::text() } else { theme::muted() }),
                )
                .width(25)
                .height(25)
                .center(25)
                .style(move |_| container::Style {
                    border: Border {
                        color: Color {
                            a: if current { 1.0 } else { 0.55 },
                            ..theme::accent_soft()
                        },
                        width: 2.0,
                        radius: 12.5.into(),
                    },
                    ..container::Style::default()
                })
                .into()
            };
            let words = label(
                *name,
                if current {
                    typography::LABEL_STRONG.size(14.0, 20.0)
                } else {
                    typography::BODY.size(14.0, 20.0)
                },
            )
            .color(if current {
                theme::text()
            } else if done {
                theme::body()
            } else {
                theme::muted()
            });
            list = list
                .push(
                    pressable(row![mark, words].spacing(11.0).align_y(Alignment::Center))
                        .width(Length::Fill)
                        .height(42)
                        .padding(Padding::from([0.0, 9.5]))
                        .align_y(iced::alignment::Vertical::Center)
                        .on_press_maybe((done && self.step < 4).then_some(Message::Step(index)))
                        .style(move |status| {
                            if current {
                                Appearance::filled(CHOSEN, 10.0)
                            } else if status.hovered {
                                Appearance::filled(theme::hover_fill(), 10.0)
                            } else {
                                Appearance::clear(10.0)
                            }
                        }),
                )
                .push(space().height(4));
        }
        container(list)
            .padding(Padding {
                top: 35.0,
                right: 22.5,
                bottom: 20.0,
                left: 22.5,
            })
            .into()
    }

    fn content(&self) -> Element<'_, Message> {
        let (title, words, body): (&str, String, Element<'_, Message>) = match self.step {
            0 => ("Install AmityOS", "AmityOS runs from this stick now. Installing copies it to one of this computer's disks: choose your language and keyboard first.".to_owned(), self.welcome()),
            1 => ("Choose a disk", "AmityOS uses the whole disk. Everything on the disk you choose is erased.".to_owned(), self.disk_step()),
            2 => ("Encrypt your disk", "With encryption, your files cannot be read without your passphrase, even if the disk is taken out.".to_owned(), self.encryption()),
            3 => ("Ready to install", "Check what will happen. Nothing has been written yet.".to_owned(), self.summary()),
            4 => ("Installing", "Copying AmityOS and preparing the disk. This takes a few minutes; keep the stick in.".to_owned(), label("Laying out the disk and copying AmityOS…", typography::BODY.size(15.0, 22.0)).color(theme::body()).into()),
            _ => ("AmityOS is installed", "Remove the stick and restart. The computer starts AmityOS from its disk and asks for your account.".to_owned(), space().into()),
        };
        let mut buttons = row![].align_y(Alignment::Center);
        if self.step > 0 && self.step < 4 {
            buttons = buttons.push(outline_button("Back", Message::Back));
        }
        buttons = buttons.push(space().width(Length::Fill));
        if let Some(problem) = &self.problem {
            buttons = buttons
                .push(
                    label(problem.clone(), typography::BODY.size(14.0, 20.0))
                        .color(theme::warning())
                        .width(Length::Shrink)
                        .wrapping(Wrapping::Word),
                )
                .push(space().width(16));
        }
        let action: Option<(&'static str, Message)> = match self.step {
            0..=2 => Some(("Continue", Message::Continue)),
            3 => Some(("Erase and install", Message::Continue)),
            5 => Some(("Restart", Message::Restart)),
            _ => None,
        };
        if let Some((words, press)) = action {
            buttons = buttons.push(filled_button(words, press));
        }
        let content = column![
            label(
                format!("Step {} of {}", self.step + 1, STEPS.len()),
                typography::BODY.size(14.5, 20.0)
            )
            .color(theme::muted()),
            space().height(6),
            label(title, typography::DISPLAY.size(34.0, 40.0)).color(theme::text()),
            space().height(9.5),
            label(words, typography::BODY.size(16.0, 23.0))
                .color(theme::body())
                .width(545),
            space().height(29.5),
            container(body).height(Length::Fill),
            buttons,
        ];
        container(content)
            .padding(Padding {
                top: 47.0,
                right: 57.0,
                bottom: 30.0,
                left: 56.0,
            })
            .into()
    }

    fn welcome(&self) -> Element<'_, Message> {
        let style = |_: &iced::Theme, _status| pick_list::Style {
            text_color: theme::text(),
            placeholder_color: theme::muted(),
            handle_color: theme::body(),
            background: Background::Color(FIELD),
            border: Border {
                color: FIELD_EDGE,
                width: 1.0,
                radius: 10.0.into(),
            },
        };
        column![
            column![
                caption("Language"),
                pick_list(self.languages.clone(), self.language.clone(), Message::Language)
                    .placeholder("No languages are installed")
                    .width(Length::Fill)
                    .padding(Padding::from([10.0, 14.0]))
                    .style(style)
            ]
            .spacing(8),
            column![
                caption("Keyboard"),
                pick_list(self.layouts.clone(), self.layout.clone(), Message::Layout)
                    .placeholder("Choose a keyboard")
                    .width(Length::Fill)
                    .padding(Padding::from([10.0, 14.0]))
                    .style(style)
            ]
            .spacing(8),
        ]
        .spacing(18)
        .into()
    }

    fn disk_step(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(10);
        if self.disks.is_empty() {
            list = list
                .push(label("No disks were found.", typography::BODY.size(15.0, 22.0)).color(theme::muted()));
        }
        for (index, disk) in self.disks.iter().enumerate() {
            let chosen = self.disk == Some(index);
            let usable = disk.refused.is_none();
            let what = if disk.parts.is_empty() {
                "Empty".to_owned()
            } else {
                disk.parts
                    .iter()
                    .take(4)
                    .map(|part| {
                        format!(
                            "{} {}",
                            part.label
                                .clone()
                                .or_else(|| part.fstype.clone())
                                .unwrap_or_else(|| "partition".to_owned()),
                            disk::size_words(part.size)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            let mut words = column![
                row![
                    label(
                        format!("{} · {}", disk.model, disk::size_words(disk.size)),
                        typography::LABEL_STRONG.size(16.0, 22.0)
                    )
                    .color(if usable { theme::text() } else { theme::muted() }),
                    label(disk.path.clone(), typography::CODE.size(13.0, 18.0)).color(theme::muted())
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                label(what, typography::BODY.size(14.0, 20.0)).color(theme::body()),
            ]
            .spacing(4);
            if let Some(why) = &disk.refused {
                words = words.push(
                    label(format!("Not offered: {why}."), typography::BODY.size(13.5, 19.0))
                        .color(theme::muted()),
                );
            }
            list = list.push(
                pressable(
                    row![
                        icon(
                            Icon::HardDrive,
                            18.0,
                            if usable { theme::body() } else { theme::muted() }
                        ),
                        words
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([14.0, 18.0]))
                .on_press_maybe(usable.then_some(Message::Disk(index)))
                .style(move |status| Appearance {
                    background: Some(Background::Color(if chosen {
                        PICKED
                    } else if status.hovered && usable {
                        theme::over(
                            Color {
                                a: 0.03,
                                ..Color::WHITE
                            },
                            CARD,
                        )
                    } else {
                        CARD
                    })),
                    border: Border {
                        color: if chosen { theme::accent_color() } else { CARD_EDGE },
                        width: if chosen { 2.0 } else { 1.0 },
                        radius: 13.0.into(),
                    },
                    opacity: if usable { 1.0 } else { 0.7 },
                    ..Appearance::clear(13.0)
                }),
            );
        }
        scrollable(list).style(amity_ui::scroll::style).into()
    }

    fn encryption(&self) -> Element<'_, Message> {
        let mut parts = column![toggle("Encrypt AmityOS", self.encrypt, Message::Encrypt)].spacing(14);
        if self.encrypt {
            if self.has_tpm {
                parts = parts.push(toggle(
                    "Unlock with this computer's TPM (no passphrase at start)",
                    self.tpm,
                    Message::Tpm,
                ));
            }
            if !self.tpm {
                parts = parts.push(
                    row![
                        column![
                            caption("Passphrase"),
                            field("At least 8 characters", &self.passphrase, Message::Passphrase)
                        ]
                        .spacing(8)
                        .width(Length::Fill),
                        column![
                            caption("Passphrase again"),
                            field("The same again", &self.again, Message::Again)
                        ]
                        .spacing(8)
                        .width(Length::Fill)
                    ]
                    .spacing(14),
                );
                parts = parts.push(
                    label(
                        "The passphrase is asked for at every start. It cannot be recovered if it is lost.",
                        typography::BODY.size(14.0, 20.0),
                    )
                    .color(theme::muted()),
                );
            }
        }
        parts.into()
    }

    fn summary(&self) -> Element<'_, Message> {
        let Some(disk) = self.chosen() else {
            return space().into();
        };
        let line = |name: &'static str, value: String| {
            row![
                container(label(name, typography::BODY.size(15.0, 22.0)).color(theme::muted())).width(170),
                label(value, typography::BODY.size(15.0, 22.0)).color(theme::text())
            ]
        };
        let encryption = match self.choice().encrypt.as_str() {
            "tpm2" => "Encrypted, unlocked by the TPM",
            "key-file" => "Encrypted with your passphrase",
            _ => "Not encrypted",
        };
        column![
            line(
                "Disk",
                format!("{} · {} ({})", disk.model, disk::size_words(disk.size), disk.path)
            ),
            line(
                "Language",
                self.language
                    .as_ref()
                    .map_or_else(String::new, |language| language.name.clone())
            ),
            line(
                "Keyboard",
                self.layout
                    .as_ref()
                    .map_or_else(String::new, |layout| layout.name.clone())
            ),
            line("Encryption", encryption.to_owned()),
            space().height(8),
            label(
                format!(
                    "Everything on {} ({}) will be erased.",
                    disk.model,
                    disk::size_words(disk.size)
                ),
                typography::LABEL_STRONG.size(15.0, 22.0)
            )
            .color(DANGER),
            toggle("Yes, erase this disk", self.erase, Message::Erase),
        ]
        .spacing(10)
        .into()
    }

    /// For the tests: what the installer shows, written to `AMITY_INSTALL_STATE_FILE`.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_INSTALL_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "step": self.step,
            "disks": self.disks.iter().map(|disk| serde_json::json!({"path": disk.path, "refused": disk.refused})).collect::<Vec<_>>(),
            "disk": self.chosen().map(|disk| disk.path.clone()),
            "encrypt": self.choice().encrypt,
            "erase": self.erase,
            "language": self.language.as_ref().map(|language| language.locale.clone()),
            "layout": self.layout.as_ref().map(|layout| layout.code.clone()),
            "problem": self.problem,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

fn through_pkexec(choice: &Choice, passphrase: &str) -> Result<(), String> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = runtime.join("amity-install-choice.json");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| error.to_string())?;
    file.write_all(
        serde_json::to_string(choice)
            .map_err(|error| error.to_string())?
            .as_bytes(),
    )
    .map_err(|error| error.to_string())?;
    drop(file);
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut child = std::process::Command::new("pkexec")
        .arg(program)
        .arg("--apply")
        .arg(&path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| format!("pkexec could not be run: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(passphrase.as_bytes());
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&path);
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .lines()
            .last()
            .unwrap_or("AmityOS could not be installed.")
            .to_owned())
    }
}

fn caption<'a>(words: &'static str) -> Element<'a, Message> {
    label(words, typography::LABEL_STRONG.size(14.0, 20.0))
        .color(theme::body())
        .into()
}

fn field<'a>(placeholder: &str, value: &str, message: fn(String) -> Message) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(message)
        .secure(true)
        .font(font(typography::BODY))
        .size(15.0)
        .padding(Padding::from([10.0, 14.0]))
        .style(|_, status| text_input::Style {
            background: Background::Color(FIELD),
            border: Border {
                color: if matches!(status, text_input::Status::Focused { .. }) {
                    theme::accent_color()
                } else {
                    FIELD_EDGE
                },
                width: 1.0,
                radius: 10.0.into(),
            },
            icon: theme::muted(),
            placeholder: theme::placeholder(),
            value: theme::text(),
            selection: Color {
                a: 0.35,
                ..theme::accent_color()
            },
        })
        .into()
}

fn toggle<'a>(words: &'static str, on: bool, message: fn(bool) -> Message) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if on {
        icon(Icon::Check, 13.0, theme::on_accent()).into()
    } else {
        space().into()
    };
    pressable(
        row![
            label(words, typography::BODY.size(15.0, 20.0)).color(theme::text()),
            space().width(Length::Fill),
            container(mark)
                .width(20)
                .height(20)
                .center(20)
                .style(move |_| container::Style {
                    background: on.then_some(Background::Color(theme::accent_color())),
                    border: Border {
                        color: if on { theme::accent_color() } else { theme::muted() },
                        width: if on { 0.0 } else { 1.5 },
                        radius: 5.0.into()
                    },
                    ..container::Style::default()
                })
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([14.0, 18.0]))
    .on_press(message(!on))
    .style(|status| Appearance {
        background: Some(Background::Color(if status.hovered {
            theme::over(
                Color {
                    a: 0.03,
                    ..Color::WHITE
                },
                CARD,
            )
        } else {
            CARD
        })),
        border: Border {
            color: CARD_EDGE,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Appearance::clear(12.0)
    })
    .into()
}

fn filled_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(
        label(words, typography::BODY.weight(500).size(14.3, 20.0))
            .color(theme::on_accent())
            .wrapping(Wrapping::None),
    )
    .height(44)
    .padding(Padding::from([0.0, 22.0]))
    .center()
    .on_press(press)
    .style(|status| {
        Appearance::filled(
            if status.hovered {
                theme::accent_mid()
            } else {
                theme::accent_action()
            },
            11.0,
        )
    })
    .into()
}

fn outline_button<'a>(words: &'static str, press: Message) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.5, 20.0)).color(theme::text()))
        .height(44)
        .padding(Padding::from([0.0, 19.0]))
        .center()
        .on_press(press)
        .style(|status| Appearance {
            background: status.hovered.then_some(Background::Color(theme::hover_fill())),
            border: Border {
                color: FIELD_EDGE,
                width: 1.0,
                radius: 11.0.into(),
            },
            ..Appearance::clear(11.0)
        })
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}
