//! The first-run setup (design screenshot 06): language, keyboard and time zone; the
//! network; the account; Amity's model; what is built here; what Amity may do; and the
//! start. The choices are applied by the same program run as root (`--apply`, through
//! pkexec), which is given the password on its input, never in a file.
//!
//! `amity-setup`, or `amity-setup --apply PLAN` (as root; the password on standard input).

mod system;

use std::path::PathBuf;

use amity_config::Allowance;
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

use system::{Kind, Language, Layout, Plan};

const APP_ID: &str = "org.amityos.Setup";
// Measured on screenshot 06.
const WIDTH: f32 = 1042.0;
const HEIGHT: f32 = 681.0;
const SIDEBAR: f32 = 279.0;
/// The window's corners: larger than an application window's.
const RADIUS: f32 = 24.0;
const STEPS: [&str; 7] = [
    "Language & region",
    "Network",
    "Your account",
    "Amity model",
    "What you build",
    "Permissions",
    "Ready",
];
const SIDEBAR_FILL: Color = Color::from_rgb8(0x15, 0x14, 0x2A);
const CONTENT_FILL: Color = Color::from_rgb8(0x0E, 0x0D, 0x24);
const CHOSEN: Color = Color::from_rgb8(0x2A, 0x21, 0x4E);
const CARD: Color = Color::from_rgb8(0x16, 0x16, 0x2E);
const CARD_EDGE: Color = Color::from_rgb8(0x2A, 0x29, 0x42);
const PICKED: Color = Color::from_rgb8(0x1D, 0x16, 0x3E);
const FIELD: Color = Color::from_rgb8(0x1A, 0x19, 0x2D);
const FIELD_EDGE: Color = Color::from_rgb8(0x34, 0x33, 0x45);
const DONE: Color = Color::from_rgb8(0x4A, 0xDE, 0x80);

fn main() -> iced::Result {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.get(1).map(String::as_str) == Some("--apply") {
        std::process::exit(apply_from(arguments.get(2)));
    }
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    settings.resizable = false;
    let mut application = iced::application(Setup::new, Setup::update, Setup::view)
        .title(|_: &Setup| "Set up AmityOS".to_owned())
        .theme(|_: &Setup| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

/// The privileged part: the plan from its file, the password from standard input.
fn apply_from(path: Option<&String>) -> i32 {
    use std::io::Read;
    let Some(plan) = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Plan>(&text).ok())
    else {
        eprintln!("amity-setup: the plan could not be read");
        return 2;
    };
    let mut password = String::new();
    if std::io::stdin().take(4096).read_to_string(&mut password).is_err() {
        return 2;
    }
    match system::apply(&plan, password.trim_end_matches('\n'), &system::root()) {
        Ok(()) => 0,
        Err(problem) => {
            eprintln!("{problem}");
            1
        }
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
    TimeZone(String),
    WifiRead(Box<amity_net::Wifi>),
    Network(usize),
    WifiPassword(String),
    Join,
    Joined(Result<(), String>),
    FullName(String),
    User(String),
    Password(String),
    Again(String),
    Kind(Kind),
    Allow(u8, Allowance),
    Remember(bool),
    Improve(bool),
    CrashReports(bool),
    Applied(Result<(), String>),
}

struct Setup {
    step: usize,
    /// The furthest step reached: the sidebar goes back to any before it.
    reached: usize,
    languages: Vec<Language>,
    layouts: Vec<Layout>,
    zones: Vec<String>,
    language: Option<Language>,
    layout: Option<Layout>,
    zone: Option<String>,
    wifi: Option<amity_net::Wifi>,
    network: Option<usize>,
    wifi_password: String,
    joining: bool,
    full_name: String,
    user: String,
    user_typed: bool,
    password: String,
    again: String,
    amity_status: amityd::Status,
    kinds: Vec<Kind>,
    amity: amity_config::Amity,
    crash_reports: bool,
    applying: bool,
    problem: Option<String>,
}

fn read_wifi() -> Task<Message> {
    Task::perform(
        async {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(amity_net::read(&amity_net::Nmcli, true));
            });
            receiver.await.unwrap_or_default()
        },
        |wifi| Message::WifiRead(Box::new(wifi)),
    )
}

