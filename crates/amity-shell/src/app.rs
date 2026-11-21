//! Shell state and behaviour.

use std::path::PathBuf;

use amity_apps::{DesktopEntry, Launcher};
use amity_config::{Appearance, Settings as _, TaskbarPosition, Wallpaper};
use amity_ipc::{
    CompositorMessage, GlassBlur, GlassRegion, GlassShadow, ShellMessage, SwitcherState, WindowInfo,
};
use amity_ui::theme;
use chrono::{DateTime, Local};
use iced::{
    event,
    futures::{channel::mpsc, SinkExt, Stream, StreamExt},
    keyboard::{self, key::Named, Key},
    widget::{image, mouse_area, responsive, space},
    window, Color, Element, Subscription, Task, Theme,
};
use iced_layershell::{
    reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption},
    to_layer_message,
};

use crate::{
    channel,
    fixture::{self, Fixture},
    logic::{application_name, initials, move_selection, power_command, real_name, task_action, task_order},
    model::{
        Agent, AgentKind, AppButton, DesktopItem, Mark, Picture, PowerChoice, PowerDialog, Press, Sections,
        Status, Taskbar, Toast,
    },
    surface::{
        background::{self, Backdrop},
        overlay, power, taskbar, toast,
    },
};

/// Launcher results shown at once (shell-behaviour.md §3.4).
pub const LAUNCHER_ROWS: usize = 8;
/// Longest launcher query, in characters (§3.3).
pub const QUERY_LIMIT: usize = 80;
/// Widget id of the launcher's search field.
pub const QUERY_ID: &str = "launcher-query";

const DEFAULT_WALLPAPER: &str = "/usr/share/amityos/wallpapers/amity-default.png";
/// Gap between the taskbar and the left and right screen edges, and the bottom edge.
const TASKBAR_SIDE_MARGIN: i32 = amity_ui::tokens::metric::TASKBAR_SIDE_MARGIN as i32;
const TASKBAR_BOTTOM_MARGIN: i32 = amity_ui::tokens::metric::TASKBAR_BOTTOM_MARGIN as i32;

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// Something arrived from the compositor.
    Channel(channel::Event),
    /// The minute changed.
    Tick,
    /// Time to look whether the settings changed.
    SettingsTick,
    /// The pointer reached the screen edge behind which the taskbar hides.
    RevealTaskbar,
    /// The pointer left the taskbar.
    TaskbarLeft,
    SurfaceOpened(window::Id),
    SurfaceClosed(window::Id),
    /// A taskbar application button was pressed, by its position.
    AppPressed(usize),
    ToggleLauncher,
    CloseLauncher,
    /// A tile of the power dialog was chosen.
    PowerChoose(PowerChoice),
    PowerConfirm,
    PowerCancel,
    /// "Save" of the unsaved application in row N of the power dialog.
    PowerSave(usize),
    /// The command of the power dialog ended; the text says what went wrong, if anything.
    PowerDone(String),
    Query(String),
    /// Enter in the search field.
    Submit,
    /// A launcher result was chosen, by its position in the result list.
    Activate(usize),
    /// A key press that no widget used, on the given surface.
    Key(window::Id, Key),
    /// A desktop item was pressed, by its position.
    DesktopItemPressed(usize),
    /// An action button of a notification: its id and the action's key.
    ToastAction(u32, String),
}

pub struct Shell {
    /// Whether the compositor gave us a channel.
    connected: bool,
    /// Windows in most-recently-used order, as the compositor reports them.
    pub windows: Vec<WindowInfo>,
    pub focused: Option<u64>,
    pub switcher: Option<SwitcherState>,

    taskbar: window::Id,
    launcher: Option<window::Id>,
    switcher_surface: Option<window::Id>,
    power_surface: Option<window::Id>,
    /// The power dialog while it is open.
    power: Option<PowerDialog>,
    /// When the shell, and with it the session, started.
    started: DateTime<Local>,
    toast_surface: Option<window::Id>,

    /// Installed applications, reloaded each time the launcher opens.
    pub catalogue: Vec<DesktopEntry>,
    pub query: String,
    /// Indices into `catalogue` matching `query`, best first.
    pub results: Vec<usize>,
    pub selected: usize,
    /// Why the last launch failed, shown in the launcher.
    pub launch_error: Option<String>,
    app_launcher: Launcher,

