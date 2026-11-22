//! The System Monitor (design screenshot 12): the processors, memory, network and Amity
//! Cloud at a glance, the processes with who started them, the network interfaces, and
//! what was sent to Amity. Everything is read from the system once a second.

mod chart;
mod sample;
mod sockets;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use amity_ui::{
    icon::{art, emblem, icon, Art, Icon},
    pressable::{pressable, Appearance},
    text::{font, label},
    theme,
    tokens::typography,
    window::{self, Controls, WindowAction},
};
use iced::{
    widget::{canvas, column, container, row, scrollable, space, text::Wrapping, Column},
    Alignment, Background, Border, Color, Element, Length, Padding, Subscription, Task,
};

use chart::{Chart, SAMPLES};
use sample::{Process, Sampler, Snapshot, StartedBy};

const APP_ID: &str = "org.amityos.Monitor";
// Measured on screenshot 12.
const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 755.0;
const TITLE_BAR: f32 = 52.0;
const CARD_HEIGHT: f32 = 151.0;
const CARD_GAP: f32 = 13.5;
const ROW: f32 = 43.0;
const HEADER: f32 = 39.0;
const FOOTER: f32 = 61.0;
/// Where the table's columns start, from its left edge.
const CPU_X: f32 = 493.5;
const MEMORY_X: f32 = 660.5;
const NETWORK_X: f32 = 827.0;
const STARTED_X: f32 = 993.5;
/// The rows of the overview.
const OVERVIEW_ROWS: usize = 6;

const CARD: Color = Color::from_rgb8(0x13, 0x12, 0x30);
const CARD_EDGE: Color = Color::from_rgb8(0x25, 0x24, 0x40);
const AMITY_EDGE: Color = Color::from_rgb8(0x45, 0x3A, 0x86);
const AMITY_ROW: Color = Color::from_rgb8(0x1C, 0x17, 0x3F);
const ROW_LINE: Color = Color::from_rgb8(0x21, 0x1F, 0x3C);
const AMITY_WORDS: Color = Color::from_rgb8(0xC4, 0xB5, 0xFD);
const STOP: Color = Color::from_rgb8(0xFC, 0xA5, 0xA5);

fn main() -> iced::Result {
    let mut settings = window::settings(WIDTH, HEIGHT);
    settings.platform_specific.application_id = APP_ID.to_owned();
    let mut application = iced::application(Monitor::new, Monitor::update, Monitor::view)
        .title(|_: &Monitor| "System Monitor".to_owned())
        .subscription(Monitor::subscription)
        .theme(|_: &Monitor| iced::Theme::Dark)
        .style(|_, _| window::style())
        .default_font(font(typography::BODY))
        .window(settings);
    for face in amity_ui::FONTS {
        application = application.font(face);
    }
    application.run()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Overview,
    Processes,
    Network,
    Activity,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Overview, Tab::Processes, Tab::Network, Tab::Activity];

    fn name(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Processes => "Processes",
            Tab::Network => "Network",
            Tab::Activity => "Amity activity",
        }
    }
}

/// What the processes are sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Name,
    Cpu,
    Memory,
    Network,
}

/// What one sample brings: the system, Amity's state, and the network's name.
#[derive(Clone, Debug)]
struct Sampled {
    snapshot: Snapshot,
    amity: amityd::Status,
    connection: Option<Option<String>>,
}

#[derive(Clone, Debug)]
enum Message {
    Window(WindowAction),
    Tick,
    Sampled(Box<Sampled>),
    Tab(Tab),
    Sort(Sort),
    Select(u32),
    End,
    StopTasks,
}

struct Monitor {
    sampler: Arc<Mutex<Sampler>>,
    sampling: bool,
    snapshot: Snapshot,
    cpu: VecDeque<f32>,
    memory: VecDeque<f32>,
    network: VecDeque<f32>,
    latency: VecDeque<f32>,
    amity: Option<amityd::Status>,
    connection: Option<String>,
    connection_read: Option<Instant>,
    catalogue: Vec<amity_apps::DesktopEntry>,
    tab: Tab,
    sort: Sort,
    selected: Option<u32>,
    notice: Option<String>,
}

fn push(history: &mut VecDeque<f32>, value: f32) {
    history.push_back(value);
    while history.len() > SAMPLES {
        history.pop_front();
    }
}