impl Setup {
    fn new() -> (Setup, Task<Message>) {
        let root = system::root();
        let languages = system::languages(&root);
        let layouts = system::layouts(&root);
        let zones = system::time_zones(&root);
        let (locale, layout, zone) = system::current(&root);
        // What is set now, else English (US), the US keyboard and UTC, when the system has them.
        let language = locale
            .as_ref()
            .and_then(|locale| {
                languages.iter().find(|language| {
                    &language.locale == locale
                        || language.locale.split('.').next() == locale.split('.').next()
                })
            })
            .or_else(|| languages.iter().find(|language| language.locale == "en_US.UTF-8"))
            .cloned();
        let layout = layout
            .or_else(|| Some("us".to_owned()))
            .and_then(|code| layouts.iter().find(|known| known.code == code).cloned());
        let zone = zone
            .filter(|zone| zones.contains(zone))
            .or_else(|| zones.iter().find(|zone| *zone == "UTC").cloned());
        let setup = Setup {
            step: 0,
            reached: 0,
            languages,
            layouts,
            zones,
            language,
            layout,
            zone,
            wifi: None,
            network: None,
            wifi_password: String::new(),
            joining: false,
            full_name: String::new(),
            user: String::new(),
            user_typed: false,
            password: String::new(),
            again: String::new(),
            amity_status: amityd::provider().status(),
            kinds: Vec::new(),
            amity: amity_config::Amity::default(),
            crash_reports: false,
            applying: false,
            problem: None,
        };
        setup.write_state();
        (setup, read_wifi())
    }

    /// What stands in the way of the step's Continue, if anything.
    fn blocked(&self) -> Option<String> {
        match self.step {
            0 => (self.language.is_none() || self.layout.is_none() || self.zone.is_none())
                .then(|| "Choose a language, a keyboard and a time zone.".to_owned()),
            2 => system::user_problem(&self.user, &system::root())
                .or_else(|| system::password_problem(&self.password, &self.again).map(str::to_owned))
                .or_else(|| {
                    self.full_name
                        .trim()
                        .is_empty()
                        .then(|| "Type your name.".to_owned())
                }),
            _ => None,
        }
    }