    pub now: DateTime<Local>,
    backdrop: Backdrop,
    /// Settings > Appearance, and when its file was last seen to change.
    appearance: Appearance,
    appearance_stamp: Option<std::time::SystemTime>,
    /// The taskbar is off screen (auto-hide).
    taskbar_hidden: bool,
    /// The pointer brought the hidden taskbar back and is still on it.
    taskbar_revealed: bool,
    /// The strip at the screen edge that brings the hidden taskbar back.
    reveal_strip: Option<window::Id>,
    /// When old items were last cleared from the trash.
    trash_checked: Option<std::time::Instant>,
    /// The state of a design reference, shown instead of the system's (verification only).
    fixture: Option<Fixture>,
    /// The taskbar as shown: rebuilt whenever something it shows changes.
    bar: Taskbar,
    desktop: Vec<DesktopItem>,
    toasts: Vec<Toast>,
}

/// What a wallpaper setting shows. A missing image file falls back to the ground colour.
fn backdrop_for(wallpaper: &Wallpaper) -> Backdrop {
    let image = |path: PathBuf| {
        if path.is_file() {
            Backdrop::Image(image::Handle::from_path(path))
        } else {
            Backdrop::Color(theme::ground())
        }
    };
    match wallpaper {
        Wallpaper::Default => image(
            std::env::var_os("AMITY_WALLPAPER")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_WALLPAPER)),
        ),
        Wallpaper::Image { path } => image(path.clone()),
        Wallpaper::Solid { color } => {
            let value = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0x07071A);
            Backdrop::Color(Color::from_rgb8(
                (value >> 16) as u8,
                (value >> 8) as u8,
                value as u8,
            ))
        }
    }
}

/// Whether the taskbar hides: the setting is on and the focused window is maximized.
pub fn should_hide_taskbar(auto_hide: bool, windows: &[WindowInfo], focused: Option<u64>) -> bool {
    auto_hide
        && windows
            .iter()
            .any(|window| Some(window.id) == focused && window.maximized && !window.minimized)
}

/// Where the taskbar surface sits: anchor, margin (top, right, bottom, left) and the
/// space it reserves. Hidden, it is moved beyond its edge and reserves nothing.
pub fn taskbar_placement(position: TaskbarPosition, hidden: bool) -> (Anchor, (i32, i32, i32, i32), i32) {
    let side = TASKBAR_SIDE_MARGIN;
    let (edge, zone) = if hidden {
        (-(taskbar::HEIGHT as i32) - 8, 0)
    } else {
        (TASKBAR_BOTTOM_MARGIN, taskbar::HEIGHT as i32)
    };
    match position {
        TaskbarPosition::Bottom => (
            Anchor::Bottom | Anchor::Left | Anchor::Right,
            (0, side, edge, side),
            zone,
        ),
        TaskbarPosition::Top => (
            Anchor::Top | Anchor::Left | Anchor::Right,
            (edge, side, 0, side),
            zone,
        ),
    }
}

/// A tick at every minute boundary, for the clock.
fn minute_ticks() -> impl Stream<Item = Message> {
    iced::stream::channel(1, |mut output: mpsc::Sender<Message>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("clock".into())
            .spawn(move || loop {
                let into_minute = u64::from(chrono::Timelike::second(&Local::now()));
                std::thread::sleep(std::time::Duration::from_secs(60 - into_minute.min(59)));
                if sender.unbounded_send(()).is_err() {
                    break;
                }
            });
        if spawned.is_ok() {
            while receiver.next().await.is_some() {
                if output.send(Message::Tick).await.is_err() {
                    break;
                }
            }
        }
        std::future::pending::<()>().await;
    })
}

fn surface_keys(event: iced::Event, status: event::Status, id: window::Id) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => match key {
            // Enter is handled by the search field when it has focus.
            Key::Named(Named::Enter) if status == event::Status::Captured => None,
            Key::Named(
                Named::Escape
                | Named::ArrowDown
                | Named::ArrowUp
                | Named::ArrowLeft
                | Named::ArrowRight
                | Named::Enter,
            ) => Some(Message::Key(id, key)),
            _ => None,
        },
        _ => None,
    }
}

/// The picture of the application a window belongs to: its installed icon, or initials.
fn window_picture(window: &WindowInfo, catalogue: &[DesktopEntry]) -> Picture {
    let wanted = window.app_id.to_lowercase();
    let entry = catalogue.iter().find(|entry| {
        entry.id.to_lowercase() == wanted
            || entry
                .startup_wm_class
                .as_ref()
                .is_some_and(|class| class.to_lowercase() == wanted)
    });
    entry
        .and_then(|entry| entry.icon.as_deref())
        .and_then(amity_apps::find_icon)
        .map(Picture::File)
        .unwrap_or_else(|| Picture::Initials(initials(&application_name(&window.app_id, catalogue))))
}