impl Monitor {
    fn new() -> (Monitor, Task<Message>) {
        let monitor = Monitor {
            sampler: Arc::new(Mutex::new(Sampler::new())),
            sampling: false,
            snapshot: Snapshot::default(),
            cpu: VecDeque::new(),
            memory: VecDeque::new(),
            network: VecDeque::new(),
            latency: VecDeque::new(),
            amity: None,
            connection: None,
            connection_read: None,
            catalogue: amity_apps::installed_applications(),
            tab: Tab::Overview,
            sort: Sort::Cpu,
            selected: None,
            notice: None,
        };
        (monitor, Task::done(Message::Tick))
    }

    fn subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.perform(message);
        self.write_state();
        task
    }

    fn perform(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Window(action) => window::perform(action),
            Message::Tick => {
                if self.sampling {
                    return Task::none();
                }
                self.sampling = true;
                let sampler = self.sampler.clone();
                // The network's name is asked of NetworkManager every ten seconds.
                let ask_connection = self
                    .connection_read
                    .is_none_or(|read| read.elapsed() >= Duration::from_secs(10));
                if ask_connection {
                    self.connection_read = Some(Instant::now());
                }
                Task::perform(
                    async move {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let snapshot = sampler
                                .lock()
                                .map(|mut sampler| sampler.sample())
                                .unwrap_or_default();
                            let amity = amityd::provider().status();
                            let connection = ask_connection.then(active_connection);
                            let _ = sender.send(Sampled {
                                snapshot,
                                amity,
                                connection,
                            });
                        });
                        receiver.await.ok()
                    },
                    |sampled| match sampled {
                        Some(sampled) => Message::Sampled(Box::new(sampled)),
                        None => Message::Tick,
                    },
                )
            }
            Message::Sampled(sampled) => {
                self.sampling = false;
                let Sampled {
                    snapshot,
                    amity,
                    connection,
                } = *sampled;
                push(&mut self.cpu, snapshot.cpu);
                push(&mut self.memory, snapshot.memory_used as f32);
                push(&mut self.network, snapshot.network as f32);
                if let Some(time) = amity.response_time {
                    push(&mut self.latency, time.as_secs_f32() * 1000.0);
                }
                if let Some(connection) = connection {
                    self.connection = connection;
                }
                self.amity = Some(amity);
                if self
                    .selected
                    .is_some_and(|pid| !snapshot.processes.iter().any(|process| process.pid == pid))
                {
                    self.selected = None;
                }
                self.snapshot = snapshot;
                Task::none()
            }
            Message::Tab(tab) => {
                self.tab = tab;
                Task::none()
            }
            Message::Sort(sort) => {
                self.sort = sort;
                Task::none()
            }
            Message::Select(pid) => {
                self.selected = if self.selected == Some(pid) {
                    None
                } else {
                    Some(pid)
                };
                Task::none()
            }
            Message::End => {
                if let Some(pid) = self.selected.take() {
                    // SAFETY: a signal to a process; the kernel refuses it when it is not the user's.
                    let result = unsafe { libc::kill(pid as i32, libc::SIGTERM) };
                    self.notice = Some(if result == 0 {
                        format!("Process {pid} was asked to end.")
                    } else {
                        format!("Process {pid} could not be ended: it is not yours.")
                    });
                }
                Task::none()
            }
            Message::StopTasks => {
                let stopped = sample::stop_amity_tasks(&self.snapshot.processes);
                self.notice = Some(match stopped {
                    0 => "No Amity task is running.".to_owned(),
                    1 => "1 Amity task was asked to stop.".to_owned(),
                    many => format!("{many} Amity tasks were asked to stop."),
                });
                Task::done(Message::Tick)
            }
        }
    }

    /// The processes worth a row: not kernel threads (left out when read).
    fn sorted(&self, sort: Sort) -> Vec<&Process> {
        let mut processes: Vec<&Process> = self.snapshot.processes.iter().collect();
        processes.sort_by(|a, b| {
            let order = match sort {
                Sort::Name => self
                    .describe(a)
                    .name
                    .to_lowercase()
                    .cmp(&self.describe(b).name.to_lowercase()),
                Sort::Cpu => b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)),
                Sort::Memory => b.memory.cmp(&a.memory),
                Sort::Network => b.network.unwrap_or(0.0).total_cmp(&a.network.unwrap_or(0.0)),
            };
            order.then(a.pid.cmp(&b.pid))
        });
        processes
    }

    fn tasks_running(&self) -> usize {
        self.snapshot
            .processes
            .iter()
            .filter(|process| process.task_root)
            .count()
    }

    /// How a process is named and drawn in the table.
    fn describe(&self, process: &Process) -> Described {
        let named = |name: &str, symbol: Symbol| Described {
            name: name.to_owned(),
            note: None,
            mono: false,
            symbol,
        };
        match process.program.as_str() {
            "amity-comp" => return named("Compositor", Symbol::Square),
            "amity-shell" => return named("Shell", Symbol::Square),
            "amityd" => {
                return Described {
                    name: "amityd".into(),
                    note: Some("Amity service".into()),
                    mono: false,
                    symbol: Symbol::Amity,
                }
            }
            "amity-editor" => return named("Editor", Symbol::Art(Art::Notes)),
            "amity-terminal" => return named("Terminal", Symbol::Art(Art::Terminal)),
            "amity-settings" => return named("Settings", Symbol::Art(Art::Settings)),
            "amity-monitor" => return named("System Monitor", Symbol::Dot),
            _ => {}
        }
        // An installed application, by the program its entry runs.
        let entry = self.catalogue.iter().find(|entry| {
            entry
                .exec
                .split_whitespace()
                .next()
                .and_then(|program| std::path::Path::new(program).file_name())
                .is_some_and(|program| program.to_string_lossy() == process.program)
        });
        if let Some(entry) = entry {
            return named(&entry.name, Symbol::Dot);
        }
        // A command typed in a shell, or run by Amity: its words.
        let parent = self
            .snapshot
            .processes
            .iter()
            .find(|other| other.pid == process.parent);
        let from_shell = parent
            .is_some_and(|parent| matches!(parent.program.as_str(), "bash" | "zsh" | "sh" | "fish" | "dash"));
        if from_shell || matches!(process.started_by, StartedBy::Amity(_)) {
            return Described {
                name: process.command.chars().take(48).collect(),
                note: None,
                mono: true,
                symbol: Symbol::Command,
            };
        }
        named(&process.program, Symbol::Dot)
    }

    fn view(&self) -> Element<'_, Message> {
        let selected = Tab::ALL.iter().position(|tab| *tab == self.tab).unwrap_or(0);
        let names: Vec<&str> = Tab::ALL.iter().map(|tab| tab.name()).collect();
        let title = self.title_bar(&names, selected);
        let body: Element<'_, Message> = match self.tab {
            Tab::Overview => column![self.cards(), space().height(17), self.table(false)].into(),
            Tab::Processes => self.table(true),
            Tab::Network => self.network_view(),
            Tab::Activity => self.activity_view(),
        };
        let content = column![
            title,
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 21.0,
                    right: 24.0,
                    bottom: 19.0,
                    left: 24.0
                })
                .style(|_| container::Style {
                    border: Border {
                        radius: window::bottom_radius(),
                        ..Border::default()
                    },
                    ..filled(theme::surface())
                }),
        ];
        window::frame(content, Message::Window)
    }

    /// The title, the tabs (15 px words on 29 px segments, screenshot 12) and close.
    fn title_bar(&self, names: &[&'static str], selected: usize) -> Element<'_, Message> {
        let mut segments = row![].spacing(0);
        for (index, name) in names.iter().enumerate() {
            let active = index == selected;
            segments = segments.push(
                pressable(
                    label(
                        *name,
                        typography::BODY
                            .weight(if active { 500 } else { 400 })
                            .size(14.5, 20.0),
                    )
                    .wrapping(Wrapping::None),
                )
                .height(29)
                .padding(Padding::from([0.0, 12.0]))
                .center()
                .on_press(Message::Tab(Tab::ALL[index]))
                .style(move |status| {
                    if active {
                        Appearance::filled(Color::from_rgb8(0x3F, 0x30, 0x72), 7.0).text(theme::text())
                    } else if status.hovered {
                        Appearance::filled(theme::hover_fill(), 7.0).text(theme::text())
                    } else {
                        Appearance::clear(7.0).text(theme::body())
                    }
                }),
            );
        }
        let tabs = container(segments).padding(3.5).style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x1F, 0x1E, 0x3A))),
            border: Border::default().rounded(10),
            ..container::Style::default()
        });
        let bar = row![
            container(
                label("System Monitor", typography::LABEL_STRONG.size(16.0, 22.0)).color(theme::text())
            )
            .padding(Padding {
                left: 13.0,
                ..Padding::ZERO
            }),
            container(tabs).padding(Padding {
                left: 17.0,
                ..Padding::ZERO
            }),
            iced::widget::mouse_area(container(space()).width(Length::Fill).height(TITLE_BAR))
                .on_press(Message::Window(WindowAction::Move))
                .on_double_click(Message::Window(WindowAction::ToggleMaximize)),
            window::controls(Controls::CLOSE, Message::Window),
        ]
        .align_y(Alignment::Center)
        .padding(Padding {
            right: 3.0,
            ..Padding::ZERO
        });
        column![
            container(bar)
                .width(Length::Fill)
                .height(TITLE_BAR)
                .style(|_| container::Style {
                    background: Some(Background::Color(theme::raised())),
                    border: Border {
                        radius: window::top_radius(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
            amity_ui::surfaces::separator(),
        ]
        .into()
    }

    fn cards(&self) -> Element<'_, Message> {
        let snapshot = &self.snapshot;
        let cpu_words = match snapshot.gigahertz {
            Some(speed) => format!("{} cores · {speed:.1} GHz", snapshot.cores),
            None => format!("{} cores", snapshot.cores),
        };
        let share = if snapshot.memory_total > 0 {
            snapshot.memory_used as f64 / snapshot.memory_total as f64 * 100.0
        } else {
            0.0
        };
        let network_words = match (&self.connection, self.top_network()) {
            (Some(connection), Some(top)) => format!("{connection} · mostly {top}"),
            (Some(connection), None) => connection.clone(),
            (None, Some(top)) => format!("Mostly {top}"),
            (None, None) => "No network connection".to_owned(),
        };
        let cpu: Vec<f32> = self.cpu.iter().copied().collect();
        let memory: Vec<f32> = self.memory.iter().copied().collect();
        let network: Vec<f32> = self.network.iter().copied().collect();
        let latency: Vec<f32> = self.latency.iter().copied().collect();
        let network_top = network.iter().copied().fold(64.0 * 1024.0, f32::max) * 1.15;
        // The processors' line is scaled to the last minute, at least to 10 %.
        let cpu_top = (cpu.iter().copied().fold(0.0, f32::max) * 1.4).clamp(10.0, 100.0);
        let amity = self.amity.as_ref();
        let link = match amity.map(|status| status.link) {
            Some(amityd::Link::Connected) => "Connected",
            Some(amityd::Link::Offline) => "Offline",
            Some(amityd::Link::SignedOut) => "Signed out",
            None => "",
        };
        let tasks = match self.tasks_running() {
            0 => "no tasks running".to_owned(),
            1 => "1 task running".to_owned(),
            many => format!("{many} tasks running"),
        };
        let latency_words = amity
            .and_then(|status| status.response_time)
            .map_or_else(|| "—".to_owned(), |time| format!("{} ms", time.as_millis()));
        row![
            card(
                None,
                "CPU",
                format!("{:.0}%", snapshot.cpu),
                Chart {
                    values: &[],
                    top: 100.0,
                    line: Color::from_rgb8(0xA7, 0x8B, 0xFA),
                    fill: None
                },
                cpu,
                cpu_top,
                Some(Color::from_rgb8(0x2D, 0x27, 0x54)),
                cpu_words,
                false
            ),
            card(
                None,
                "Memory",
                gigabytes(snapshot.memory_used),
                Chart {
                    values: &[],
                    top: 0.0,
                    line: Color::from_rgb8(0x60, 0xA5, 0xFA),
                    fill: None
                },
                memory,
                snapshot.memory_total as f32,
                Some(Color::from_rgb8(0x1F, 0x2B, 0x58)),
                format!("of {} · {share:.0}%", gigabytes(snapshot.memory_total)),
                false
            ),
            card(
                None,
                "Network",
                rate(snapshot.network),
                Chart {
                    values: &[],
                    top: 0.0,
                    line: Color::from_rgb8(0x67, 0xE8, 0xF9),
                    fill: None
                },
                network,
                network_top,
                Some(Color::from_rgb8(0x1A, 0x33, 0x4C)),
                network_words,
                false
            ),
            card(
                Some(emblem(15.0).into()),
                "Amity Cloud",
                latency_words,
                Chart {
                    values: &[],
                    top: 0.0,
                    line: Color::from_rgb8(0x4A, 0xDE, 0x80),
                    fill: None
                },
                latency.clone(),
                latency.iter().copied().fold(1.0, f32::max) * 2.0,
                None,
                format!("{link} · {tasks}"),
                true
            ),
        ]
        .spacing(CARD_GAP)
        .into()
    }

    /// The process that uses most of the network, when it uses most of it.
    fn top_network(&self) -> Option<String> {
        let all: f64 = self
            .snapshot
            .processes
            .iter()
            .filter_map(|process| process.network)
            .sum();
        let top = self
            .snapshot
            .processes
            .iter()
            .filter(|process| process.network.is_some())
            .max_by(|a, b| a.network.unwrap_or(0.0).total_cmp(&b.network.unwrap_or(0.0)))?;
        (all > 1024.0 && top.network.unwrap_or(0.0) / all > 0.5).then(|| self.describe(top).name)
    }

    /// The processes: the busiest few in the overview, all of them (sortable) on their tab.
    fn table(&self, all: bool) -> Element<'_, Message> {
        let heading = |words: &'static str, sort: Option<Sort>, width: Length| {
            let shown = label(
                words.to_uppercase(),
                typography::CAPTION.weight(600).size(12.5, 16.0),
            )
            .color(if sort.is_some() && sort == Some(self.sort) && all {
                theme::text()
            } else {
                theme::muted()
            });
            let element: Element<'_, Message> = match sort.filter(|_| all) {
                Some(sort) => pressable(shown)
                    .on_press(Message::Sort(sort))
                    .style(|_| Appearance::clear(4.0))
                    .into(),
                None => shown.into(),
            };
            container(element).width(width)
        };
        let header = container(
            row![
                heading("Process", Some(Sort::Name), Length::Fixed(CPU_X - 18.0)),
                heading("CPU", Some(Sort::Cpu), Length::Fixed(MEMORY_X - CPU_X)),
                heading("Memory", Some(Sort::Memory), Length::Fixed(NETWORK_X - MEMORY_X)),
                heading(
                    "Network",
                    Some(Sort::Network),
                    Length::Fixed(STARTED_X - NETWORK_X)
                ),
                heading("Started by", None, Length::Fill),
            ]
            .align_y(Alignment::Center),
        )
        .height(HEADER)
        .padding(Padding {
            left: 18.0,
            ..Padding::ZERO
        })
        .align_y(iced::alignment::Vertical::Center);
        let processes = self.sorted(if all { self.sort } else { Sort::Cpu });
        let shown: Vec<&Process> = if all {
            processes
        } else {
            processes.into_iter().take(OVERVIEW_ROWS).collect()
        };
        let mut rows: Column<'_, Message> = column![];
        for process in shown {
            rows = rows.push(line_of(ROW_LINE)).push(self.process_row(process, all));
        }
        let list: Element<'_, Message> = if all {
            scrollable(rows)
                .style(amity_ui::scroll::style)
                .height(Length::Fill)
                .into()
        } else {
            container(rows).height(Length::Fill).into()
        };
        let tasks = self.tasks_running();
        let mut footer = row![
            container(space().width(10).height(10)).style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0x43, 0x2F, 0x7E))),
                border: Border::default().rounded(2),
                ..container::Style::default()
            }),
            label(
                "Highlighted rows were started by Amity",
                typography::BODY.size(14.0, 20.0)
            )
            .color(theme::muted()),
        ]
        .spacing(9)
        .align_y(Alignment::Center);
        if let Some(notice) = &self.notice {
            footer = footer
                .push(label(format!("· {notice}"), typography::BODY.size(14.0, 20.0)).color(theme::body()));
        }
        footer = footer.push(space().width(Length::Fill));
        if all && self.selected.is_some() {
            footer = footer.push(outline_button("End process", theme::text(), Some(Message::End)));
        }
        footer = footer.push(outline_button(
            "Stop all Amity tasks",
            STOP,
            (tasks > 0).then_some(Message::StopTasks),
        ));
        let footer = container(footer)
            .height(FOOTER)
            .padding(Padding {
                left: 18.0,
                right: 21.0,
                ..Padding::ZERO
            })
            .align_y(iced::alignment::Vertical::Center);
        container(column![header, list, line_of(ROW_LINE), footer])
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(1)
            .style(|_| container::Style {
                background: Some(Background::Color(CARD)),
                border: Border {
                    color: CARD_EDGE,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn process_row(&self, process: &Process, selectable: bool) -> Element<'_, Message> {
        let described = self.describe(process);
        let words = typography::BODY.size(15.0, 20.0);
        let mut name = row![container(described.symbol.view()).width(12).center_x(12)]
            .spacing(13.5)
            .align_y(Alignment::Center);
        name = name.push(if described.mono {
            label(described.name.clone(), typography::CODE.size(14.5, 20.0))
                .color(theme::text())
                .wrapping(Wrapping::None)
        } else {
            label(described.name.clone(), words)
                .color(theme::text())
                .wrapping(Wrapping::None)
        });
        if let Some(note) = described.note {
            name = name.push(label(note, typography::BODY.size(13.5, 18.0)).color(theme::muted()));
        }
        let started: Element<'_, Message> = match &process.started_by {
            StartedBy::You => label("You", words).color(theme::text()).into(),
            StartedBy::System => label("System", words).color(theme::text()).into(),
            StartedBy::Amity(workspace) => row![
                emblem(14.0),
                label(format!("Amity · {workspace}"), words).color(AMITY_WORDS)
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into(),
        };
        let network = process.network.map_or_else(
            || "—".to_owned(),
            |rate| format!("{:.1} MB/s", rate / 1_000_000.0).replace(".0 MB/s", " MB/s"),
        );
        let cells = row![
            container(name).width(CPU_X - 21.0).clip(true),
            container(label(format!("{:.1}%", process.cpu), words).color(theme::text()))
                .width(MEMORY_X - CPU_X),
            container(label(memory_words(process.memory), words).color(theme::text()))
                .width(NETWORK_X - MEMORY_X),
            container(label(network, words).color(theme::text())).width(STARTED_X - NETWORK_X),
            started,
        ]
        .align_y(Alignment::Center);
        let amity = matches!(process.started_by, StartedBy::Amity(_));
        let chosen = selectable && self.selected == Some(process.pid);
        let mut line = pressable(cells)
            .width(Length::Fill)
            .height(ROW)
            .padding(Padding {
                left: 21.0,
                ..Padding::ZERO
            })
            .align_y(iced::alignment::Vertical::Center)
            .style(move |status| {
                if chosen {
                    Appearance::filled(theme::selection_strong(), 0.0)
                } else if amity {
                    Appearance::filled(AMITY_ROW, 0.0)
                } else if status.hovered {
                    Appearance::filled(theme::hover_fill(), 0.0)
                } else {
                    Appearance::clear(0.0)
                }
            });
        if selectable {
            line = line.on_press(Message::Select(process.pid));
        }
        line.into()
    }

    fn network_view(&self) -> Element<'_, Message> {
        let words = typography::BODY.size(15.0, 20.0);
        let heading = |words: &'static str, width: f32| {
            container(
                label(
                    words.to_uppercase(),
                    typography::CAPTION.weight(600).size(12.5, 16.0),
                )
                .color(theme::muted()),
            )
            .width(width)
        };
        let mut list = column![row![
            heading("Interface", 300.0),
            heading("Receiving", 220.0),
            heading("Sending", 220.0),
            heading("Received", 220.0),
            heading("Sent", 200.0)
        ]
        .height(HEADER)
        .align_y(Alignment::Center)];
        for interface in self
            .snapshot
            .interfaces
            .iter()
            .filter(|interface| interface.name != "lo")
        {
            list = list.push(line_of(ROW_LINE)).push(
                row![
                    container(
                        label(interface.name.clone(), typography::CODE.size(14.5, 20.0)).color(theme::text())
                    )
                    .width(300),
                    container(label(rate(interface.received), words).color(theme::text())).width(220),
                    container(label(rate(interface.sent), words).color(theme::text())).width(220),
                    container(label(bytes_words(interface.received_total), words).color(theme::body()))
                        .width(220),
                    label(bytes_words(interface.sent_total), words).color(theme::body()),
                ]
                .height(ROW)
                .align_y(Alignment::Center),
            );
        }
        list = list
            .push(space().height(24))
            .push(
                label(
                    "Processes using the network (TCP)",
                    typography::LABEL_STRONG.size(15.0, 20.0),
                )
                .color(theme::text()),
            )
            .push(space().height(6));
        let mut users: Vec<&Process> = self
            .snapshot
            .processes
            .iter()
            .filter(|process| process.network.unwrap_or(0.0) > 0.0)
            .collect();
        users.sort_by(|a, b| b.network.unwrap_or(0.0).total_cmp(&a.network.unwrap_or(0.0)));
        if users.is_empty() {
            list = list
                .push(label("No process of yours is sending or receiving now.", words).color(theme::muted()));
        }
        for process in users.into_iter().take(10) {
            list = list
                .push(line_of(ROW_LINE))
                .push(self.process_row(process, false));
        }
        panel(
            scrollable(container(list).padding(Padding {
                left: 19.5,
                right: 19.5,
                top: 4.0,
                bottom: 12.0,
            }))
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into(),
        )
    }

    fn activity_view(&self) -> Element<'_, Message> {
        let lines: Vec<String> = amityd::ActivityLog::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| text.lines().rev().take(200).map(str::to_owned).collect())
            .unwrap_or_default();
        let source = match self.amity.as_ref().map(|status| status.source) {
            Some(amityd::Source::Cloud) => "Amity Cloud",
            Some(amityd::Source::StandIn) => "Amity Cloud's stand-in (Amity Cloud is not available yet)",
            None => "",
        };
        let mut list = column![
            label(
                "What this computer sent to Amity, newest first",
                typography::LABEL_STRONG.size(15.0, 20.0)
            )
            .color(theme::text()),
            label(
                format!("Answered by {source}. The words of requests are not kept, only how long they were."),
                typography::BODY.size(14.0, 20.0)
            )
            .color(theme::muted()),
            space().height(10),
        ]
        .spacing(4);
        if lines.is_empty() {
            list = list.push(
                label(
                    "Nothing was sent to Amity yet.",
                    typography::BODY.size(15.0, 20.0),
                )
                .color(theme::muted()),
            );
        }
        for entry in lines {
            list = list.push(line_of(ROW_LINE)).push(
                container(label(entry, typography::CODE.size(13.5, 20.0)).color(theme::body()))
                    .padding(Padding::from([10.0, 0.0])),
            );
        }
        panel(
            scrollable(container(list).padding(Padding {
                left: 19.5,
                right: 19.5,
                top: 16.0,
                bottom: 12.0,
            }))
            .style(amity_ui::scroll::style)
            .height(Length::Fill)
            .into(),
        )
    }

    /// For the tests: what the window shows of itself, written to the file
    /// `AMITY_MONITOR_STATE_FILE` names after every change.
    fn write_state(&self) {
        let Some(path) = std::env::var_os("AMITY_MONITOR_STATE_FILE").filter(|path| !path.is_empty()) else {
            return;
        };
        let rows: Vec<serde_json::Value> = self
            .sorted(Sort::Cpu)
            .into_iter()
            .map(|process| {
                let described = self.describe(process);
                serde_json::json!({
                    "pid": process.pid,
                    "name": described.name,
                    "cpu": process.cpu,
                    "memory": process.memory,
                    "network": process.network,
                    "started_by": match &process.started_by { StartedBy::You => "You".to_owned(), StartedBy::System => "System".to_owned(), StartedBy::Amity(workspace) => format!("Amity · {workspace}") },
                    "task_root": process.task_root,
                })
            })
            .collect();
        let state = serde_json::json!({
            "tab": self.tab.name(),
            "samples": self.cpu.len(),
            "cpu": self.snapshot.cpu,
            "cores": self.snapshot.cores,
            "memory_used": self.snapshot.memory_used,
            "memory_total": self.snapshot.memory_total,
            "network": self.snapshot.network,
            "interfaces": self.snapshot.interfaces.iter().map(|interface| interface.name.clone()).collect::<Vec<_>>(),
            "connection": self.connection,
            "tasks": self.tasks_running(),
            "processes": rows,
            "selected": self.selected,
            "sort": format!("{:?}", self.sort),
            "notice": self.notice,
        });
        let path = std::path::PathBuf::from(path);
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, state.to_string()).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// A process's picture in the table.
#[derive(Clone, Copy, Debug)]
enum Symbol {
    Art(Art),
    Command,
    Square,
    Amity,
    Dot,
}