    fn plan(&self) -> Plan {
        Plan {
            locale: self.language.as_ref().map(|language| language.locale.clone()),
            layout: self.layout.as_ref().map(|layout| layout.code.clone()),
            time_zone: self.zone.clone(),
            full_name: self.full_name.trim().to_owned(),
            user: self.user.clone(),
            kinds: self.kinds.clone(),
            amity: self.amity.clone(),
            diagnostics: amity_config::Diagnostics {
                crash_reports: self.crash_reports,
            },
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
                if step <= self.reached {
                    self.step = step;
                    self.problem = None;
                }
                Task::none()
            }
            Message::Back => {
                self.step = self.step.saturating_sub(1);
                self.problem = None;
                Task::none()
            }
            Message::Continue => {
                if let Some(problem) = self.blocked() {
                    self.problem = Some(problem);
                    return Task::none();
                }
                self.problem = None;
                if self.step + 1 < STEPS.len() {
                    self.step += 1;
                    self.reached = self.reached.max(self.step);
                    return Task::none();
                }
                self.start()
            }
            Message::Language(language) => {
                self.language = Some(language);
                Task::none()
            }
            Message::Layout(layout) => {
                self.layout = Some(layout);
                Task::none()
            }
            Message::TimeZone(zone) => {
                self.zone = Some(zone);
                Task::none()
            }
            Message::WifiRead(wifi) => {
                self.wifi = Some(*wifi);
                Task::none()
            }
            Message::Network(index) => {
                self.network = Some(index);
                self.wifi_password.clear();
                self.problem = None;
                Task::none()
            }
            Message::WifiPassword(password) => {
                self.wifi_password = password;
                Task::none()
            }
            Message::Join => {
                let (Some(wifi), Some(index)) = (self.wifi.clone(), self.network) else {
                    return Task::none();
                };
                let (Some(device), Some(network)) = (wifi.device.clone(), wifi.others.get(index).cloned())
                else {
                    return Task::none();
                };
                if let Some(problem) = network
                    .secured()
                    .then(|| amity_net::password_problem(&network, &self.wifi_password))
                    .flatten()
                {
                    self.problem = Some(problem.to_owned());
                    return Task::none();
                }
                self.joining = true;
                let password = network.secured().then(|| self.wifi_password.clone());
                let kept = wifi.kept.clone();
                let runtime = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir);
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(amity_net::connect(
                                &amity_net::Nmcli,
                                &device,
                                &network,
                                password.as_deref(),
                                &kept,
                                &runtime,
                            ));
                        });
                        receiver.await.unwrap_or(Err("It did not finish.".to_owned()))
                    },
                    Message::Joined,
                )
            }
            Message::Joined(result) => {
                self.joining = false;
                match result {
                    Ok(()) => {
                        self.network = None;
                        self.wifi_password.clear();
                        read_wifi()
                    }
                    Err(problem) => {
                        self.problem = Some(problem);
                        Task::none()
                    }
                }
            }
            Message::FullName(name) => {
                if !self.user_typed {
                    self.user = system::user_name(&name);
                }
                self.full_name = name;
                Task::none()
            }
            Message::User(user) => {
                self.user = user.trim().to_owned();
                self.user_typed = true;
                Task::none()
            }
            Message::Password(password) => {
                self.password = password;
                Task::none()
            }
            Message::Again(again) => {
                self.again = again;
                Task::none()
            }
            Message::Kind(kind) => {
                match self.kinds.iter().position(|known| *known == kind) {
                    Some(at) => {
                        self.kinds.remove(at);
                    }
                    None => self.kinds.push(kind),
                }
                Task::none()
            }
            Message::Allow(which, allowance) => {
                match which {
                    0 => self.amity.files = allowance,
                    1 => self.amity.commands = allowance,
                    _ => self.amity.packages = allowance,
                }
                Task::none()
            }
            Message::Remember(on) => {
                self.amity.remember_context = on;
                Task::none()
            }
            Message::Improve(on) => {
                self.amity.improve_amity = on;
                Task::none()
            }
            Message::CrashReports(on) => {
                self.crash_reports = on;
                Task::none()
            }
            Message::Applied(result) => {
                self.applying = false;
                match result {
                    Ok(()) => iced::exit(),
                    Err(problem) => {
                        self.problem = Some(problem);
                        Task::none()
                    }
                }
            }
        }
    }

    /// Applies the choices: as root through pkexec, or here when a root is named (the
    /// checks' own).
    fn start(&mut self) -> Task<Message> {
        self.applying = true;
        let plan = self.plan();
        let password = self.password.clone();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = if std::env::var_os("AMITY_SETUP_ROOT").is_some() {
                        system::apply(&plan, &password, &system::root())
                    } else {
                        through_pkexec(&plan, &password)
                    };
                    let _ = sender.send(result);
                });
                receiver.await.unwrap_or(Err("It did not finish.".to_owned()))
            },
            Message::Applied,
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
            let done = index < self.reached && !current || (index < self.step);
            let mark: Element<'_, Message> = if done && !current {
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
                let ink = if current {
                    theme::accent_soft()
                } else {
                    theme::muted()
                };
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
                            ..ink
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
                        .on_press_maybe((index <= self.reached && !current).then_some(Message::Step(index)))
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
            0 => ("Choose your language and region", "The language of AmityOS, the layout of your keyboard and your time zone. You can change them in Settings.".to_owned(), self.region()),
            1 => ("Connect to a network", "AmityOS uses the network for updates and for Amity. You can connect later from the taskbar.".to_owned(), self.network_step()),
            2 => ("Create your account", "Your name, the user name you sign in with and your password. The password stays on this computer.".to_owned(), self.account()),
            3 => ("Choose your default Amity model", "Amity runs on Amity Cloud. Files are only sent when Amity needs them for a task you started. You can switch models any time.".to_owned(), self.model()),
            4 => ("What do you build?", "AmityOS installs the toolchains for it now; the Store has more. Choose any, or none.".to_owned(), self.kinds_step()),
            5 => ("What may Amity do?", "Amity asks before anything you do not allow here. You can change this in Settings > Amity.".to_owned(), self.permissions()),
            _ => ("Ready", "Here is what will be set up. Start AmityOS to apply it.".to_owned(), self.summary()),
        };
        let last = self.step + 1 == STEPS.len();
        let mut buttons = row![].align_y(Alignment::Center);
        if self.step > 0 {
            buttons = buttons.push(outline_button("Back", (!self.applying).then_some(Message::Back)));
        }
        buttons = buttons.push(space().width(Length::Fill));
        if let Some(problem) = &self.problem {
            buttons = buttons
                .push(label(problem.clone(), typography::BODY.size(14.0, 20.0)).color(theme::warning()))
                .push(space().width(16));
        }
        let continue_words = if self.applying {
            "Setting up…"
        } else if last {
            "Start AmityOS"
        } else {
            "Continue"
        };
        buttons = buttons.push(filled_button(
            continue_words,
            (!self.applying).then_some(Message::Continue),
        ));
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

    fn region(&self) -> Element<'_, Message> {
        let field = |name: &'static str, element: Element<'static, Message>| {
            column![
                label(name, typography::LABEL_STRONG.size(14.0, 20.0)).color(theme::body()),
                element
            ]
            .spacing(8)
        };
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
        let languages: Element<'static, Message> =
            pick_list(self.languages.clone(), self.language.clone(), Message::Language)
                .placeholder("No languages are installed")
                .width(Length::Fill)
                .padding(Padding::from([10.0, 14.0]))
                .style(style)
                .into();
        let layouts: Element<'static, Message> =
            pick_list(self.layouts.clone(), self.layout.clone(), Message::Layout)
                .placeholder("Choose a keyboard")
                .width(Length::Fill)
                .padding(Padding::from([10.0, 14.0]))
                .style(style)
                .into();
        let zones: Element<'static, Message> =
            pick_list(self.zones.clone(), self.zone.clone(), Message::TimeZone)
                .placeholder("Choose a time zone")
                .width(Length::Fill)
                .padding(Padding::from([10.0, 14.0]))
                .style(style)
                .into();
        column![
            field("Language", languages),
            field("Keyboard", layouts),
            field("Time zone", zones)
        ]
        .spacing(18)
        .into()
    }

    fn network_step(&self) -> Element<'_, Message> {
        let Some(wifi) = &self.wifi else {
            return label("Looking for networks…", typography::BODY.size(15.0, 22.0))
                .color(theme::muted())
                .into();
        };
        let mut list = column![].spacing(8);
        if let Some(connected) = &wifi.connected {
            list = list.push(card(
                row![
                    icon(Icon::Wifi, 17.0, DONE),
                    column![
                        label(
                            format!("Connected to {}", connected.ssid),
                            typography::LABEL_STRONG.size(16.0, 20.0)
                        )
                        .color(theme::text()),
                        label(
                            wifi.address.clone().unwrap_or_default(),
                            typography::BODY.size(14.0, 20.0)
                        )
                        .color(theme::muted())
                    ]
                    .spacing(3)
                ]
                .spacing(14)
                .align_y(Alignment::Center)
                .into(),
                true,
            ));
        } else if let Some(problem) = &wifi.problem {
            list = list.push(label(problem.clone(), typography::BODY.size(15.0, 22.0)).color(theme::muted()));
        }
        for (index, network) in wifi.others.iter().enumerate().take(5) {
            let chosen = self.network == Some(index);
            let mut inside = column![row![
                icon(Icon::Wifi, 15.0, theme::body()),
                label(network.ssid.clone(), typography::BODY.size(15.0, 20.0)).color(theme::text()),
                space().width(Length::Fill),
                label(
                    if network.secured() { "Secured" } else { "Open" },
                    typography::BODY.size(13.5, 18.0)
                )
                .color(theme::muted())
            ]
            .spacing(12)
            .align_y(Alignment::Center)]
            .spacing(10);
            if chosen {
                let mut join = row![].spacing(10).align_y(Alignment::Center);
                if network.secured() {
                    join = join.push(
                        field("Password", &self.wifi_password, Message::WifiPassword, true)
                            .width(Length::Fill),
                    );
                }
                join = join.push(filled_button(
                    if self.joining { "Connecting…" } else { "Connect" },
                    (!self.joining).then_some(Message::Join),
                ));
                inside = inside.push(join);
            }
            list = list.push(
                pressable(inside)
                    .width(Length::Fill)
                    .padding(Padding::from([12.0, 16.0]))
                    .on_press(Message::Network(index))
                    .style(move |status| Appearance {
                        background: Some(Background::Color(if chosen {
                            PICKED
                        } else if status.hovered {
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
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Appearance::clear(12.0)
                    }),
            );
        }
        scrollable(list).style(amity_ui::scroll::style).into()
    }

    fn account(&self) -> Element<'_, Message> {
        let labelled = |name: &'static str, element: text_input::TextInput<'static, Message>| {
            column![
                label(name, typography::LABEL_STRONG.size(14.0, 20.0)).color(theme::body()),
                element
            ]
            .spacing(8)
        };
        column![
            labelled("Your name", field("Robin Ashby", &self.full_name, Message::FullName, false)),
            labelled("User name", field("robin", &self.user, Message::User, false)),
            row![labelled("Password", field("At least 8 characters", &self.password, Message::Password, true)).width(Length::Fill), labelled("Password again", field("The same again", &self.again, Message::Again, true)).width(Length::Fill)].spacing(14),
            label("Amity Cloud accounts are not available yet: you can sign in from Settings > Amity when they are.", typography::BODY.size(14.0, 20.0)).color(theme::muted()),
        ]
        .spacing(16)
        .into()
    }

    /// What answers Amity's requests: the provider's model, chosen as the default.
    fn model(&self) -> Element<'_, Message> {
        let (name, words) = match self.amity_status.source {
            amityd::Source::Cloud => (
                self.amity_status
                    .model
                    .clone()
                    .unwrap_or_else(|| "Amity".to_owned()),
                "The all-round model for coding, design, writing and running your desktop.".to_owned(),
            ),
            amityd::Source::StandIn => (
                "Amity".to_owned(),
                "Amity Cloud's stand-in answers until Amity Cloud is available.".to_owned(),
            ),
        };
        let chip = container(
            label("Default", typography::LABEL_STRONG.size(13.0, 16.0))
                .color(Color::from_rgb8(0x86, 0xEF, 0xAC)),
        )
        .padding(Padding::from([3.0, 9.0]))
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x1E, 0x33, 0x34))),
            border: Border::default().rounded(7),
            ..container::Style::default()
        });
        let radio = container(
            container(space().width(10).height(10)).style(|_| container::Style {
                background: Some(Background::Color(theme::accent_soft())),
                border: Border::default().rounded(5),
                ..container::Style::default()
            }),
        )
        .width(22)
        .height(22)
        .center(22)
        .style(|_| container::Style {
            border: Border {
                color: theme::accent_soft(),
                width: 2.0,
                radius: 11.0.into(),
            },
            ..container::Style::default()
        });
        let inside = row![
            container(radio).padding(Padding {
                top: 1.8,
                ..Padding::ZERO
            }),
            column![
                row![
                    label(name, typography::LABEL_STRONG.size(18.0, 22.0)).color(theme::text()),
                    chip
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                label(words, typography::BODY.size(15.0, 22.0)).color(theme::body())
            ]
            .spacing(2)
        ]
        .spacing(16)
        .align_y(Alignment::Start);
        column![
            container(inside).width(Length::Fill).padding(Padding { top: 19.5, right: 20.0, bottom: 19.0, left: 20.0 }).style(|_| container::Style { background: Some(Background::Color(PICKED)), border: Border { color: theme::accent_color(), width: 2.0, radius: 13.0.into() }, ..container::Style::default() }),
            label("The stand-in does not understand requests yet. Amity Cloud has no other models yet; they will be offered here and in Settings when it does.", typography::BODY.size(14.0, 20.0)).color(theme::muted()),
        ]
        .spacing(14)
        .into()
    }

    fn kinds_step(&self) -> Element<'_, Message> {
        let mut grid = column![].spacing(12);
        for pair in Kind::ALL.chunks(2) {
            let mut line = row![].spacing(12);
            for kind in pair {
                let on = self.kinds.contains(kind);
                line = line.push(
                    pressable(
                        column![
                            row![
                                label(kind.name(), typography::LABEL_STRONG.size(16.5, 22.0))
                                    .color(theme::text()),
                                space().width(Length::Fill),
                                checkbox_mark(on)
                            ]
                            .align_y(Alignment::Center),
                            label(kind.words(), typography::BODY.size(14.0, 20.0)).color(theme::body())
                        ]
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([16.0, 18.0]))
                    .on_press(Message::Kind(*kind))
                    .style(move |status| Appearance {
                        background: Some(Background::Color(if on {
                            PICKED
                        } else if status.hovered {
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
                            color: if on { theme::accent_color() } else { CARD_EDGE },
                            width: if on { 2.0 } else { 1.0 },
                            radius: 13.0.into(),
                        },
                        ..Appearance::clear(13.0)
                    }),
                );
            }
            grid = grid.push(line);
        }
        grid.into()
    }

    fn permissions(&self) -> Element<'_, Message> {
        let allowance_row = |which: u8, words: &'static str, now: Allowance| {
            let mut choices = row![].spacing(4);
            for allowance in [Allowance::Allowed, Allowance::Ask, Allowance::Never] {
                let on = allowance == now;
                choices = choices.push(
                    pressable(label(
                        allowance.to_string(),
                        typography::BODY
                            .weight(if on { 500 } else { 400 })
                            .size(14.0, 20.0),
                    ))
                    .height(30)
                    .padding(Padding::from([0.0, 13.0]))
                    .center()
                    .on_press(Message::Allow(which, allowance))
                    .style(move |status| {
                        if on {
                            Appearance::filled(theme::selection_strong(), 7.0).text(theme::text())
                        } else if status.hovered {
                            Appearance::filled(theme::hover_fill(), 7.0).text(theme::text())
                        } else {
                            Appearance::clear(7.0).text(theme::body())
                        }
                    }),
                );
            }
            card(
                row![
                    label(words, typography::BODY.size(15.0, 20.0)).color(theme::text()),
                    space().width(Length::Fill),
                    container(choices).padding(3).style(|_| container::Style {
                        background: Some(Background::Color(FIELD)),
                        border: Border::default().rounded(10),
                        ..container::Style::default()
                    })
                ]
                .align_y(Alignment::Center)
                .into(),
                false,
            )
        };
        let toggle_row = |words: &'static str, on: bool, message: fn(bool) -> Message| {
            pressable(
                row![
                    label(words, typography::BODY.size(15.0, 20.0)).color(theme::text()),
                    space().width(Length::Fill),
                    checkbox_mark(on)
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
        };
        column![
            allowance_row(0, "Read and change files in the workspace", self.amity.files),
            allowance_row(1, "Run commands in the terminal", self.amity.commands),
            allowance_row(2, "Install packages", self.amity.packages),
            toggle_row(
                "Remember what you work on, for later tasks",
                self.amity.remember_context,
                Message::Remember
            ),
            toggle_row(
                "Let Amity Cloud use conversations to improve Amity",
                self.amity.improve_amity,
                Message::Improve
            ),
            toggle_row(
                "Keep crash reports to send to AmityOS",
                self.crash_reports,
                Message::CrashReports
            ),
        ]
        .spacing(10)
        .into()
    }

    fn summary(&self) -> Element<'_, Message> {
        let line = |name: &'static str, value: String| {
            row![
                container(label(name, typography::BODY.size(15.0, 22.0)).color(theme::muted())).width(170),
                label(value, typography::BODY.size(15.0, 22.0)).color(theme::text())
            ]
        };
        let kinds = if self.kinds.is_empty() {
            "Nothing yet".to_owned()
        } else {
            self.kinds
                .iter()
                .map(|kind| kind.name())
                .collect::<Vec<_>>()
                .join(", ")
        };
        column![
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
            line("Time zone", self.zone.clone().unwrap_or_default()),
            line(
                "Network",
                self.wifi
                    .as_ref()
                    .and_then(|wifi| wifi.connected.as_ref())
                    .map_or_else(|| "Not connected".to_owned(), |network| network.ssid.clone())
            ),
            line("Account", format!("{} ({})", self.full_name.trim(), self.user)),
            line("What you build", kinds),
            line(
                "Amity",
                format!(
                    "Files: {} · Commands: {} · Packages: {}",
                    self.amity.files, self.amity.commands, self.amity.packages
                )
            ),
        ]
        .spacing(10)
        .into()
    }

    /// For the tests: what the setup shows, written to the file `AMITY_SETUP_STATE_FILE`
    /// names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_SETUP_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let state = serde_json::json!({
            "step": self.step,
            "reached": self.reached,
            "languages": self.languages.len(),
            "layouts": self.layouts.len(),
            "zones": self.zones.len(),
            "language": self.language.as_ref().map(|language| language.locale.clone()),
            "layout": self.layout.as_ref().map(|layout| layout.code.clone()),
            "zone": self.zone,
            "connected": self.wifi.as_ref().and_then(|wifi| wifi.connected.as_ref()).map(|network| network.ssid.clone()),
            "networks": self.wifi.as_ref().map(|wifi| wifi.others.iter().map(|network| network.ssid.clone()).collect::<Vec<_>>()),
            "user": self.user,
            "full_name": self.full_name,
            "kinds": self.kinds,
            "amity": self.amity,
            "crash_reports": self.crash_reports,
            "applying": self.applying,
            "problem": self.problem,
        });
        let path = PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// Runs `amity-setup --apply` as root through pkexec: the plan in a file only this user