/// The taskbar of a running session: one button per window in creation order, the
/// clock, and the parts whose services exist. Parts without a service are not shown.
pub fn session_taskbar(
    windows: &[WindowInfo],
    focused: Option<u64>,
    catalogue: &[DesktopEntry],
    now: DateTime<Local>,
    appearance: &Appearance,
) -> Taskbar {
    let apps = task_order(windows)
        .into_iter()
        .map(|window| AppButton {
            name: application_name(&window.app_id, catalogue),
            picture: window_picture(window, catalogue),
            mark: if focused == Some(window.id) && !window.minimized {
                Mark::Active
            } else {
                Mark::Running
            },
            press: Press::Window(window.id),
        })
        .collect();
    Taskbar {
        sections: Sections {
            // Shown once the services behind them exist.
            agent: false,
            status: false,
            workspace: false,
            prompt: appearance.show_prompt,
            ..Sections::FULL
        },
        apps,
        agent: Agent {
            kind: AgentKind::Stopped,
            detail: "offline".to_owned(),
        },
        status: Status::default(),
        workspace: "Personal".to_owned(),
        time: now.format("%H:%M").to_string(),
        date: now.format("%a %-d %b").to_string(),
        icon_scale: appearance.icon_size.factor(),
    }
}

impl Shell {
    pub fn boot(connected: bool) -> (Self, Task<Message>) {
        let fixture = std::env::var(fixture::FIXTURE_ENV)
            .ok()
            .and_then(|name| fixture::load(&name));
        let taskbar = window::Id::unique();
        let catalogue = amity_apps::installed_applications();
        let now = Local::now();
        // A design fixture is shown with the default settings, whatever the user's are.
        let (appearance, appearance_stamp) = if fixture.is_some() {
            (Appearance::default(), None)
        } else {
            (Appearance::load(), Appearance::stamp())
        };
        theme::set_accent(amity_ui::tokens::Accent::from_name(&appearance.accent).unwrap_or_default());
        theme::set_glass_opacity(appearance.glass_opacity());
        let mut shell = Shell {
            connected,
            windows: Vec::new(),
            focused: None,
            switcher: None,
            taskbar,
            launcher: None,
            switcher_surface: None,
            power_surface: None,
            power: None,
            started: now,
            toast_surface: None,
            bar: session_taskbar(&[], None, &catalogue, now, &appearance),
            catalogue,
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            launch_error: None,
            app_launcher: Launcher::detect(),
            now,
            backdrop: backdrop_for(&appearance.wallpaper),
            appearance,
            appearance_stamp,
            taskbar_hidden: false,
            taskbar_revealed: false,
            reveal_strip: None,
            trash_checked: None,
            desktop: Vec::new(),
            toasts: Vec::new(),
            fixture,
        };
        if let Some(fixture) = &shell.fixture {
            shell.bar = fixture.taskbar.clone();
            shell.desktop = fixture.desktop.clone();
            shell.toasts = fixture.toasts.clone();
            shell.power = fixture.power.clone();
        }
        let (anchor, margin, zone) = taskbar_placement(shell.appearance.taskbar_position, false);
        let open_taskbar = Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((0, taskbar::HEIGHT)),
                layer: Layer::Top,
                anchor,
                exclusive_zone: Some(zone),
                margin: Some(margin),
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-taskbar".to_owned()),
            },
            id: taskbar,
        });
        // The bar is glass over its whole surface.
        channel::send(&ShellMessage::Glass {
            namespace: "amity-taskbar".to_owned(),
            regions: vec![GlassRegion {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                radius: amity_ui::tokens::radius::TASKBAR as u16,
                shadow: GlassShadow::Toast,
                blur: GlassBlur::Panel,
            }],
        });
        let toasts = shell.sync_toast_surface();
        let power = if shell.power.is_some() {
            shell.open_power()
        } else {
            Task::none()
        };
        (shell, Task::batch([open_taskbar, toasts, power]))
    }

    pub fn namespace() -> String {
        "amity-desktop".to_owned()
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: theme::body(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(channel::events).map(Message::Channel),
            Subscription::run(minute_ticks),
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::SettingsTick),
            window::open_events().map(Message::SurfaceOpened),
            window::close_events().map(Message::SurfaceClosed),
            event::listen_with(surface_keys),
        ])
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        if id == self.taskbar {
            mouse_area(taskbar::view(&self.bar))
                .on_exit(Message::TaskbarLeft)
                .into()
        } else if Some(id) == self.reveal_strip {
            mouse_area(space().width(iced::Length::Fill).height(iced::Length::Fill))
                .on_enter(Message::RevealTaskbar)
                .into()
        } else if Some(id) == self.power_surface {
            match &self.power {
                Some(dialog) => power::view(dialog),
                None => space().into(),
            }
        } else if Some(id) == self.launcher {
            overlay::launcher(self)
        } else if Some(id) == self.switcher_surface {
            overlay::switcher(self)
        } else if Some(id) == self.toast_surface {
            toast::view(&self.toasts)
        } else {
            let dimmed = match &self.fixture {
                Some(fixture) => fixture.dimmed,
                None => self.windows.iter().any(|window| !window.minimized),
            };
            let fixed_rows = self.fixture.is_some().then_some(6);
            let icon_scale = self.appearance.icon_size.factor();
            // The taskbar and its margin are not part of the desktop's grid.
            let reserved = (taskbar::HEIGHT as i32 + TASKBAR_BOTTOM_MARGIN) as f32;
            let top_inset = match self.appearance.taskbar_position {
                TaskbarPosition::Top => reserved,
                TaskbarPosition::Bottom => 0.0,
            };
            responsive(move |size| {
                let rows = fixed_rows.unwrap_or_else(|| background::rows_for(size.height - reserved));
                background::view(&self.backdrop, &self.desktop, rows, dimmed, icon_scale, top_inset)
            })
            .into()
        }
    }

    /// The application a result row stands for.
    pub fn result(&self, row: usize) -> Option<&DesktopEntry> {
        self.results.get(row).and_then(|&index| self.catalogue.get(index))
    }

    /// Rebuilds the taskbar from the session's state. A fixture keeps its own.
    fn refresh_taskbar(&mut self) {
        if self.fixture.is_none() {
            self.bar = session_taskbar(
                &self.windows,
                self.focused,
                &self.catalogue,
                self.now,
                &self.appearance,
            );
        }
    }

    /// Once an hour: deletes what has been in the trash longer than Settings > Storage
    /// allows. The work happens on its own thread.
    fn clear_old_trash(&mut self) {
        const EVERY: std::time::Duration = std::time::Duration::from_secs(3600);
        if self.trash_checked.is_some_and(|last| last.elapsed() < EVERY) {
            return;
        }
        self.trash_checked = Some(std::time::Instant::now());
        let stored = <amity_config::Storage as amity_config::Settings>::read();
        if let Err(error) = &stored {
            eprintln!("amity-shell: the storage settings cannot be read, the trash is left alone: {error}");
        }
        let Some(days) = amity_config::Storage::purge_days(stored) else {
            return;
        };
        // Without a home directory there is no trash to look in.
        let Some(home) = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute() && home.parent().is_some())
        else {
            return;
        };
        let _ = std::thread::Builder::new().name("trash".into()).spawn(move || {
            let trash = amity_fs::trash::home_trash(&home);
            let deleted =
                amity_fs::trash::purge_older_than(&trash, i64::from(days), Local::now().naive_local());
            if deleted > 0 {
                eprintln!("amity-shell: deleted {deleted} items that were in the trash for {days} days");
            }
        });
    }

    /// Applies the appearance settings after they were loaded or changed.
    fn apply_appearance(&mut self) -> Task<Message> {
        theme::set_accent(amity_ui::tokens::Accent::from_name(&self.appearance.accent).unwrap_or_default());
        theme::set_glass_opacity(self.appearance.glass_opacity());
        self.backdrop = backdrop_for(&self.appearance.wallpaper);
        self.refresh_taskbar();
        Task::batch([self.place_taskbar(true), self.sync_toast_surface()])
    }

    /// Shows or hides the taskbar as the settings and the focused window ask, and puts
    /// it at its edge. `force` sends the placement even when nothing changed here.
    fn place_taskbar(&mut self, force: bool) -> Task<Message> {
        let wanted = should_hide_taskbar(self.appearance.taskbar_auto_hide, &self.windows, self.focused)
            && !self.taskbar_revealed;
        if wanted == self.taskbar_hidden && !force {
            return Task::none();
        }
        self.taskbar_hidden = wanted;
        let position = self.appearance.taskbar_position;
        let (anchor, margin, zone) = taskbar_placement(position, wanted);
        // Brought back over a maximized window, the bar must not push the window aside.
        let zone = if self.taskbar_revealed { 0 } else { zone };
        let id = self.taskbar;
        let mut tasks = vec![
            Task::done(Message::AnchorChange { id, anchor }),
            Task::done(Message::MarginChange { id, margin }),
            Task::done(Message::ExclusiveZoneChange { id, zone_size: zone }),
        ];
        // While the bar is hidden, a strip at its edge waits for the pointer.
        let needs_strip = wanted || self.taskbar_revealed;
        match (needs_strip, self.reveal_strip) {
            (true, None) => {
                let strip = window::Id::unique();
                self.reveal_strip = Some(strip);
                tasks.push(Task::done(Message::NewLayerShell {
                    settings: NewLayerShellSettings {
                        size: Some((0, 2)),
                        layer: Layer::Overlay,
                        anchor,
                        exclusive_zone: Some(0),
                        margin: None,
                        keyboard_interactivity: KeyboardInteractivity::None,
                        output_option: OutputOption::Active,
                        events_transparent: false,
                        namespace: Some("amity-taskbar-edge".to_owned()),
                    },
                    id: strip,
                }));
            }
            (false, Some(strip)) => {
                self.reveal_strip = None;
                tasks.push(Task::done(Message::RemoveWindow(strip)));
            }
            _ => {}
        }
        Task::batch(tasks)
    }

    /// Opens, resizes or closes the notification surface to fit the toasts.
    fn sync_toast_surface(&mut self) -> Task<Message> {
        let height = toast::stack_height(&self.toasts).ceil() as u32;
        // Each card is a glass rectangle of the surface.
        let mut top = 0.0;
        let regions = self
            .toasts
            .iter()
            .map(|card| {
                let region = GlassRegion {
                    x: 0,
                    y: top as i32,
                    width: toast::WIDTH as i32,
                    height: toast::height_of(card) as i32,
                    radius: amity_ui::tokens::radius::WINDOW as u16,
                    shadow: GlassShadow::Toast,
                    blur: GlassBlur::Panel,
                };
                top += toast::height_of(card) + toast::GAP;
                region
            })
            .collect();
        channel::send(&ShellMessage::Glass {
            namespace: "amity-toasts".to_owned(),
            regions,
        });
        match (self.toasts.is_empty(), self.toast_surface) {
            (false, None) => {
                let id = window::Id::unique();
                self.toast_surface = Some(id);
                let margin = toast::MARGIN as i32;
                // Below a taskbar at the top of the screen.
                let top = match self.appearance.taskbar_position {
                    TaskbarPosition::Top => margin + taskbar::HEIGHT as i32 + TASKBAR_BOTTOM_MARGIN,
                    TaskbarPosition::Bottom => margin,
                };
                Task::done(Message::NewLayerShell {
                    settings: NewLayerShellSettings {
                        size: Some((toast::WIDTH as u32, height)),
                        layer: Layer::Overlay,
                        anchor: Anchor::Top | Anchor::Right,
                        exclusive_zone: Some(0),
                        margin: Some((top, margin, 0, 0)),
                        keyboard_interactivity: KeyboardInteractivity::None,
                        output_option: OutputOption::Active,
                        events_transparent: false,
                        namespace: Some("amity-toasts".to_owned()),
                    },
                    id,
                })
            }
            (false, Some(id)) => Task::done(Message::SizeChange {
                id,
                size: (toast::WIDTH as u32, height),
            }),
            (true, Some(id)) => {
                self.toast_surface = None;
                Task::done(Message::RemoveWindow(id))
            }
            (true, None) => Task::none(),
        }
    }

    fn refresh_results(&mut self) {
        let matches = amity_apps::search(&self.catalogue, &self.query);
        self.results = matches
            .into_iter()
            .filter_map(|entry| {
                self.catalogue
                    .iter()
                    .position(|candidate| std::ptr::eq(candidate, entry))
            })
            .collect();
        self.selected = 0;
    }

    fn open_launcher(&mut self) -> Task<Message> {
        if self.launcher.is_some() {
            return Task::none();
        }
        // Rescan on every open, so newly installed applications appear.
        self.catalogue = amity_apps::installed_applications();
        self.query.clear();
        self.launch_error = None;
        self.refresh_results();
        let id = window::Id::unique();
        self.launcher = Some(id);
        Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((0, 0)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(-1),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-launcher".to_owned()),
            },
            id,
        })
    }

    /// Opens the power dialog, with "Shut down" chosen unless a dialog is already set.
    fn open_power(&mut self) -> Task<Message> {
        if self.power_surface.is_some() {
            return Task::none();
        }
        let close_launcher = self.close_launcher();
        if self.power.is_none() {
            let user = std::env::var("USER").unwrap_or_default();
            let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
            self.power = Some(PowerDialog {
                choice: PowerChoice::ShutDown,
                user: real_name(&passwd, &user),
                since: self.started.format("%H:%M").to_string(),
                // Applications cannot say yet that they have unsaved work, and Amity's
                // tasks are not known to the shell.
                unsaved: Vec::new(),
                amity_tasks: 0,
                error: None,
            });
        }
        let id = window::Id::unique();
        self.power_surface = Some(id);
        // The whole surface is a scrim: the desktop behind it is blurred beyond
        // recognition.
        channel::send(&ShellMessage::Glass {
            namespace: "amity-power".to_owned(),
            regions: vec![GlassRegion {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                radius: 0,
                shadow: GlassShadow::None,
                blur: GlassBlur::Scrim,
            }],
        });
        let open = Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((0, 0)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(-1),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-power".to_owned()),
            },
            id,
        });
        Task::batch([close_launcher, open])
    }

    fn close_power(&mut self) -> Task<Message> {
        self.power = None;
        match self.power_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// Carries out the dialog's choice. The dialog stays until the command has ended:
    /// it closes when all went well and says what went wrong otherwise.
    fn confirm_power(&mut self) -> Task<Message> {
        // A design fixture is looked at, not acted on.
        if self.fixture.is_some() {
            return Task::none();
        }
        let Some(choice) = self.power.as_ref().map(|dialog| dialog.choice) else {
            return Task::none();
        };
        let session = std::env::var("XDG_SESSION_ID").ok();
        let words = power_command(choice, session.as_deref());
        let Some((program, arguments)) = words.split_first() else {
            return Task::done(Message::PowerDone(
                "The session is not known, so it cannot be ended.".to_owned(),
            ));
        };
        let (program, arguments) = (program.clone(), arguments.to_vec());
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let problem = match std::process::Command::new(&program).args(&arguments).output() {
                        Ok(output) if output.status.success() => String::new(),
                        Ok(output) => {
                            let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                            if said.is_empty() {
                                format!("{program} did not succeed.")
                            } else {
                                said
                            }
                        }
                        Err(error) => format!("{program} could not be started: {error}"),
                    };
                    let _ = sender.send(problem);
                });
                receiver.await.unwrap_or_default()
            },
            Message::PowerDone,
        )
    }

    fn close_launcher(&mut self) -> Task<Message> {
        match self.launcher.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    fn set_switcher(&mut self, state: Option<SwitcherState>) -> Task<Message> {
        self.switcher = state;
        match (&self.switcher, self.switcher_surface) {
            (Some(_), None) => {
                let id = window::Id::unique();
                self.switcher_surface = Some(id);
                Task::done(Message::NewLayerShell {
                    settings: NewLayerShellSettings {
                        size: Some((0, 0)),
                        layer: Layer::Overlay,
                        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                        exclusive_zone: Some(-1),
                        margin: None,
                        // The compositor keeps the keyboard while Alt is held.
                        keyboard_interactivity: KeyboardInteractivity::None,
                        output_option: OutputOption::Active,
                        events_transparent: true,
                        namespace: Some("amity-switcher".to_owned()),
                    },
                    id,
                })
            }
            (None, Some(id)) => {
                self.switcher_surface = None;
                Task::done(Message::RemoveWindow(id))
            }
            _ => Task::none(),
        }
    }

    fn activate(&mut self, row: usize) -> Task<Message> {
        let Some(entry) = self.result(row).cloned() else {
            return Task::none();
        };
        match self.app_launcher.launch(&entry, &[]) {
            Ok(_) => self.close_launcher(),
            Err(err) => {
                eprintln!("amity-shell: launching {} failed: {err}", entry.id);
                self.launch_error = Some(format!("{} could not be started: {err}", entry.name));
                Task::none()
            }
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Channel(channel::Event::Message(message)) => match message {
                CompositorMessage::Hello { protocol } => {
                    if protocol != amity_ipc::SHELL_PROTOCOL_VERSION {
                        eprintln!("amity-shell: the compositor speaks channel protocol {protocol}");
                    }
                    Task::none()
                }
                CompositorMessage::Windows { windows, focused } => {
                    self.windows = windows;
                    self.focused = focused;
                    self.refresh_taskbar();
                    self.place_taskbar(false)
                }
                CompositorMessage::Switcher { state } => self.set_switcher(state),
                CompositorMessage::ToggleLauncher => self.update(Message::ToggleLauncher),
                CompositorMessage::Dismiss => {
                    let launcher = self.close_launcher();
                    Task::batch([launcher, self.close_power()])
                }
                CompositorMessage::Power => self.open_power(),
                CompositorMessage::Unknown => Task::none(),
            },
            Message::Channel(channel::Event::Closed) => {
                // The compositor is gone or is replacing the shell.
                if self.connected {
                    std::process::exit(0);
                }
                Task::none()
            }
            Message::Tick => {
                self.now = Local::now();
                self.refresh_taskbar();
                Task::none()
            }
            Message::SettingsTick => {
                if self.fixture.is_some() {
                    return Task::none();
                }
                self.clear_old_trash();
                let stamp = Appearance::stamp();
                if stamp == self.appearance_stamp {
                    return Task::none();
                }
                self.appearance_stamp = stamp;
                self.appearance = Appearance::load();
                self.apply_appearance()
            }
            Message::RevealTaskbar => {
                if !self.taskbar_hidden {
                    return Task::none();
                }
                self.taskbar_revealed = true;
                self.place_taskbar(true)
            }
            Message::TaskbarLeft => {
                if !self.taskbar_revealed {
                    return Task::none();
                }
                self.taskbar_revealed = false;
                self.place_taskbar(true)
            }
            Message::SurfaceOpened(id) => {
                if Some(id) == self.launcher {
                    iced::widget::operation::focus(QUERY_ID)
                } else {
                    Task::none()
                }
            }
            Message::SurfaceClosed(id) => {
                if Some(id) == self.launcher {
                    self.launcher = None;
                }
                if Some(id) == self.power_surface {
                    self.power_surface = None;
                    self.power = None;
                }
                if Some(id) == self.switcher_surface {
                    self.switcher_surface = None;
                }
                if Some(id) == self.toast_surface {
                    self.toast_surface = None;
                }
                Task::none()
            }
            Message::AppPressed(index) => {
                match self.bar.apps.get(index).map(|button| button.press.clone()) {
                    Some(Press::Window(id)) => {
                        if let Some(window) = self.windows.iter().find(|window| window.id == id) {
                            channel::send(&task_action(window, self.focused));
                        }
                    }
                    Some(Press::Launch(desktop_id)) => {
                        if let Some(entry) = self.catalogue.iter().find(|entry| entry.id == desktop_id) {
                            if let Err(err) = self.app_launcher.launch(entry, &[]) {
                                eprintln!("amity-shell: launching {desktop_id} failed: {err}");
                            }
                        }
                    }
                    Some(Press::Nothing) | None => {}
                }
                Task::none()
            }
            Message::ToggleLauncher => {
                if self.launcher.is_some() {
                    self.close_launcher()
                } else {
                    self.open_launcher()
                }
            }
            Message::CloseLauncher => self.close_launcher(),
            Message::Query(query) => {
                self.query = query.chars().take(QUERY_LIMIT).collect();
                self.launch_error = None;
                self.refresh_results();
                Task::none()
            }
            Message::Submit => self.activate(self.selected),
            Message::Activate(row) => self.activate(row),
            Message::PowerChoose(choice) => {
                if let Some(dialog) = &mut self.power {
                    dialog.choice = choice;
                    dialog.error = None;
                }
                Task::none()
            }
            Message::PowerCancel => self.close_power(),
            Message::PowerConfirm => self.confirm_power(),
            // Applications cannot be asked to save yet.
            Message::PowerSave(_) => Task::none(),
            Message::PowerDone(problem) => {
                if problem.is_empty() {
                    return self.close_power();
                }
                if let Some(dialog) = &mut self.power {
                    dialog.error = Some(problem);
                }
                Task::none()
            }
            Message::Key(id, key) if Some(id) == self.power_surface => {
                let Some(dialog) = &mut self.power else {
                    return Task::none();
                };
                let at = PowerChoice::ALL
                    .iter()
                    .position(|choice| *choice == dialog.choice)
                    .unwrap_or(0);
                match key {
                    Key::Named(Named::Escape) => self.close_power(),
                    Key::Named(Named::ArrowLeft) => {
                        dialog.choice = PowerChoice::ALL[at.saturating_sub(1)];
                        Task::none()
                    }
                    Key::Named(Named::ArrowRight) => {
                        dialog.choice = PowerChoice::ALL[(at + 1).min(PowerChoice::ALL.len() - 1)];
                        Task::none()
                    }
                    Key::Named(Named::Enter) => self.confirm_power(),
                    _ => Task::none(),
                }
            }
            Message::Key(id, key) => {
                if Some(id) != self.launcher {
                    return Task::none();
                }
                match key {
                    Key::Named(Named::Escape) => self.close_launcher(),
                    Key::Named(Named::ArrowDown) => {
                        self.selected = move_selection(self.selected, self.results.len(), true);
                        Task::none()
                    }
                    Key::Named(Named::ArrowUp) => {
                        self.selected = move_selection(self.selected, self.results.len(), false);
                        Task::none()
                    }
                    Key::Named(Named::Enter) => self.activate(self.selected),
                    _ => Task::none(),
                }
            }
            Message::DesktopItemPressed(index) => {
                for (position, item) in self.desktop.iter_mut().enumerate() {
                    item.selected = position == index;
                }
                Task::none()
            }
            Message::ToastAction(id, _key) => {
                self.toasts.retain(|toast| toast.id != id);
                self.sync_toast_surface()
            }
            // Layer-shell requests are carried out by the runtime.
            _ => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, app_id: &str, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: app_id.into(),
            minimized,
            maximized: false,
            fullscreen: false,
            output: None,
        }
    }

    #[test]
    fn a_session_taskbar_has_one_button_per_window_in_creation_order() {
        let now = Local::now();
        let windows = [window(2, "foot", false), window(1, "org.example.Editor", true)];
        let bar = session_taskbar(&windows, Some(2), &[], now, &Appearance::default());
        let names: Vec<&str> = bar.apps.iter().map(|button| button.name.as_str()).collect();
        assert_eq!(names, ["Editor", "Foot"]);
        assert_eq!(bar.apps[0].mark, Mark::Running);
        assert_eq!(bar.apps[1].mark, Mark::Active);
        assert_eq!(bar.apps[1].press, Press::Window(2));
        assert_eq!(bar.apps[0].picture, Picture::Initials("ED".into()));
    }

    #[test]
    fn a_minimized_window_is_not_the_active_one() {
        let bar = session_taskbar(
            &[window(1, "foot", true)],
            Some(1),
            &[],
            Local::now(),
            &Appearance::default(),
        );
        assert_eq!(bar.apps[0].mark, Mark::Running);
    }

    #[test]
    fn parts_without_a_service_are_hidden_in_a_session() {
        let bar = session_taskbar(&[], None, &[], Local::now(), &Appearance::default());
        assert!(bar.sections.apps && bar.sections.prompt && bar.sections.key_caps);
        assert!(!bar.sections.agent && !bar.sections.status && !bar.sections.workspace);
    }

    #[test]
    fn the_taskbar_follows_the_appearance_settings() {
        let appearance = Appearance {
            show_prompt: false,
            icon_size: amity_config::IconSize::Large,
            ..Appearance::default()
        };
        let bar = session_taskbar(&[], None, &[], Local::now(), &appearance);
        assert!(!bar.sections.prompt);
        assert!(bar.icon_scale > 1.0);
    }

    #[test]
    fn the_taskbar_hides_only_for_a_focused_maximized_window() {
        let mut maximized = window(1, "foot", false);
        maximized.maximized = true;
        let other = window(2, "foot", false);
        let windows = [maximized, other];
        assert!(should_hide_taskbar(true, &windows, Some(1)));
        assert!(!should_hide_taskbar(true, &windows, Some(2)));
        assert!(!should_hide_taskbar(true, &windows, None));
        assert!(!should_hide_taskbar(false, &windows, Some(1)));
    }

    #[test]
    fn a_hidden_taskbar_is_off_screen_and_reserves_nothing() {
        let (_, margin, zone) = taskbar_placement(TaskbarPosition::Bottom, false);
        assert_eq!((margin, zone), ((0, 16, 12, 16), 64));
        let (_, margin, zone) = taskbar_placement(TaskbarPosition::Bottom, true);
        assert!(margin.2 <= -64 && zone == 0);
        let (anchor, margin, _) = taskbar_placement(TaskbarPosition::Top, false);
        assert!(anchor.contains(Anchor::Top) && margin.0 == 12 && margin.2 == 0);
    }
}