impl Symbol {
    fn view<'a>(self) -> Element<'a, Message> {
        match self {
            Symbol::Art(drawing) => art(drawing, 16.0).into(),
            Symbol::Command => icon(Icon::Terminal, 13.0, theme::body()).into(),
            Symbol::Square => icon(Icon::Square, 14.0, theme::body()).into(),
            Symbol::Amity => emblem(15.0).into(),
            Symbol::Dot => amity_ui::controls::dot(Color::from_rgb8(0x63, 0x66, 0xF1), 13.0).into(),
        }
    }
}

struct Described {
    name: String,
    note: Option<String>,
    mono: bool,
    symbol: Symbol,
}

/// A card of the overview: its title, value, chart and words.
#[allow(clippy::too_many_arguments)]
fn card<'a>(
    mark: Option<Element<'a, Message>>,
    title: &'a str,
    value: String,
    style: Chart<'static>,
    values: Vec<f32>,
    top: f32,
    fill: Option<Color>,
    words: String,
    amity: bool,
) -> Element<'a, Message> {
    let mut heading = row![].spacing(8).align_y(Alignment::Center);
    if let Some(mark) = mark {
        heading = heading.push(mark);
    }
    heading = heading.push(label(title, typography::BODY.size(14.5, 20.0)).color(if amity {
        theme::body()
    } else {
        theme::muted()
    }));
    let line = style.line;
    let chart = canvas(OwnedChart {
        values,
        top,
        line,
        fill,
    })
    .width(Length::Fill)
    .height(44);
    container(column![
        row![
            heading,
            space().width(Length::Fill),
            label(value, typography::DISPLAY.size(24.0, 30.0))
                .color(theme::text())
                .wrapping(Wrapping::None)
        ]
        .align_y(Alignment::Center),
        space().height(17),
        chart,
        space().height(Length::Fill),
        label(words, typography::BODY.size(14.0, 18.0))
            .color(theme::muted())
            .wrapping(Wrapping::None),
    ])
    .width(Length::Fill)
    .height(CARD_HEIGHT)
    .padding(Padding {
        top: 17.0,
        right: 17.0,
        bottom: 15.0,
        left: 16.5,
    })
    .style(move |_| container::Style {
        background: Some(Background::Color(CARD)),
        border: Border {
            color: if amity { AMITY_EDGE } else { CARD_EDGE },
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// A chart that holds its values (the card's view outlives no borrow).
struct OwnedChart {
    values: Vec<f32>,
    top: f32,
    line: Color,
    fill: Option<Color>,
}

impl canvas::Program<Message> for OwnedChart {
    type State = ();

    fn draw(
        &self,
        state: &(),
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        <Chart<'_> as canvas::Program<Message>>::draw(
            &Chart {
                values: &self.values,
                top: self.top,
                line: self.line,
                fill: self.fill,
            },
            state,
            renderer,
            theme,
            bounds,
            cursor,
        )
    }
}

fn panel(content: Element<'_, Message>) -> Element<'_, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(|_| container::Style {
            background: Some(Background::Color(CARD)),
            border: Border {
                color: CARD_EDGE,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn outline_button(words: &'static str, ink: Color, press: Option<Message>) -> Element<'static, Message> {
    let enabled = press.is_some();
    pressable(label(words, typography::BODY.weight(500).size(14.0, 20.0)).color(ink))
        .height(33)
        .padding(Padding::from([0.0, 13.5]))
        .center()
        .on_press_maybe(press)
        .style(move |status| {
            let mut look = Appearance {
                background: (status.hovered && enabled)
                    .then_some(Background::Color(Color { a: 0.08, ..ink })),
                border: Border {
                    color: Color { a: 0.55, ..ink },
                    width: 1.0,
                    radius: 9.0.into(),
                },
                ..Appearance::clear(9.0)
            };
            if !enabled {
                look.opacity = 0.5;
            }
            look
        })
        .into()
}

fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

fn line_of<'a>(color: Color) -> Element<'a, Message> {
    container(space().height(1).width(Length::Fill))
        .style(move |_| filled(color))
        .into()
}

fn gigabytes(bytes: u64) -> String {
    let value = bytes as f64 / 1_073_741_824.0;
    if value >= 10.0 {
        format!("{value:.1} GB")
    } else {
        format!("{value:.1} GB")
    }
}

fn memory_words(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1_048_576.0;
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{megabytes:.0} MB")
    }
}

fn bytes_words(bytes: u64) -> String {
    let value = bytes as f64;
    if value >= 1_073_741_824.0 {
        format!("{:.1} GB", value / 1_073_741_824.0)
    } else if value >= 1_048_576.0 {
        format!("{:.1} MB", value / 1_048_576.0)
    } else {
        format!("{:.0} KB", value / 1024.0)
    }
}

/// A rate: bytes a second in KB/s or MB/s.
fn rate(bytes: f64) -> String {
    if bytes >= 1_000_000.0 {
        format!("{:.1} MB/s", bytes / 1_000_000.0)
    } else {
        format!("{:.0} KB/s", bytes / 1000.0)
    }
}

/// The name of NetworkManager's active connection (not the loopback), if any.
fn active_connection() -> Option<String> {
    let output = std::process::Command::new("nmcli")
        .args(["-t", "-f", "NAME,TYPE", "connection", "show", "--active"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.lines()
        .map(amity_net::fields)
        .find(|fields| {
            fields.get(1).is_some_and(|kind| kind != "loopback")
                && fields.first().is_some_and(|name| !name.is_empty())
        })
        .and_then(|fields| fields.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_rates_in_words() {
        assert_eq!(memory_words(820 * 1_048_576), "820 MB");
        assert_eq!(memory_words(2_040_109_465), "1.9 GB");
        assert_eq!(rate(2_400_000.0), "2.4 MB/s");
        assert_eq!(rate(12_000.0), "12 KB/s");
        assert_eq!(gigabytes(21_045_339_750), "19.6 GB");
    }
}
