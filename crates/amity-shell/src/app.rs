//! Shell state and behaviour.

use std::path::PathBuf;

use amity_apps::{DesktopEntry, Launcher};
use amity_ipc::{CompositorMessage, GlassRegion, GlassShadow, ShellMessage, SwitcherState, WindowInfo};
use amity_ui::theme;
use chrono::{DateTime, Local};
use iced::{
    event,
    futures::{channel::mpsc, SinkExt, Stream, StreamExt},
    keyboard::{self, key::Named, Key},
    widget::{image, responsive},
    window, Color, Element, Subscription, Task, Theme,
};
use iced_layershell::{
    reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption},
    to_layer_message,
};

use crate::{
    channel,
    fixture::{self, Fixture},
    logic::{application_name, initials, move_selection, task_action, task_order},
    model::{Agent, AgentKind, AppButton, DesktopItem, Mark, Picture, Press, Sections, Status, Taskbar, Toast},
    surface::{background, overlay, taskbar, toast},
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
    SurfaceOpened(window::Id),
    SurfaceClosed(window::Id),
    /// A taskbar application button was pressed, by its position.
    AppPressed(usize),
    ToggleLauncher,
    CloseLauncher,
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
    pub wallpaper: Option<image::Handle>,
    /// The state of a design reference, shown instead of the system's (verification only).
    fixture: Option<Fixture>,
    /// The taskbar as shown: rebuilt whenever something it shows changes.
    bar: Taskbar,
    desktop: Vec<DesktopItem>,
    toasts: Vec<Toast>,
}

fn wallpaper() -> Option<image::Handle> {
    let path = std::env::var_os("AMITY_WALLPAPER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_WALLPAPER));
    path.is_file().then(|| image::Handle::from_path(path))
}

/// A tick at every minute boundary, for the clock.
fn minute_ticks() -> impl Stream<Item = Message> {
    iced::stream::channel(1, |mut output: mpsc::Sender<Message>| async move {
        let (sender, mut receiver) = mpsc::unbounded();
        let spawned = std::thread::Builder::new().name("clock".into()).spawn(move || loop {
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
            Key::Named(Named::Escape | Named::ArrowDown | Named::ArrowUp | Named::Enter) => {
                Some(Message::Key(id, key))
            }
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
        let mut shell = Shell {
            connected,
            windows: Vec::new(),
            focused: None,
            switcher: None,
            taskbar,
            launcher: None,
            switcher_surface: None,
            toast_surface: None,
            bar: session_taskbar(&[], None, &catalogue, now),
            catalogue,
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            launch_error: None,
            app_launcher: Launcher::detect(),
            now,
            wallpaper: wallpaper(),
            desktop: Vec::new(),
            toasts: Vec::new(),
            fixture,
        };
        if let Some(fixture) = &shell.fixture {
            shell.bar = fixture.taskbar.clone();
            shell.desktop = fixture.desktop.clone();
            shell.toasts = fixture.toasts.clone();
        }
        let open_taskbar = Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((0, taskbar::HEIGHT)),
                layer: Layer::Top,
                anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(taskbar::HEIGHT as i32),
                margin: Some((0, TASKBAR_SIDE_MARGIN, TASKBAR_BOTTOM_MARGIN, TASKBAR_SIDE_MARGIN)),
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
            }],
        });
        let toasts = shell.sync_toast_surface();
        (shell, Task::batch([open_taskbar, toasts]))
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
            window::open_events().map(Message::SurfaceOpened),
            window::close_events().map(Message::SurfaceClosed),
            event::listen_with(surface_keys),
        ])
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        if id == self.taskbar {
            taskbar::view(&self.bar)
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
            responsive(move |size| {
                // The taskbar and its margin are not part of the desktop's grid.
                let reserved = (taskbar::HEIGHT as i32 + TASKBAR_BOTTOM_MARGIN) as f32;
                let rows = fixed_rows.unwrap_or_else(|| background::rows_for(size.height - reserved));
                background::view(self.wallpaper.as_ref(), &self.desktop, rows, dimmed)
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
            self.bar = session_taskbar(&self.windows, self.focused, &self.catalogue, self.now);
        }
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
                Task::done(Message::NewLayerShell {
                    settings: NewLayerShellSettings {
                        size: Some((toast::WIDTH as u32, height)),
                        layer: Layer::Overlay,
                        anchor: Anchor::Top | Anchor::Right,
                        exclusive_zone: Some(0),
                        margin: Some((margin, margin, 0, 0)),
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
                    Task::none()
                }
                CompositorMessage::Switcher { state } => self.set_switcher(state),
                CompositorMessage::ToggleLauncher => self.update(Message::ToggleLauncher),
                CompositorMessage::Dismiss => self.close_launcher(),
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
        let bar = session_taskbar(&windows, Some(2), &[], now);
        let names: Vec<&str> = bar.apps.iter().map(|button| button.name.as_str()).collect();
        assert_eq!(names, ["Editor", "Foot"]);
        assert_eq!(bar.apps[0].mark, Mark::Running);
        assert_eq!(bar.apps[1].mark, Mark::Active);
        assert_eq!(bar.apps[1].press, Press::Window(2));
        assert_eq!(bar.apps[0].picture, Picture::Initials("ED".into()));
    }

    #[test]
    fn a_minimized_window_is_not_the_active_one() {
        let bar = session_taskbar(&[window(1, "foot", true)], Some(1), &[], Local::now());
        assert_eq!(bar.apps[0].mark, Mark::Running);
    }

    #[test]
    fn parts_without_a_service_are_hidden_in_a_session() {
        let bar = session_taskbar(&[], None, &[], Local::now());
        assert!(bar.sections.apps && bar.sections.prompt && bar.sections.key_caps);
        assert!(!bar.sections.agent && !bar.sections.status && !bar.sections.workspace);
    }
}