/// can read, the password on its input.
fn through_pkexec(plan: &Plan, password: &str) -> Result<(), String> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = runtime.join("amity-setup-plan.json");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| error.to_string())?;
    file.write_all(
        serde_json::to_string(plan)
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
        let _ = stdin.write_all(password.as_bytes());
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
            .unwrap_or("The setup could not be applied.")
            .to_owned())
    }
}

fn field<'a>(
    placeholder: &str,
    value: &str,
    message: fn(String) -> Message,
    secret: bool,
) -> text_input::TextInput<'a, Message> {
    text_input(placeholder, value)
        .on_input(message)
        .secure(secret)
        .font(font(typography::BODY))
        .size(15.0)
        .padding(Padding::from([10.0, 14.0]))
        .style(|_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(FIELD),
                border: Border {
                    color: if focused {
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
            }
        })
}

fn card<'a>(content: Element<'a, Message>, picked: bool) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([14.0, 18.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(if picked { PICKED } else { CARD })),
            border: Border {
                color: CARD_EDGE,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn checkbox_mark<'a>(on: bool) -> Element<'a, Message> {
    let inside: Element<'a, Message> = if on {
        icon(Icon::Check, 13.0, theme::on_accent()).into()
    } else {
        space().into()
    };
    container(inside)
        .width(20)
        .height(20)
        .center(20)
        .style(move |_| container::Style {
            background: on.then_some(Background::Color(theme::accent_color())),
            border: Border {
                color: if on { theme::accent_color() } else { theme::muted() },
                width: if on { 0.0 } else { 1.5 },
                radius: 5.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn filled_button<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    pressable(
        label(words, typography::BODY.weight(500).size(14.3, 20.0))
            .color(theme::on_accent())
            .wrapping(Wrapping::None),
    )
    .height(44)
    .padding(Padding::from([0.0, 22.0]))
    .center()
    .on_press_maybe(press)
    .style(move |status| {
        let mut look = Appearance::filled(
            if status.hovered && enabled {
                theme::accent_mid()
            } else {
                theme::accent_action()
            },
            11.0,
        );
        if !enabled {
            look.opacity = 0.6;
        }
        look
    })
    .into()
}

fn outline_button<'a>(words: &'static str, press: Option<Message>) -> Element<'a, Message> {
    pressable(label(words, typography::BODY.weight(500).size(15.5, 20.0)).color(theme::text()))
        .height(44)
        .padding(Padding::from([0.0, 19.0]))
        .center()
        .on_press_maybe(press)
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
