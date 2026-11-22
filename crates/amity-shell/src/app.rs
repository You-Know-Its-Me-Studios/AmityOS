//! Shell state and behaviour.

use std::path::PathBuf;

use amity_apps::{DesktopEntry, Launcher};
use amity_config::{Appearance, Settings as _, TaskbarPosition, Wallpaper};
use amity_ipc::{
    CompositorMessage, GlassBlur, GlassRegion, GlassShadow, ShellMessage, SwitcherState, WindowInfo,
};
use amity_ui::{
    icon::{Art, Icon},
    theme,
};
use chrono::{DateTime, Local};
use iced::{
    event,
    futures::{channel::mpsc, SinkExt, Stream, StreamExt},
    keyboard::{self, key::Named, Key},
    widget::{image, mouse_area, responsive, sensor, space},
    window, Color, Element, Point, Subscription, Task, Theme,
};
use iced_layershell::{
    reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption},
    to_layer_message,
};

use crate::{
    channel,
    logic::{
        application_name, clone_folder_name, ellipsize, has_default_route, initials, move_selection,
        page_start, power_command, real_name, repository_address, task_action, task_order, terminal,
        time_ago, tools, without_credentials,
    },
    model::{
        AmityLink, AppButton, CalendarState, ControlCentre, CrashDialog, DesktopItem, Dim, FoundFile,
        LauncherAction, LauncherMode, LauncherState, Mark, Notice, OfflineDialog, Picture, PowerChoice,
        PowerDialog, Press, Project, Sections, SheetState, Status, Taskbar, Toast, ToastAction, ToastKind,
        UnsavedApp, WifiPicker, WorkspaceKind,
    },
    surface::{
        background::{self, Backdrop},
        calendar, control, crash, launcher, menu, offline, overlay, power, sheet, snap, taskbar, toast, wifi,
    },
};

/// Rows the launcher's search shows at once; the list goes on page by page (§3.4).
pub const SEARCH_ROWS: usize = 9;
/// Files a search lists, after the applications.
pub const FILE_ROWS: usize = 4;
/// How many recent projects the launcher lists.
pub const PROJECT_ROWS: usize = 3;
/// Longest search text, in characters (§3.3), and longest request to Amity.
pub const QUERY_LIMIT: usize = 80;
pub const REQUEST_LIMIT: usize = 2000;
/// How often Amity's link is looked at: the taskbar says within this time that Amity
/// cannot be reached, and what waited is sent within this time of Amity being back.
const AMITY_LOOK: std::time::Duration = std::time::Duration::from_secs(5);
/// The key of the notification action that shows what Amity answered.
const ANSWER_KEY: &str = "amity-answer";
/// How many answers to requests that had waited are offered in notifications at once.
const ANSWERS_SHOWN: usize = 3;

/// A request to Amity and what came of it.
#[derive(Clone, Debug)]
pub struct Asked {
    request: amityd::Request,
    result: Result<amityd::Reply, amityd::Error>,
}

/// A row of the launcher's search: an application or a file.
pub enum SearchRow<'a> {
    App(&'a DesktopEntry),
    File(&'a FoundFile),
}

/// The picture of an installed application: its icon, or its initials.
fn entry_picture(entry: &DesktopEntry) -> Picture {
    entry
        .icon
        .as_deref()
        .and_then(amity_apps::find_icon)
        .map(Picture::File)
        .unwrap_or_else(|| Picture::Initials(initials(&entry.name)))
}

/// The home directory, when the session names one that can be one.
fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute() && home.parent().is_some())
}

/// Every how many seconds the system is asked about its Wi-Fi, sound and battery.
const STATUS_SECONDS: u8 = 3;
/// After this many seconds a reading of the networks that has not come back is given up.
const WIFI_READING_LOST: u8 = 20;
/// A second press on a desktop item within this time opens it.
const DOUBLE_PRESS: std::time::Duration = std::time::Duration::from_millis(500);

/// Runs `work` on a thread of its own and delivers what it returns; a worker that dies
/// delivers the default.
use crate::machine::ControlReading;

/// The wallpaper at `path` made small, blurred and drawn large again: only its colours
/// remain.
fn blurred(path: &std::path::Path) -> Option<image::Handle> {
    let picture = ::image::open(path).ok()?;
    let small = picture.resize(240, 240, ::image::imageops::FilterType::Triangle);
    let soft = ::image::imageops::fast_blur(&small.to_rgba8(), 5.0);
    let (width, height) = soft.dimensions();
    Some(image::Handle::from_rgba(width, height, soft.into_raw()))
}

/// Whether this is the first-run setup's session (`AMITY_SETUP=1`): no taskbar, no
/// notifications, only the setup.
fn setup_mode() -> bool {
    std::env::var_os("AMITY_SETUP").is_some_and(|value| value == "1")
}

/// Runs the first-run setup (`AMITY_SETUP_PROGRAM`, else `amity-setup`) and says when it
/// ends.
fn run_setup() -> Task<Message> {
    on_worker(
        || {
            let program = std::env::var_os("AMITY_SETUP_PROGRAM").unwrap_or_else(|| "amity-setup".into());
            let finished = std::process::Command::new(program)
                .stdin(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            // The mark the setup leaves when it applied everything says so too, whatever
            // its exit status.
            let root = std::env::var_os("AMITY_SETUP_ROOT")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"));
            finished || root.join("var/lib/amityos/setup-done").is_file()
        },
        Message::SetupEnded,
    )
}

fn on_worker<T: Default + Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl Fn(T) -> Message + Send + 'static,
) -> Task<Message> {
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

/// The user's projects as the launcher lists them, the most recently used first.
fn recent_projects(home: &std::path::Path) -> Vec<Project> {
    let now = std::time::SystemTime::now();
    amity_fs::projects::find(home, PROJECT_ROWS)
        .into_iter()
        .map(|project| Project {
            location: amity_fs::usage::tilde(&project.path, home),
            kind: project.kind.map(|kind| match kind {
                amity_fs::projects::ProjectKind::Web => WorkspaceKind::Web,
                amity_fs::projects::ProjectKind::Game => WorkspaceKind::Game,
                amity_fs::projects::ProjectKind::Mobile => WorkspaceKind::Mobile,
            }),
            // Nothing is said about a project that could not be read.
            when: project.last_used.map_or_else(String::new, |used| {
                time_ago(now.duration_since(used).map_or(0, |ago| ago.as_secs()))
            }),
            name: project.name,
            path: project.path,
        })
        .collect()
}

/// Where cloned repositories go: `projects` in the home directory.
fn projects_folder(home: &std::path::Path) -> PathBuf {
    home.join("projects")
}

/// Clones a repository into a new folder `name` of `folder` and says what happened.
/// `address` and `name` are what [`repository_address`] and [`clone_folder_name`] let
/// through.
fn clone_repository(address: String, folder: PathBuf, name: String, home: PathBuf) -> Notice {
    let failed = |text: String| Notice { text, failed: true };
    let shown = |path: &std::path::Path| amity_fs::usage::tilde(path, &home);
    if let Err(error) = std::fs::create_dir_all(&folder) {
        return failed(format!("{} could not be made: {error}", shown(&folder)));
    }
    let destination = folder.join(&name);
    if destination.symlink_metadata().is_ok() {
        return failed(format!("{} is already there.", shown(&destination)));
    }
    let output = std::process::Command::new("git")
        // Only the kinds of address that are let through, whatever the user's Git
        // settings rewrite an address to or a server redirects to.
        .args(["-c", "protocol.allow=never"])
        .args([
            "-c",
            "protocol.https.allow=always",
            "-c",
            "protocol.http.allow=always",
        ])
        .args([
            "-c",
            "protocol.ssh.allow=always",
            "-c",
            "protocol.git.allow=always",
        ])
        // A server that stops answering ends the clone instead of holding it for ever.
        .args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=30"])
        // "--" ends Git's options: the address is never read as one.
        .args(["clone", "--"])
        .arg(&address)
        .arg(&destination)
        .current_dir(&folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => Notice {
            text: format!("Cloned {name} into {}.", shown(&folder)),
            failed: false,
        },
        Ok(output) => {
            let said = String::from_utf8_lossy(&output.stderr);
            let last = said.lines().rev().find(|line| !line.trim().is_empty());
            failed(match last {
                // Git repeats the address, which may hold a password.
                Some(line) => format!(
                    "The repository was not cloned. {}",
                    without_credentials(line.trim())
                ),
                None => "The repository was not cloned.".to_owned(),
            })
        }
        Err(error) => failed(format!("Git could not be started: {error}")),
    }
}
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
    /// "Save" of the unsaved application in row N of the power dialog. Applications
    /// cannot say that they have unsaved work yet: the list is empty and nothing is saved.
    #[allow(dead_code)]
    PowerSave(usize),
    /// An application's answer to being asked to save (its key), whether a bus name still
    /// has an owner, and the answers to "Save all".
    UnsavedSaved(String, Result<(), String>),
    UnsavedOwner(String, bool),
    PowerSavedAll(Vec<(String, Result<(), String>)>),
    /// The command of the power dialog ended; the text says what went wrong, if anything.
    PowerDone(String),
    /// A card of the launcher's "Start a workspace" was pressed.
    WorkspacePressed(WorkspaceKind),
    /// A recent project of the launcher was pressed, by its position.
    ProjectPressed(usize),
    LauncherAction(LauncherAction),
    /// The projects of the home directory were looked up.
    ProjectsFound(Vec<Project>),
    /// A clone ended (`true`), or an action of the launcher did: the number of that
    /// piece of the launcher's work, and what there is to say.
    LauncherSaid(u64, bool, Notice),
    /// Amity answered a request of the launcher, or could not be reached: the number of
    /// that piece of work, and what was asked and came of it.
    AmityAnswered(u64, Option<Asked>),
    /// Time to look at Amity's link.
    AmityTick,
    /// Amity's link was looked at; `None` when that did not finish.
    AmitySeen(Option<amityd::Status>),
    /// A request that had waited for Amity was sent, or could not be.
    WaitingSent(Option<Asked>),
    /// The taskbar's field that says Amity is offline was pressed.
    OpenOffline,
    CloseOffline,
    /// "View" in the offline dialog: lists the waiting requests, or hides them.
    OfflineView,
    /// "Forget these requests" under the listed requests.
    OfflineForget,
    /// "Try again" in the offline dialog.
    OfflineRetry,
    /// "Network settings" in the offline dialog.
    OfflineNetwork,
    /// The desktop was laid out: the size of the screen.
    ScreenSized(iced::Size),
    /// The shortcut sheet's close button.
    CloseSheet,
    /// What is typed in the shortcut sheet's search field.
    SheetQuery(String),
    /// The clock was pressed: the calendar above it opens or closes.
    ToggleCalendar,
    CloseCalendar,
    /// The calendar goes to the month before (-1) or after (1).
    CalendarMonth(i32),
    /// The user's calendars were read: the number of that reading, and what was found
    /// (`None` when the reading did not finish).
    CalendarsRead(u64, Option<crate::calendar::Calendars>),
    /// "Start" or "Stop" of the focus timer.
    FocusToggle,
    /// The taskbar's Wi-Fi button was pressed: where it stands in the taskbar.
    ToggleWifi(iced::Rectangle),
    /// A press beside the Wi-Fi picker.
    CloseWifi,
    /// The computer's Wi-Fi was read: the number of the reading, and what it found.
    WifiRead(u64, Option<amity_net::Wifi>),
    /// The picker's switch.
    WifiSwitch,
    WifiDisconnect,
    /// A network of the list was pressed, by its name.
    WifiChoose(String),
    WifiPassword(String),
    /// The name of a network that does not say its own.
    WifiName(String),
    /// The eye in the password's field.
    WifiShow,
    WifiCancel,
    WifiConnect,
    /// Enter in the field of a network's name: the keyboard goes on to its password.
    WifiNext,
    /// The keyboard goes to the picker's next control (Tab) or the one before (Shift+Tab).
    WifiFocus(bool),
    /// Shift+Tab, on the given surface.
    BackTab(window::Id),
    /// "Join other network…".
    WifiJoinOther,
    /// "Network settings".
    WifiSettings,
    /// What was asked of NetworkManager ended: the number of the request, and what went
    /// wrong, if anything.
    WifiDone(u64, Option<String>),
    /// The control centre: opened or closed (Super+A, the button of the sound and the
    /// battery), a press beside it, and what was read for it.
    ToggleControl,
    CloseControl,
    ControlRead(Option<Box<ControlReading>>),
    ControlWifi,
    ControlAmity,
    ControlBluetooth,
    Brightness(f32),
    Volume(f32),
    Mute,
    ControlSettings,
    ControlPower,
    /// What was asked for from the control centre ended: its number, what went wrong.
    ControlDone(u64, Option<String>),
    /// A slider's change ended (0 brightness, 1 volume): what went wrong.
    SliderDone(usize, Option<String>),
    /// A secondary press on the desktop, where it was.
    DesktopMenu(Point),
    /// A press on the taskbar's workspace, where it stands in the bar.
    WorkspaceMenu(iced::Rectangle),
    /// The workspace overview: a workspace's card, the card for a new one, a window
    /// chosen, the snap layouts asked for at a point, Super with an arrow, a press on
    /// nothing.
    OverviewSpace(u64),
    /// The capture tool (screenshot 26): a mode, the pointer moved, pressed and released,
    /// the timer, the folders and one of them, Amity, Copy, Capture, recording (a region
    /// or the screen), closing; the tool's surface is gone and the frame can be asked for;
    /// a second of the timer or of a recording; the card's buttons.
    CaptureMode(crate::capture::Mode),
    /// The install dialog (screenshot 22): what Flatpak said of the application, a
    /// permission turned on or off, Cancel, Install, and how installing went. A permission
    /// prompt answered: allow once, always allow, deny.
    InstallRead(String, Option<Result<crate::install::Offer, String>>),
    /// The lock screen (screenshot 05): the password typed, sent, the security key asked
    /// for, what the check said (and whether it was the key), Wi-Fi and power.
    LockPassword(String),
    LockSubmit,
    LockKey,
    LockFocus,
    LockChecked(Option<Result<(), String>>, bool),
    LockWifi,
    LockPower,
    InstallToggle(usize),
    InstallCancel,
    InstallConfirm,
    /// The file chooser (screenshot 21): the name typed, a press on a row, a folder to go
    /// to, the formats, a new folder, the buttons.
    ChooserName(String),
    ChooserRow(usize),
    ChooserGo(PathBuf),
    ChooserFormats,
    ChooserFormat(usize),
    ChooserNewFolder,
    ChooserFolderName(String),
    ChooserMakeFolder,
    ChooserConfirm,
    ChooserCancel,
    InstallDone(Option<Result<(), String>>),
    PromptAnswer(u8),
    CapturePointer(iced::Point),
    CapturePress,
    CaptureRelease,
    CaptureTimer,
    CaptureFolders,
    CaptureFolder(String),
    CaptureAskAmity,
    CaptureCopy,
    CaptureTake,
    CaptureRecord(bool),
    CloseCapture,
    CaptureSend,
    CaptureSecond,
    CaptureAnswered(Option<Asked>),
    CaptureCopied(Result<String, String>),
    CardOpen,
    CardShare,
    CloseCard(u64),
    StopRecording,
    OverviewNew,
    OverviewChose(u64),
    OverviewSnap(u64, iced::Point),
    OverviewStep(i32),
    CloseOverview,
    /// The snap layouts: the zone under the pointer, a zone chosen, Amity asked and its
    /// answer, closed.
    SnapHover(Option<(u8, u8)>),
    SnapChose(u8, u8),
    SnapAmity,
    SnapAnswered(Option<Asked>),
    CloseSnap,
    /// Updates were looked for (the newest version found), or one was installed.
    UpdateChecked(Option<Result<Option<String>, String>>),
    UpdateInstalled(String, Option<Result<(), String>>),
    /// The crash report of a service, once systemd-coredump has it (or not).
    CrashReport(String, Option<crate::crash::Report>),
    CrashAsk,
    CrashDetails,
    CrashInclude,
    CrashClose,
    CrashSend,
    CrashReopen,
    /// A secondary press on a taskbar button: which, and where it stands in the bar.
    AppMenu(usize, iced::Rectangle),
    MenuChose(menu::Choice),
    CloseMenu,
    /// A key with Ctrl: the character, and whether Shift was held.
    ControlKey(String, bool),
    ClearNotifications,
    /// The notification service said something.
    Service(crate::notifications::Event),
    /// A signal to an application went out, or could not.
    ServiceSent(Result<(), String>),
    /// The files of search number N were found.
    FilesFound(u64, Vec<FoundFile>),
    Query(String),
    /// Enter in the launcher's field.
    Submit,
    /// A launcher result was chosen, by its position in the result list.
    Activate(usize),
    /// A key press that no widget used, on the given surface.
    Key(window::Id, Key),
    /// A desktop item was pressed, by its position.
    DesktopItemPressed(usize),
    /// The desktop was pressed beside its items.
    DesktopPressed,
    /// The desktop was read: at the start, and whenever its folder changed.
    DesktopRead(crate::desktop::Read),
    /// Opening a desktop item ended: its name, and what went wrong, if anything.
    ItemOpened(String, Option<String>),
    /// What the system says of its Wi-Fi, sound and battery was read.
    StatusRead(Status),
    /// The first-run setup ended: whether it finished (the setup session then ends).
    SetupEnded(bool),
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
    /// What the launcher shows besides the search results.
    pub prompt: LauncherState,
    /// The number of the launcher's latest piece of work: a request to Amity or a clone.
    /// It moves on whenever the launcher opens, closes or turns to another use, so that
    /// what comes back from earlier work is known as that and is not shown.
    launcher_work: u64,
    app_launcher: Launcher,

    pub now: DateTime<Local>,
    backdrop: Backdrop,
    /// Settings > Appearance, and when its file was last seen to change.
    appearance: Appearance,
    appearance_stamp: Option<std::time::SystemTime>,
    /// What answers when Amity is asked, as last seen; who that was (the service or
    /// its stand-in); and when Amity last answered in this session.
    amity: AmityLink,
    amity_source: amityd::Source,
    amity_last_answered: Option<DateTime<Local>>,
    /// Requests that wait for Amity to be reachable again, and whether one of them is
    /// being sent.
    waiting: amityd::Queue,
    sending: bool,
    /// The dialog that says Amity cannot be reached, while it is open; and the place
    /// of its panel as the compositor was last told.
    offline: Option<OfflineDialog>,
    offline_surface: Option<window::Id>,
    offline_glass: Option<(i32, i32, i32, i32)>,
    /// The shortcut sheet while it is open.
    sheet: Option<SheetState>,
    sheet_surface: Option<window::Id>,
    /// The calendar above the clock while it is open, the month it shows, and the place
    /// of its panel as the compositor was last told.
    calendar: Option<CalendarState>,
    calendar_surface: Option<window::Id>,
    calendar_month: (i32, u32),
    calendar_glass: Option<(i32, i32, i32, i32)>,
    /// The Wi-Fi picker while it is open, the place of its panel as the compositor was
    /// last told, the number of the latest reading of the networks (what an earlier one
    /// brings is not taken), and the seconds since that reading was asked for.
    wifi: Option<WifiPicker>,
    wifi_surface: Option<window::Id>,
    wifi_glass: Option<(i32, i32, i32, i32)>,
    wifi_read: u64,
    wifi_age: u8,
    /// Whether the latest reading has not come back yet: one reading at a time.
    wifi_reading: bool,
    /// The number of the latest request to NetworkManager (what an earlier one says when
    /// it ends is not taken), and what is under way: that outlasts the picker, which
    /// shows it again when it is opened before the request ended.
    wifi_task: u64,
    wifi_under_way: Option<String>,
    /// The control centre while it is open, the places of its glass as the compositor
    /// was last told, the seconds since it was read, the processor's times at the last
    /// reading (how busy it is is between two), and the request under way.
    control: Option<ControlCentre>,
    control_surface: Option<window::Id>,
    control_glass: Option<Vec<(i32, i32, i32, i32)>>,
    control_age: u8,
    cpu_before: Option<crate::machine::CpuTimes>,
    control_task: u64,
    /// The notification service's connection, once it is on the bus: what the user does
    /// with an application's notification goes back through it.
    service: Option<zbus::Connection>,
    /// What would be lost by signing out or shutting down (screenshot 14).
    unsaved: Vec<crate::notifications::Unsaved>,
    /// The notifications that are kept for the notification centre, the newest first.
    history: Vec<Toast>,
    /// The workspaces (Spaces, decision 0011): where their files are and their catalogue
    /// as it was last read, when it was written, and the workspaces whose applications
    /// were started in this session.
    spaces: Option<(amity_spaces::Places, amity_spaces::Catalog)>,
    spaces_stamp: Option<std::time::SystemTime>,
    opened_spaces: std::collections::HashSet<u64>,
    /// Whether the windows of the last session were asked back (once, at the first list
    /// of windows).
    restored: bool,
    /// Settings > Updates: the seconds since the shell last looked whether an update is
    /// due, and whether one is being looked for or installed.
    update_age: u32,
    updating: bool,
    /// The dialog that says an application quit unexpectedly, and its surface.
    crash: Option<CrashDialog>,
    crash_surface: Option<window::Id>,
    /// The services of the applications the shell started: their desktop file's id and
    /// when they were started (the crash dialog names the application and says how long
    /// it ran).
    launched: std::collections::HashMap<String, (String, std::time::Instant)>,
    /// The displays' numbers shown on them (Settings > Displays, "Identify displays"):
    /// each surface with its number, and how many seconds they have left.
    identify: Vec<(window::Id, u32)>,
    identify_left: u8,
    /// The menu that is open (screenshot 20), its surface, and the place of its glass
    /// as the compositor was told.
    menu: Option<menu::Menu>,
    menu_surface: Option<window::Id>,
    /// The capture tool (screenshot 26): its surface and state, what a press is moving, the
    /// pointer, the region it keeps between uses, what is being captured, the card of the
    /// last capture (alone on its own surface when the tool is closed), the pill shown
    /// while the timer runs or a recording is made, and the recording.
    /// The lock screen and its surface while the session is locked.
    lock_surface: Option<window::Id>,
    lock: Option<crate::surface::lock::Lock>,
    /// The install dialog and its surface; the permission prompts waiting, the first one
    /// shown on its own surface.
    install_surface: Option<window::Id>,
    install_dialog: Option<crate::surface::install::Dialog>,
    /// What was asked to be installed while another was read or shown: one after another,
    /// in the order asked; and whether one is being read or shown.
    install_queue: std::collections::VecDeque<String>,
    install_busy: bool,
    /// The file chooser, the request it answers, those waiting after it, its surface, and
    /// the folder it last saved or opened in.
    chooser: Option<crate::chooser::Chooser>,
    chooser_ask: Option<std::sync::Arc<crate::notifications::ChooseAsk>>,
    chooser_queue: Vec<std::sync::Arc<crate::notifications::ChooseAsk>>,
    chooser_surface: Option<window::Id>,
    chooser_folder: Option<PathBuf>,
    prompt_surface: Option<window::Id>,
    prompts: std::collections::VecDeque<(
        std::sync::Arc<crate::notifications::AccessAsk>,
        crate::surface::install::Prompt,
    )>,
    capture_surface: Option<window::Id>,
    capture_tool: Option<crate::surface::capture::Tool>,
    capture_drag: Option<crate::capture::Drag>,
    capture_pointer: Point,
    capture_region: Option<iced::Rectangle>,
    capture_job: Option<CaptureJob>,
    capture_card: Option<(crate::surface::capture::Card, PathBuf, u64)>,
    capture_serial: u64,
    card_surface: Option<window::Id>,
    pill_surface: Option<window::Id>,
    pill: Option<(String, bool)>,
    countdown: u8,
    recording: Option<(PathBuf, std::time::Instant)>,
    /// The workspace overview (screenshot 10) and its surface; the snap layouts and theirs.
    overview_surface: Option<window::Id>,
    overview: Option<crate::overview::Open>,
    snap_surface: Option<window::Id>,
    snap: Option<snap::Picker>,
    menu_glass: Option<(i32, i32, i32, i32)>,
    /// The applications pinned to the taskbar.
    pinned: amity_config::Pinned,
    /// Applications' notifications that went out of the centre (past its 50) and whose
    /// applications are still to be told so.
    closing: Vec<u32>,
    /// Whether a reading of the control centre has not come back yet.
    control_reading: bool,
    /// The sliders (brightness, volume): whether a change of each is under way, the
    /// value wanted since, and when one was last moved (a reading does not move it back
    /// while it is being moved).
    slider_out: [bool; 2],
    slider_wanted: [Option<f32>; 2],
    slid_at: Option<std::time::Instant>,
    /// The user's calendars as last read, and the number of the latest reading: what an
    /// earlier one brings is not taken.
    calendars: crate::calendar::Calendars,
    calendars_read: u64,
    /// The system's clocks, with the places that were looked up so far.
    clocks: crate::calendar::SystemClocks,
    /// The places whose clocks the calendar shows, as their file had them when the
    /// calendar opened or at the last minute since.
    places: Vec<amity_config::Place>,
    /// When the focus timer ends, while it runs, and the notifications it keeps back
    /// until then.
    focus_until: Option<std::time::Instant>,
    kept_back: Vec<Toast>,
    /// What Amity answered to requests that had waited, by the notification that
    /// offers each answer.
    answers: Vec<(u32, String)>,
    /// The id the next notification of the shell gets.
    next_toast: u32,
    /// The size of the screen, once the desktop has been laid out.
    screen: Option<iced::Size>,
    /// The shadow the compositor was last told the taskbar casts.
    taskbar_shadow: Option<GlassShadow>,
    /// The taskbar is off screen (auto-hide).
    taskbar_hidden: bool,
    /// The pointer brought the hidden taskbar back and is still on it.
    taskbar_revealed: bool,
    /// The strip at the screen edge that brings the hidden taskbar back.
    reveal_strip: Option<window::Id>,
    /// When old items were last cleared from the trash.
    trash_checked: Option<std::time::Instant>,
    /// The taskbar as shown: rebuilt whenever something it shows changes.
    bar: Taskbar,
    /// What stands on the desktop: the home folder, and what is in the user's Desktop
    /// folder as it was last read, and the places it is read from (on a thread of its
    /// own, whenever the folder changes).
    desktop: Vec<DesktopItem>,
    desktop_places: crate::desktop::Places,
    /// The desktop item that was pressed last, and when: a second press soon after
    /// opens it.
    desktop_pressed: Option<(usize, std::time::Instant)>,
    /// What the system last said of its Wi-Fi, sound and battery, and the seconds
    /// since it was asked.
    status: Status,
    status_age: u8,
    toasts: Vec<Toast>,
    /// Where what the shell shows is written for tests (development only).
    state_file: Option<PathBuf>,
}

/// What a wallpaper setting shows. A missing image file falls back to the ground colour.
fn backdrop_for(wallpaper: &Wallpaper) -> Backdrop {
    let image = |path: PathBuf| {
        if path.is_file() {
            // The first-run setup's session shows the wallpaper softened (screenshot 06).
            match setup_mode().then(|| blurred(&path)).flatten() {
                Some(soft) => Backdrop::Image(soft),
                None => Backdrop::Image(image::Handle::from_path(path)),
            }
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

/// What a capture is taken for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturePurpose {
    Save,
    Copy,
    Ask,
}

/// A capture being taken: what of the screen, for what, and the folder it is saved in.
#[derive(Clone, Debug)]
pub struct CaptureJob {
    area: iced::Rectangle,
    purpose: CapturePurpose,
    folder: String,
}

/// `message` after `milliseconds`.
fn later(milliseconds: u64, message: Message) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(milliseconds));
                let _ = sender.send(());
            });
            let _ = receiver.await;
        },
        move |()| message.clone(),
    )
}

/// Puts `bytes` of `kind` on the clipboard with `wl-copy` (a separate program), which keeps
/// offering them after it is started; `done` is said when it worked.
fn copy_to_clipboard(kind: &'static str, bytes: Vec<u8>, done: &'static str) -> Task<Message> {
    on_worker(
        move || {
            Some((|| -> Result<String, String> {
                use std::io::Write;
                let mut child = std::process::Command::new("wl-copy")
                    .args(["--type", kind])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|error| match error.kind() {
                        std::io::ErrorKind::NotFound => "wl-clipboard is not installed".to_owned(),
                        _ => error.to_string(),
                    })?;
                child
                    .stdin
                    .take()
                    .ok_or_else(|| "wl-copy has no input".to_owned())?
                    .write_all(&bytes)
                    .map_err(|error| error.to_string())?;
                let status = child.wait().map_err(|error| error.to_string())?;
                if status.success() {
                    Ok(done.to_owned())
                } else {
                    Err("wl-copy could not reach the clipboard".to_owned())
                }
            })())
        },
        |result| Message::CaptureCopied(result.unwrap_or_else(|| Err("That did not finish.".to_owned()))),
    )
}

fn surface_keys(event: iced::Event, status: event::Status, id: window::Id) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => match key {
            // Enter is handled by the search field when it has focus.
            Key::Named(Named::Enter) if status == event::Status::Captured => None,
            Key::Named(Named::Tab) if modifiers.shift() => Some(Message::BackTab(id)),
            // In the overview, Super with an arrow shows the next or previous workspace.
            Key::Named(Named::ArrowLeft) if modifiers.logo() => Some(Message::OverviewStep(-1)),
            Key::Named(Named::ArrowRight) if modifiers.logo() => Some(Message::OverviewStep(1)),
            Key::Named(
                Named::Escape
                | Named::ArrowDown
                | Named::ArrowUp
                | Named::ArrowLeft
                | Named::ArrowRight
                | Named::Tab
                | Named::Enter,
            ) => Some(Message::Key(id, key)),
            // The launcher's shortcuts.
            // The launcher's shortcuts, and those a menu shows.
            Key::Character(ref character) if modifiers.control() && !modifiers.alt() => {
                Some(Message::ControlKey(character.to_lowercase(), modifiers.shift()))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The picture of the application a window belongs to: its installed icon, or initials.
fn window_picture(window: &WindowInfo, catalogue: &[DesktopEntry]) -> Picture {
    app_picture(&window.app_id, catalogue)
}

/// The picture of an application by its id: its installed icon, or initials.
fn app_picture(app_id: &str, catalogue: &[DesktopEntry]) -> Picture {
    let wanted = app_id.to_lowercase();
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
        .unwrap_or_else(|| Picture::Initials(initials(&application_name(app_id, catalogue))))
}

/// The taskbar's buttons with the pinned applications first, in their order: a pinned
/// application's windows stand in its place, and one that is not running has a button
/// that starts it. `buttons` are those of `windows` in task order. Pins of applications
/// that are no longer installed are left out.
fn with_pins(
    buttons: Vec<AppButton>,
    pinned: &[String],
    windows: &[WindowInfo],
    catalogue: &[DesktopEntry],
) -> Vec<AppButton> {
    let ordered = task_order(windows);
    let mut left: Vec<Option<AppButton>> = buttons.into_iter().map(Some).collect();
    let mut out = Vec::new();
    for id in pinned {
        let Some(entry) = catalogue.iter().find(|entry| &entry.id == id) else {
            continue;
        };
        let mut running = false;
        for (at, window) in ordered.iter().enumerate() {
            if crate::logic::entry_for(&window.app_id, catalogue).is_some_and(|found| found.id == entry.id) {
                if let Some(button) = left.get_mut(at).and_then(Option::take) {
                    out.push(button);
                    running = true;
                }
            }
        }
        if !running {
            out.push(AppButton {
                name: entry.name.clone(),
                picture: entry_picture(entry),
                mark: Mark::None,
                press: Press::Launch(entry.id.clone()),
            });
        }
    }
    out.extend(left.into_iter().flatten());
    out
}

/// The desktop's menu (screenshot 20).
fn desktop_menu() -> Vec<menu::Row> {
    let item = |symbol, label: &str, keys, choice| menu::Row::Item {
        symbol: Some(symbol),
        emblem: false,
        label: label.to_owned(),
        keys,
        destructive: false,
        choice,
    };
    vec![
        menu::Row::Heading("Desktop"),
        item(
            Icon::FolderAdd,
            "New folder",
            Some(menu::Keys::ctrl_shift("n")),
            menu::Choice::NewFolder,
        ),
        item(
            Icon::FilePlus,
            "New file",
            Some(menu::Keys::ctrl("n")),
            menu::Choice::NewFile,
        ),
        item(
            Icon::CommandLine,
            "Open terminal here",
            Some(menu::Keys::ctrl("`")),
            menu::Choice::TerminalHere,
        ),
        menu::Row::Line,
        menu::Row::Item {
            symbol: None,
            emblem: true,
            label: "Ask Amity to tidy desktop".to_owned(),
            keys: None,
            destructive: false,
            choice: menu::Choice::TidyDesktop,
        },
        menu::Row::Line,
        item(
            Icon::Image,
            "Change wallpaper",
            None,
            menu::Choice::ChangeWallpaper,
        ),
        item(
            Icon::Monitor,
            "Display settings",
            None,
            menu::Choice::DisplaySettings,
        ),
    ]
}

/// Seconds since 1970.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// Plays the alert sound of Settings > Sound, when one is chosen and installed, through
/// the sound server (`pw-play`, a separate program).
fn alert() {
    let Some(file) = <amity_config::Sound as amity_config::Settings>::load().alert_file() else {
        return;
    };
    let started = std::process::Command::new("pw-play")
        .arg(&file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match started {
        // Waited for on a thread of its own, so that it leaves nothing behind.
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("alert".into())
                .spawn(move || child.wait());
        }
        Err(error) => eprintln!("amity-shell: the alert sound was not played: {error}"),
    }
}

/// The crash report that is kept for sending: the application, how it ended, the
/// details, and with "recovery details" its command line.
fn crash_report_text(dialog: &CrashDialog) -> String {
    let mut text = format!("{} quit unexpectedly\n", dialog.name);
    if let Some(ended) = &dialog.ended {
        text.push_str(&format!(
            "service: {}\nresult: {} ({} {})\n",
            ended.unit, ended.result, ended.code, ended.status
        ));
    }
    for (name, value, place) in &dialog.lines {
        text.push_str(&format!("{name:<10}{value}  {place}\n"));
    }
    if let Some(report) = &dialog.report {
        if dialog.include && !report.command.is_empty() {
            text.push_str(&format!("command line: {}\n", report.command));
        }
        for frame in &report.frames {
            text.push_str(&format!("  {}  {}\n", frame.function, frame.location));
        }
    }
    text
}

/// Makes a folder or an empty file named `base` in `folder`, or "base 2", "base 3" when
/// that is taken; never over what is there.
fn make_unique(folder: &std::path::Path, base: &str, as_folder: bool) -> std::io::Result<PathBuf> {
    for number in 1..=999 {
        let name = if number == 1 {
            base.to_owned()
        } else {
            format!("{base} {number}")
        };
        let path = folder.join(name);
        let made = if as_folder {
            std::fs::create_dir(&path)
        } else {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map(|_| ())
        };
        match made {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "every name is taken",
    ))
}

/// The taskbar of a running session: one button per window in creation order, the
/// clock, and the parts whose services exist. Parts without a service are not shown.
/// `amity` is what answers when Amity is asked, as last seen.
pub fn session_taskbar(
    windows: &[WindowInfo],
    focused: Option<u64>,
    catalogue: &[DesktopEntry],
    now: DateTime<Local>,
    appearance: &Appearance,
    amity: AmityLink,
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
            // The status symbols are the shell's to set, from what the system says
            // (`refresh_taskbar`). There are no workspaces yet. Amity's state is what its
            // stand-in reports (decision 0006).
            status: false,
            workspace: false,
            prompt: appearance.show_prompt,
            ..Sections::FULL
        },
        apps,
        agent: amity.agent(),
        offline: amity == AmityLink::Offline,
        // Set by the shell while the calendar is open.
        calendar_open: false,
        wifi_open: false,
        control_open: false,
        status: Status::default(),
        // There are no workspaces yet: nothing names one, and its place is not drawn.
        workspace: String::new(),
        time: now.format("%H:%M").to_string(),
        date: now.format("%a %-d %b").to_string(),
        icon_scale: appearance.icon_size.factor(),
    }
}

impl Shell {
    pub fn boot(connected: bool) -> (Self, Task<Message>) {
        let taskbar = window::Id::unique();
        let catalogue = amity_apps::installed_applications();
        let now = Local::now();
        let (appearance, appearance_stamp) = (Appearance::load(), Appearance::stamp());
        theme::set_accent(amity_ui::tokens::Accent::from_name(&appearance.accent).unwrap_or_default());
        theme::set_glass_opacity(appearance.glass_opacity());
        let amity_status = amityd::provider().status();
        let amity = AmityLink::of(&amity_status);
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
            bar: session_taskbar(&[], None, &catalogue, now, &appearance, amity),
            catalogue,
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            launch_error: None,
            prompt: LauncherState::default(),
            launcher_work: 0,
            app_launcher: Launcher::detect(),
            now,
            backdrop: backdrop_for(&appearance.wallpaper),
            appearance,
            appearance_stamp,
            amity,
            amity_source: amity_status.source,
            amity_last_answered: amity.answers().then_some(now),
            waiting: amityd::Queue::load(),
            sending: false,
            offline: None,
            offline_surface: None,
            offline_glass: None,
            sheet: None,
            sheet_surface: None,
            calendar: None,
            calendar_surface: None,
            calendar_month: (chrono::Datelike::year(&now), chrono::Datelike::month(&now)),
            calendar_glass: None,
            wifi: None,
            wifi_surface: None,
            wifi_glass: None,
            wifi_read: 0,
            wifi_age: 0,
            wifi_reading: false,
            wifi_task: 0,
            wifi_under_way: None,
            control: None,
            control_surface: None,
            control_glass: None,
            control_age: 0,
            cpu_before: None,
            control_task: 0,
            service: None,
            unsaved: Vec::new(),
            history: Vec::new(),
            closing: Vec::new(),
            spaces: None,
            spaces_stamp: None,
            opened_spaces: std::collections::HashSet::new(),
            restored: false,
            update_age: 0,
            updating: false,
            crash: None,
            crash_surface: None,
            launched: std::collections::HashMap::new(),
            identify: Vec::new(),
            identify_left: 0,
            menu: None,
            menu_surface: None,
            lock_surface: None,
            lock: None,
            install_surface: None,
            install_dialog: None,
            install_queue: std::collections::VecDeque::new(),
            install_busy: false,
            chooser: None,
            chooser_ask: None,
            chooser_queue: Vec::new(),
            chooser_surface: None,
            chooser_folder: None,
            prompt_surface: None,
            prompts: std::collections::VecDeque::new(),
            capture_surface: None,
            capture_tool: None,
            capture_drag: None,
            capture_pointer: Point::ORIGIN,
            capture_region: None,
            capture_job: None,
            capture_card: None,
            capture_serial: 0,
            card_surface: None,
            pill_surface: None,
            pill: None,
            countdown: 0,
            recording: None,
            overview_surface: None,
            overview: None,
            snap_surface: None,
            snap: None,
            menu_glass: None,
            pinned: amity_config::Pinned::current(),
            control_reading: false,
            slider_out: [false; 2],
            slider_wanted: [None; 2],
            slid_at: None,
            calendars: crate::calendar::Calendars::default(),
            calendars_read: 0,
            clocks: crate::calendar::SystemClocks::default(),
            places: Vec::new(),
            focus_until: None,
            kept_back: Vec::new(),
            answers: Vec::new(),
            next_toast: 1,
            screen: None,
            taskbar_shadow: None,
            taskbar_hidden: false,
            taskbar_revealed: false,
            reveal_strip: None,
            trash_checked: None,
            desktop: Vec::new(),
            desktop_places: crate::desktop::Places::of_session(),
            desktop_pressed: None,
            status: Status::default(),
            status_age: 0,
            toasts: Vec::new(),
            state_file: crate::debug::state_file(),
        };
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
        shell.sync_taskbar_glass();
        // The first-run setup's session (screenshot 06): the wallpaper and the setup only.
        if setup_mode() {
            return (shell, run_setup());
        }
        let toasts = shell.sync_toast_surface();
        let status = on_worker(crate::status::read_status, Message::StatusRead);
        (shell, Task::batch([open_taskbar, toasts, status]))
    }

    pub fn namespace() -> String {
        "amity-desktop".to_owned()
    }

    /// How the wallpaper is veiled: by what stands on the desktop.
    fn dim(&self) -> Dim {
        if self.crash_surface.is_some() {
            Dim::Crash
        } else if self.windows.iter().any(|window| !window.minimized) {
            Dim::Window
        } else if self.offline_surface.is_some() {
            Dim::Dialog
        } else {
            Dim::None
        }
    }

    /// Why Amity cannot be reached, and when it last answered: the line under the
    /// title of the offline dialog.
    fn offline_detail(&self) -> String {
        let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
        let reason = match (self.amity, self.amity_source) {
            (AmityLink::SignedOut, _) => "Nobody is signed in",
            _ if !has_default_route(&read("/proc/net/route"), &read("/proc/net/ipv6_route")) => {
                "No internet connection"
            }
            (_, amityd::Source::StandIn) => "The stand-in for Amity Cloud is acting offline",
            (_, amityd::Source::Cloud) => "Amity Cloud does not answer",
        };
        match self.amity_last_answered {
            Some(time) => format!("{reason} · last connected {}", time.format("%H:%M")),
            None => reason.to_owned(),
        }
    }

    /// The dialog's content as things are now, while the dialog is open. What the user
    /// did in it stays.
    fn refresh_offline(&mut self) {
        if self.offline.is_none() {
            return;
        }
        let detail = self.offline_detail();
        let waiting: Vec<String> = self
            .waiting
            .requests()
            .iter()
            .map(|request| request.text.clone())
            .collect();
        if let Some(dialog) = &mut self.offline {
            dialog.detail = detail;
            dialog.listed &= !waiting.is_empty();
            dialog.waiting = waiting;
        }
        self.sync_offline_glass();
    }

    /// Tells the compositor where the offline dialog's panel is, so that it blurs what
    /// is behind it. The place is known once the size of the screen is, and is told
    /// again only when it changes: every telling makes the compositor draw the screen
    /// anew.
    fn sync_offline_glass(&mut self) {
        let (Some(dialog), Some(screen), Some(_)) = (&self.offline, self.screen, self.offline_surface) else {
            return;
        };
        let (left, top, width, height) = offline::place(dialog, screen);
        let place = (left as i32, top as i32, width as i32, height as i32);
        if self.offline_glass == Some(place) {
            return;
        }
        self.offline_glass = Some(place);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-offline".to_owned(),
            regions: vec![GlassRegion {
                x: place.0,
                y: place.1,
                width: place.2,
                height: place.3,
                radius: offline::CORNER as u16,
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            }],
        });
    }

    /// Opens the dialog that says Amity cannot be reached. It takes the place of the
    /// launcher and of the power dialog: one of the shell's dialogs at a time has the
    /// keyboard.
    fn open_offline(&mut self) -> Task<Message> {
        let close_launcher = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        let close_power = self.close_power();
        if self.offline_surface.is_some() {
            self.refresh_offline();
            return Task::batch([close_launcher, close_power]);
        }
        self.offline = Some(OfflineDialog::default());
        let id = window::Id::unique();
        self.offline_surface = Some(id);
        self.refresh_offline();
        // The desktop is veiled while the dialog stands on it.
        self.sync_taskbar_glass();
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
                namespace: Some("amity-offline".to_owned()),
            },
            id,
        });
        Task::batch([close_launcher, close_power, open])
    }

    fn close_offline(&mut self) -> Task<Message> {
        self.offline = None;
        self.offline_glass = None;
        match self.offline_surface.take() {
            Some(id) => {
                self.sync_taskbar_glass();
                Task::done(Message::RemoveWindow(id))
            }
            None => Task::none(),
        }
    }

    /// Opens the shortcut sheet, with the keys as the settings have them now.
    fn open_sheet(&mut self) -> Task<Message> {
        if self.sheet_surface.is_some() {
            return Task::none();
        }
        // One of the shell's dialogs at a time has the keyboard.
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        self.sheet = Some(SheetState::of(&amity_config::shortcuts::Shortcuts::stored()));
        let id = window::Id::unique();
        self.sheet_surface = Some(id);
        // The whole surface is a scrim: the desktop behind it is blurred beyond
        // recognition.
        channel::send(&ShellMessage::Glass {
            namespace: "amity-shortcuts".to_owned(),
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
                namespace: Some("amity-shortcuts".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_sheet(&mut self) -> Task<Message> {
        self.sheet = None;
        match self.sheet_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// How much of the screen's edge the taskbar takes, with its distance from the edge.
    fn taskbar_reserved(&self) -> f32 {
        (taskbar::HEIGHT as i32 + TASKBAR_BOTTOM_MARGIN) as f32
    }

    /// What is left of the focus timer, while it runs.
    fn focus_left(&self) -> Option<std::time::Duration> {
        self.focus_until
            .map(|until| until.saturating_duration_since(std::time::Instant::now()))
    }

    /// Puts the calendar together again from the time, the month that is shown, the
    /// calendars as last read and the focus timer.
    fn refresh_calendar(&mut self) {
        if self.calendar.is_none() {
            return;
        }
        self.calendar = Some(CalendarState::of(
            self.now.naive_local(),
            self.now.timestamp(),
            self.calendar_month,
            &self.calendars,
            &self.places,
            &self.clocks,
            self.focus_left(),
        ));
    }

    /// Reads which places' clocks the calendar shows.
    fn read_places(&mut self) {
        self.places = <amity_config::WorldClocks as amity_config::Settings>::load().places;
    }

    /// Tells the compositor where the calendar's panel is, so that it blurs what is
    /// behind it. Only when the place is another than it was told.
    fn sync_calendar_glass(&mut self) {
        let (Some(screen), Some(_)) = (self.screen, self.calendar_surface) else {
            return;
        };
        let (left, top, width, height) =
            calendar::place(screen, self.appearance.taskbar_position, self.taskbar_reserved());
        let place = (left as i32, top as i32, width as i32, height as i32);
        if self.calendar_glass == Some(place) {
            return;
        }
        self.calendar_glass = Some(place);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-calendar".to_owned(),
            regions: vec![GlassRegion {
                x: place.0,
                y: place.1,
                width: place.2,
                height: place.3,
                radius: calendar::CORNER as u16,
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            }],
        });
    }

    /// Tells the compositor where the Wi-Fi picker's panel is, so that it blurs what is
    /// behind it. Only when the place is another than it was told: the panel grows and
    /// shrinks with what it lists.
    fn sync_wifi_glass(&mut self) {
        let (Some(screen), Some(_), Some(picker)) = (self.screen, self.wifi_surface, &self.wifi) else {
            return;
        };
        let reserved = self.taskbar_reserved();
        let (height, _) = wifi::layout(picker, wifi::available(screen, reserved));
        let (left, top) = wifi::place(
            screen,
            self.appearance.taskbar_position,
            reserved,
            picker.button,
            height,
        );
        let place = (left as i32, top as i32, wifi::WIDTH as i32, height as i32);
        if self.wifi_glass == Some(place) {
            return;
        }
        self.wifi_glass = Some(place);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-wifi".to_owned(),
            regions: vec![GlassRegion {
                x: place.0,
                y: place.1,
                width: place.2,
                height: place.3,
                radius: wifi::CORNER as u16,
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            }],
        });
    }

    /// Asks NetworkManager for the computer's Wi-Fi, off the interface's thread; with
    /// `scan`, it may look for networks first.
    fn read_wifi(&mut self, scan: bool) -> Task<Message> {
        self.wifi_read += 1;
        self.wifi_age = 0;
        self.wifi_reading = true;
        let reading = self.wifi_read;
        on_worker(
            move || Some(amity_net::read(&amity_net::Nmcli, scan)),
            move |wifi| Message::WifiRead(reading, wifi),
        )
    }

    /// Opens the Wi-Fi picker above its taskbar button, which stands at `button` in the
    /// taskbar.
    fn open_wifi(&mut self, button: iced::Rectangle) -> Task<Message> {
        if self.wifi_surface.is_some() {
            return Task::none();
        }
        // One of the shell's dialogs at a time has the keyboard.
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_control(),
        ]);
        self.wifi = Some(WifiPicker {
            cloud: self.amity == AmityLink::Cloud,
            button: TASKBAR_SIDE_MARGIN as f32 + button.x,
            // A request made before the picker was closed may still be under way.
            busy: self.wifi_under_way.clone(),
            ..WifiPicker::default()
        });
        let id = window::Id::unique();
        self.wifi_surface = Some(id);
        self.wifi_glass = None;
        self.sync_wifi_glass();
        self.bar.wifi_open = true;
        let read = self.read_wifi(true);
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
                namespace: Some("amity-wifi".to_owned()),
            },
            id,
        });
        Task::batch([close, read, open])
    }

    fn close_wifi(&mut self) -> Task<Message> {
        // What was typed for a password does not stay behind.
        self.wifi = None;
        self.wifi_glass = None;
        self.bar.wifi_open = false;
        match self.wifi_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// Asks NetworkManager for something that takes a while, off the interface's
    /// thread; the picker says `saying` meanwhile. One request at a time: none is made
    /// while an earlier one is under way, whether or not the picker was closed since.
    fn ask_network_manager(
        &mut self,
        saying: String,
        joining: Option<String>,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Task<Message> {
        if self.wifi_under_way.is_some() {
            return Task::none();
        }
        let Some(picker) = &mut self.wifi else {
            return Task::none();
        };
        picker.busy = Some(saying.clone());
        picker.problem = None;
        picker.joining = joining;
        self.wifi_under_way = Some(saying);
        self.wifi_task += 1;
        let task = self.wifi_task;
        self.sync_wifi_glass();
        // A worker that died has not done what it was asked: that is said, not taken for
        // success.
        on_worker(
            move || Some(work().err()),
            move |done: Option<Option<String>>| {
                Message::WifiDone(
                    task,
                    done.unwrap_or_else(|| Some("The request ended unexpectedly.".to_owned())),
                )
            },
        )
    }

    /// Connects to the network that is opened for its password or named by the user,
    /// with what was typed.
    fn connect_wifi(&mut self) -> Task<Message> {
        let Some(picker) = &self.wifi else {
            return Task::none();
        };
        let Some((device, wifi)) = picker
            .wifi
            .as_ref()
            .and_then(|wifi| Some((wifi.device.clone()?, wifi)))
        else {
            return Task::none();
        };
        if picker.busy.is_some() {
            return Task::none();
        }
        let typed = Some(picker.password.clone()).filter(|password| !password.is_empty());
        // What is missing is said before NetworkManager is asked.
        let missing = match (&picker.naming, &picker.chosen) {
            (Some(name), _) if name.trim().is_empty() => Some("Type the network's name."),
            (None, Some(_)) if typed.is_none() => Some("Type the network's password."),
            _ => None,
        };
        if let Some(missing) = missing {
            if let Some(picker) = &mut self.wifi {
                picker.problem = Some(missing.to_owned());
            }
            self.sync_wifi_glass();
            return Task::none();
        }
        let network = match (&picker.naming, &picker.chosen) {
            (Some(name), _) if !name.trim().is_empty() => amity_net::Network {
                ssid: name.trim().to_owned(),
                // A named network with a password is taken to be secured the usual way.
                security: if typed.is_some() {
                    "WPA2".to_owned()
                } else {
                    String::new()
                },
                hidden: true,
                ..amity_net::Network::default()
            },
            (None, Some(chosen)) => match wifi.others.iter().find(|network| &network.ssid == chosen) {
                Some(network) => network.clone(),
                None => return Task::none(),
            },
            _ => return Task::none(),
        };
        self.join_wifi(device, network, typed)
    }

    /// Connects the Wi-Fi device to a network, with a password if one was typed.
    fn join_wifi(
        &mut self,
        device: String,
        network: amity_net::Network,
        password: Option<String>,
    ) -> Task<Message> {
        let kept = self
            .wifi
            .as_ref()
            .and_then(|picker| picker.wifi.as_ref())
            .map(|wifi| wifi.kept.clone())
            .unwrap_or_default();
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute());
        let saying = format!("Connecting to {}…", ellipsize(&network.ssid, 24));
        let joining = Some(network.ssid.clone());
        self.ask_network_manager(saying, joining, move || {
            let runtime = runtime.ok_or("The session has no place to hand the password over.")?;
            amity_net::connect(
                &amity_net::Nmcli,
                &device,
                &network,
                password.as_deref(),
                &kept,
                &runtime,
            )
        })
    }

    /// Opens the calendar above the clock, on this month, and reads the user's
    /// calendars off the interface's thread: what was read last is shown until then.
    fn open_calendar(&mut self) -> Task<Message> {
        if self.calendar_surface.is_some() {
            return Task::none();
        }
        // One of the shell's dialogs at a time has the keyboard.
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_wifi(),
            self.close_control(),
        ]);
        let read = {
            self.now = Local::now();
            self.calendar_month = (
                chrono::Datelike::year(&self.now),
                chrono::Datelike::month(&self.now),
            );
            self.calendar = Some(CalendarState::default());
            self.read_places();
            self.refresh_calendar();
            self.calendars_read += 1;
            let reading = self.calendars_read;
            Task::perform(
                async move {
                    let (sender, receiver) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let read =
                            crate::calendar::folder().map(|folder| crate::calendar::Calendars::read(&folder));
                        let _ = sender.send(read.unwrap_or_default());
                    });
                    receiver.await.ok()
                },
                move |read| Message::CalendarsRead(reading, read),
            )
        };
        let id = window::Id::unique();
        self.calendar_surface = Some(id);
        self.calendar_glass = None;
        self.sync_calendar_glass();
        self.bar.calendar_open = true;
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
                namespace: Some("amity-calendar".to_owned()),
            },
            id,
        });
        Task::batch([close, read, open])
    }

    fn close_calendar(&mut self) -> Task<Message> {
        self.calendar = None;
        self.calendar_glass = None;
        self.bar.calendar_open = false;
        match self.calendar_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// Starts the focus timer, or stops it. While it runs the shell's notifications are
    /// kept back; they are shown when it ends.
    fn toggle_focus(&mut self) -> Task<Message> {
        if self.focus_until.is_some() {
            return self.end_focus(false);
        }
        self.focus_until = Some(std::time::Instant::now() + CalendarState::FOCUS);
        self.refresh_calendar();
        Task::none()
    }

    /// Ends the focus timer: because its time ran out (`over`), or because it was
    /// stopped. What was kept back is shown, the newest first.
    fn end_focus(&mut self, over: bool) -> Task<Message> {
        self.focus_until = None;
        let kept = std::mem::take(&mut self.kept_back);
        for toast in kept {
            self.toasts.insert(0, toast);
        }
        if over {
            self.notify(
                ToastKind::Information,
                "Focus time is over",
                format!("{} minutes", CalendarState::FOCUS.as_secs() / 60),
                &[("Dismiss", "dismiss")],
            );
        }
        self.refresh_calendar();
        self.sync_toast_surface()
    }

    /// Once a second: the focus timer counts down, and ends when its time is over. The
    /// rest of the calendar is put together again by the minute, not here.
    fn second(&mut self) -> Task<Message> {
        match self.focus_until {
            Some(until) if std::time::Instant::now() >= until => self.end_focus(true),
            Some(_) => {
                let left = self.focus_left();
                if let Some(calendar) = &mut self.calendar {
                    calendar.count(left);
                }
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// Says in a notification that something could not be started.
    /// Says that something asked for from a menu was not made, and why.
    fn say_not_made(&mut self, what: &str, problem: String) -> Task<Message> {
        eprintln!("amity-shell: {what} could not be made: {problem}");
        self.tell(
            ToastKind::Failure,
            &format!("{what} could not be made"),
            problem,
            &[("Dismiss", "dismiss")],
        );
        self.sync_toast_surface()
    }

    fn say_not_started(&mut self, what: &str, problem: String) -> Task<Message> {
        eprintln!("amity-shell: {what} could not be started: {problem}");
        self.tell(
            ToastKind::Failure,
            &format!("{} could not be started", ellipsize(what, toast::NAME_FITS)),
            problem,
            &[("Dismiss", "dismiss")],
        );
        self.sync_toast_surface()
    }

    /// Starts a terminal in the home directory (the shortcut "Open Terminal").
    fn start_terminal(&mut self) -> Task<Message> {
        let Some(mut entry) = terminal(&self.catalogue).cloned() else {
            return self.say_not_started("A terminal", "none is installed".to_owned());
        };
        entry.path = home_directory().filter(|home| home.is_dir());
        match self.start_app(&entry, &[]) {
            Ok(_) => Task::none(),
            Err(error) => self.say_not_started(&entry.name.clone(), error.to_string()),
        }
    }

    /// Runs the command of the user's own shortcut that has these keys in the settings
    /// as they are now. The compositor read the settings before the keys were pressed:
    /// a shortcut that was removed or changed since then is not there to be run.
    fn run_shortcut(&mut self, keys: &str) -> Task<Message> {
        let shortcuts = amity_config::shortcuts::Shortcuts::stored();
        let found = amity_config::shortcuts::Chord::parse(keys)
            .and_then(|chord| shortcuts.custom_with(&chord))
            .and_then(|index| Some((index, shortcuts.custom.get(index)?)));
        let Some((index, shortcut)) = found else {
            return Task::none();
        };
        let name = if shortcut.name.trim().is_empty() {
            "The command".to_owned()
        } else {
            shortcut.name.clone()
        };
        let entry = DesktopEntry {
            id: format!("amity-shortcut-{index}"),
            name: name.clone(),
            generic_name: None,
            comment: None,
            exec: shortcut.command.clone(),
            icon: None,
            terminal: false,
            path: None,
            startup_wm_class: None,
            categories: Vec::new(),
            keywords: Vec::new(),
            source: PathBuf::new(),
        };
        match self.start_app(&entry, &[]) {
            Ok(_) => Task::none(),
            Err(error) => self.say_not_started(&name, error.to_string()),
        }
    }

    /// Asks how Amity's link is, off the interface's thread.
    fn look_at_amity(&self) -> Task<Message> {
        on_worker(|| Some(amityd::provider().status()), Message::AmitySeen)
    }

    /// Amity's link was looked at. When Amity answers again, the dialog that said it
    /// could not be reached has nothing left to say, and what waited is sent.
    fn amity_seen(&mut self, status: Option<amityd::Status>) -> Task<Message> {
        if let Some(dialog) = &mut self.offline {
            dialog.trying = false;
        }
        let Some(status) = status else {
            return Task::none();
        };
        let link = AmityLink::of(&status);
        let changed = link != self.amity;
        self.amity = link;
        self.amity_source = status.source;
        if link.answers() {
            self.amity_last_answered = Some(Local::now());
        }
        if changed {
            self.refresh_taskbar();
            if self.launcher.is_some() {
                self.prompt.link = link;
            }
        }
        if link.answers() {
            let close = self.close_offline();
            return Task::batch([close, self.send_waiting()]);
        }
        self.refresh_offline();
        Task::none()
    }

    /// Sends the request that has waited longest, if Amity answers and none is on its
    /// way. It leaves the queue when its answer is here.
    fn send_waiting(&mut self) -> Task<Message> {
        if self.sending || !self.amity.answers() {
            return Task::none();
        }
        let Some(request) = self.waiting.requests().first().cloned() else {
            return Task::none();
        };
        self.sending = true;
        on_worker(
            move || {
                let result = amityd::provider().ask(&request);
                Some(Asked { request, result })
            },
            Message::WaitingSent,
        )
    }

    /// Shows a notification of the shell's own, the newest first. While the focus timer
    /// runs it is kept back and shown when the timer ends.
    fn notify(&mut self, kind: ToastKind, title: &str, detail: String, actions: &[(&str, &str)]) -> u32 {
        self.post(kind, title, detail, actions, false)
    }

    /// Says what came of something the user has just done (a press that could not open
    /// an item, keys that could not start a program). It is shown at once, also while
    /// the focus timer runs: the user is waiting for it, and nothing else would say
    /// that the press did nothing.
    fn tell(&mut self, kind: ToastKind, title: &str, detail: String, actions: &[(&str, &str)]) -> u32 {
        if kind == ToastKind::Failure {
            alert();
        }
        self.post(kind, title, detail, actions, true)
    }

    fn post(
        &mut self,
        kind: ToastKind,
        title: &str,
        detail: String,
        actions: &[(&str, &str)],
        at_once: bool,
    ) -> u32 {
        /// No more are kept back than anyone would read afterwards.
        const KEPT_BACK: usize = 20;
        let id = self.next_toast;
        self.next_toast += 1;
        let toast = Toast {
            id,
            kind,
            title: title.to_owned(),
            // The line under the title is one line: what is longer is shortened.
            detail: ellipsize(&detail, toast::DETAIL_FITS),
            age: "now".to_owned(),
            actions: actions
                .iter()
                .map(|(label, key)| ToastAction {
                    label: (*label).to_owned(),
                    key: (*key).to_owned(),
                })
                .collect(),
            source: None,
            at: Some(std::time::SystemTime::now()),
            resident: false,
            until: None,
        };
        /// No more are shown at the top right at once; the older make way there and stay
        /// in the notification centre.
        const SHOWN: usize = 5;
        self.keep(toast.clone());
        if self.focus_until.is_some() && !at_once {
            if self.kept_back.len() >= KEPT_BACK {
                self.kept_back.remove(0);
            }
            self.kept_back.push(toast);
        } else if self.control_surface.is_none() {
            // While the control centre is open it shows in its column.
            self.toasts.insert(0, toast);
            self.toasts.truncate(SHOWN);
        }
        id
    }

    /// Keeps a notification for the notification centre, the newest first; the oldest
    /// make way after 50.
    fn keep(&mut self, toast: Toast) {
        const KEPT: usize = 50;
        self.history.retain(|kept| kept.id != toast.id);
        self.history.insert(0, toast);
        // An application's notification that leaves the centre is gone: its application
        // is told (when it is not still shown or kept back).
        while self.history.len() > KEPT {
            if let Some(gone) = self.history.pop() {
                let elsewhere = self
                    .toasts
                    .iter()
                    .chain(self.kept_back.iter())
                    .any(|toast| toast.id == gone.id);
                if let (Some((_, number)), false) = (gone.source, elsewhere) {
                    self.closing.push(number);
                }
            }
        }
        self.sync_control_glass();
    }

    /// Shows a notification an application sent, or puts it in the place of the one it
    /// replaces. It is kept back while the focus timer runs, as the shell's own are.
    fn post_app(&mut self, notification: crate::notifications::AppNotification) -> Task<Message> {
        // Its own actions, or "Dismiss" when it has none: in both its first showing and
        // its replacements.
        let mut actions: Vec<ToastAction> = notification
            .actions
            .iter()
            .map(|(key, label)| ToastAction {
                label: label.clone(),
                key: key.clone(),
            })
            .collect();
        if actions.is_empty() {
            actions.push(ToastAction {
                label: "Dismiss".to_owned(),
                key: "dismiss".to_owned(),
            });
        }
        let until = notification
            .shown_for
            .map(|shown| std::time::Instant::now() + shown);
        // What kind it is, from its category where it says one: something done, something
        // that failed; else from its urgency.
        let category = notification.category.as_str();
        let kind = if category.ends_with(".error") || category.ends_with(".failed") {
            ToastKind::Failure
        } else if category.ends_with(".complete") || category.ends_with(".done") {
            ToastKind::Success
        } else if notification.urgency >= 2 {
            ToastKind::Warning
        } else {
            ToastKind::Information
        };
        // A title is one line, shortened to what fits beside the age.
        let title = ellipsize(
            if notification.summary.is_empty() {
                &notification.app
            } else {
                &notification.summary
            },
            40,
        );
        let detail = notification.body.lines().next().unwrap_or("").to_owned();
        let source = Some((notification.app.clone(), notification.id));
        // One that takes the place of one shown before keeps its place.
        let mut replaced = false;
        for toast in self
            .toasts
            .iter_mut()
            .chain(self.kept_back.iter_mut())
            .chain(self.history.iter_mut())
        {
            // Only the application that sent it replaces it.
            if toast.source == source && notification.replaces {
                toast.kind = kind;
                toast.title = title.clone();
                toast.detail = ellipsize(&detail, toast::DETAIL_FITS);
                toast.actions = actions.clone();
                toast.resident = notification.resident;
                toast.at = Some(std::time::SystemTime::now());
                if toast.until.is_some() {
                    toast.until = until;
                }
                replaced = true;
            }
        }
        if replaced {
            // A replaced notification is new again: first in the centre.
            if let Some(at) = self.history.iter().position(|toast| toast.source == source) {
                let toast = self.history.remove(at);
                self.history.insert(0, toast);
            }
            self.sync_control_glass();
            return self.sync_toast_surface();
        }
        let labels: Vec<(&str, &str)> = actions
            .iter()
            .map(|action| (action.label.as_str(), action.key.as_str()))
            .collect();
        let id = self.notify(kind, &title, detail, &labels);
        for toast in self
            .toasts
            .iter_mut()
            .chain(self.kept_back.iter_mut())
            .chain(self.history.iter_mut())
        {
            if toast.id == id {
                toast.source = source.clone();
                toast.resident = notification.resident;
                toast.until = until;
            }
        }
        self.sync_toast_surface()
    }

    /// Sends a signal to an application through the notification service.
    fn signal(
        &self,
        send: impl std::future::Future<Output = Result<(), String>> + Send + 'static,
    ) -> Task<Message> {
        Task::perform(send, Message::ServiceSent)
    }

    /// Takes a notification away (shown, kept back and kept), telling its application
    /// why when it sent it.
    fn take_notification(&mut self, id: u32, why: crate::notifications::Closed) -> Task<Message> {
        let source = self
            .toasts
            .iter()
            .chain(self.kept_back.iter())
            .chain(self.history.iter())
            .find(|toast| toast.id == id)
            .and_then(|toast| toast.source.clone());
        self.toasts.retain(|toast| toast.id != id);
        self.kept_back.retain(|toast| toast.id != id);
        self.history.retain(|toast| toast.id != id);
        let told = match (source, self.service.clone()) {
            (Some((_, number)), Some(connection)) => {
                self.signal(crate::notifications::closed(connection, number, why))
            }
            _ => Task::none(),
        };
        Task::batch([self.sync_toast_surface(), told, self.sync_control_glass_task()])
    }

    fn sync_control_glass_task(&mut self) -> Task<Message> {
        self.sync_control_glass();
        Task::none()
    }

    /// Tells the compositor where the control centre's glass is: its panel and the cards
    /// of the notification column.
    fn sync_control_glass(&mut self) {
        let (Some(screen), Some(_)) = (self.screen, self.control_surface) else {
            return;
        };
        let (position, reserved) = (self.appearance.taskbar_position, self.taskbar_reserved());
        let (left, top) = control::place(screen, position, reserved);
        let mut places = vec![(
            left as i32,
            top as i32,
            control::WIDTH as i32,
            control::HEIGHT as i32,
        )];
        for (x, y, width, height) in control::cards(screen, position, reserved, &self.history) {
            places.push((x as i32, y as i32, width as i32, height as i32));
        }
        if self.control_glass.as_ref() == Some(&places) {
            return;
        }
        let regions = places
            .iter()
            .enumerate()
            .map(|(index, place)| GlassRegion {
                x: place.0,
                y: place.1,
                width: place.2,
                height: place.3,
                radius: if index == 0 {
                    control::CORNER as u16
                } else {
                    control::CARD_CORNER as u16
                },
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            })
            .collect();
        self.control_glass = Some(places);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-control".to_owned(),
            regions,
        });
    }

    /// Reads what the control centre shows of the computer, off the interface's thread.
    /// Session restore (docs/specs/session-restore.md): once per sign-in, the applications
    /// of the windows the compositor recorded are started again, each in its workspace, and
    /// their windows go back where they were. An application that already runs in its
    /// workspace is not started again; a workspace that does not restore its session
    /// (Settings > Desktops & workspaces) keeps no records.
    fn restore_session(&mut self) {
        // The shell may start again within a session: the mark lives as long as the
        // session's runtime folder.
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
            return;
        };
        let mark = runtime.join("amityos").join("session-restored");
        if mark.exists() {
            return;
        }
        let _ = std::fs::create_dir_all(runtime.join("amityos"));
        if let Err(error) = std::fs::write(&mark, b"") {
            eprintln!("amity-shell: the session cannot be marked as restored: {error}");
            return;
        }
        self.read_spaces();
        let Some((places, catalog)) = &self.spaces else {
            return;
        };
        let loaded = amity_spaces::session::load(places, catalog);
        for (space, why) in &loaded.invalid {
            eprintln!("amity-shell: the windows of workspace {space} cannot come back: {why}");
        }
        let windows = &self.windows;
        let plan = amity_spaces::session::plan_restore(&loaded.records, catalog, |space, app| {
            windows
                .iter()
                .any(|window| window.space == space && window.app_id == app)
        });
        for record in plan.launches {
            let Some(entry) = crate::logic::entry_for(&record.app, &self.catalogue).cloned() else {
                eprintln!(
                    "amity-shell: {} is not installed: its window does not come back",
                    record.app
                );
                continue;
            };
            let targets: Vec<String> = if record.argument.is_empty() {
                Vec::new()
            } else {
                vec![record.argument.clone()]
            };
            // Its workspace's applications are not started again when it is shown.
            self.opened_spaces.insert(record.space);
            if let Err(error) = self.start_app_in(&entry, &targets, record.space) {
                eprintln!("amity-shell: {} did not start again: {error}", entry.name);
            }
        }
    }

    /// The session was locked: the lock screen opens over everything, and what was open
    /// closes.
    fn open_lock(&mut self) -> Task<Message> {
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
            self.close_snap(),
            self.close_overview(),
            self.close_capture_quietly(),
            self.close_install(),
        ]);
        if self.lock.is_none() {
            let user = std::env::var("USER").unwrap_or_default();
            let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
            let name = real_name(&passwd, &user);
            let name = if name.is_empty() { user.clone() } else { name };
            let avatar = PathBuf::from("/var/lib/AccountsService/icons").join(&user);
            self.lock = Some(crate::surface::lock::Lock {
                time: self.now.format("%H:%M").to_string(),
                date: self.now.format("%A, %-d %B").to_string(),
                initial: name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
                user: name,
                avatar: (!user.is_empty() && avatar.is_file()).then_some(avatar),
                away: Vec::new(),
                password: String::new(),
                checking: false,
                said: None,
            });
        }
        Task::batch([close, self.show_lock_surface()])
    }

    fn show_lock_surface(&mut self) -> Task<Message> {
        if self.lock_surface.is_some() {
            return Task::none();
        }
        let id = window::Id::unique();
        self.lock_surface = Some(id);
        Task::batch([Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((0, 0)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(-1),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-lock".to_owned()),
            },
            id,
        })])
    }

    /// Checks the password (or the security key) with PAM through `amity-auth`, a separate
    /// program.
    fn check_lock(&mut self, key: bool) -> Task<Message> {
        let Some(lock) = &mut self.lock else {
            return Task::none();
        };
        if lock.checking || (!key && lock.password.is_empty()) {
            return Task::none();
        }
        lock.checking = true;
        lock.said = key.then(|| ("Touch your security key".to_owned(), false));
        let password = if key {
            String::new()
        } else {
            std::mem::take(&mut lock.password)
        };
        let service = if key { "amity-lock-key" } else { "amity-lock" };
        on_worker(
            move || {
                use std::io::Write;
                let result = (|| -> Result<(), String> {
                    let mut child = std::process::Command::new("amity-auth")
                        .arg(service)
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .map_err(|error| format!("the password cannot be checked: {error}"))?;
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(password.as_bytes());
                    }
                    let mut password = password.into_bytes();
                    password.iter_mut().for_each(|byte| *byte = 0);
                    let output = child.wait_with_output().map_err(|error| error.to_string())?;
                    if output.status.success() {
                        return Ok(());
                    }
                    let said = String::from_utf8_lossy(&output.stdout);
                    let why = said
                        .lines()
                        .filter_map(|line| line.strip_prefix("error: "))
                        .last()
                        .unwrap_or("it was refused")
                        .to_owned();
                    Err(why)
                })();
                Some(result)
            },
            move |result| Message::LockChecked(result, key),
        )
    }

    /// The lock screen's state for tests (debug state).
    pub fn lock_state(&self) -> serde_json::Value {
        match &self.lock {
            Some(lock) => serde_json::json!({
                "time": lock.time, "date": lock.date, "user": lock.user, "initial": lock.initial,
                "away": lock.away.iter().map(|away| (away.title.clone(), away.body.clone())).collect::<Vec<_>>(),
                "typed": lock.password.chars().count(), "checking": lock.checking,
                "said": lock.said.as_ref().map(|(words, failed)| (words.clone(), *failed)),
            }),
            None => serde_json::Value::Null,
        }
    }

    /// Opens the install dialog (screenshot 22) for what Flatpak said of an application.
    fn open_install(&mut self, offer: crate::install::Offer) -> Task<Message> {
        self.install_dialog = Some(crate::surface::install::Dialog {
            offer,
            installing: false,
            error: None,
        });
        if self.install_surface.is_some() {
            return Task::none();
        }
        let close = Task::batch([self.close_menu(), self.close_launcher(), self.close_overview()]);
        let id = window::Id::unique();
        self.install_surface = Some(id);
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
                namespace: Some("amity-install".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_install(&mut self) -> Task<Message> {
        self.install_dialog = None;
        self.install_busy = false;
        let closed = match self.install_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        };
        Task::batch([closed, self.next_install()])
    }

    /// Something to install was asked for: it is read now, or after those asked before it
    /// (a kit asks for several), at most 16 waiting.
    fn ask_install(&mut self, what: String) -> Task<Message> {
        let shown = self
            .install_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.offer.id == what);
        if !shown && !self.install_queue.contains(&what) && self.install_queue.len() < 16 {
            self.install_queue.push_back(what);
        }
        self.next_install()
    }

    /// Reads the next thing asked to be installed, when nothing else is read or shown.
    fn next_install(&mut self) -> Task<Message> {
        if self.install_busy {
            return Task::none();
        }
        let Some(what) = self.install_queue.pop_front() else {
            return Task::none();
        };
        self.install_busy = true;
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let asked = what.clone();
        on_worker(
            move || Some(crate::install::read(&asked, &home)),
            move |result| Message::InstallRead(what.clone(), result),
        )
    }

    /// The desktop portal asks whether an application may have something: the prompt is
    /// shown (after those asked before it).
    /// An application asks which file to open or where to save: the dialog is shown, or
    /// the request waits for the one shown.
    fn ask_chooser(&mut self, ask: std::sync::Arc<crate::notifications::ChooseAsk>) -> Task<Message> {
        if self.chooser_ask.is_some() {
            if self.chooser_queue.len() >= 8 {
                ask.answer(crate::notifications::Chosen {
                    code: 2,
                    paths: Vec::new(),
                    filter: None,
                });
            } else {
                self.chooser_queue.push(ask);
            }
            return Task::none();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let workspaces = amity_fs::projects::find(&home, 6)
            .into_iter()
            .map(|project| crate::chooser::Place {
                name: project.name,
                path: project.path,
            })
            .collect();
        let app = crate::logic::entry_for(&ask.app_id, &self.catalogue)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| application_name(&ask.app_id, &self.catalogue));
        self.chooser = Some(crate::chooser::Chooser::new(
            ask.request.clone(),
            app,
            home,
            workspaces,
            self.chooser_folder.clone(),
        ));
        self.chooser_ask = Some(ask);
        if self.chooser_surface.is_some() {
            return iced::widget::operation::focus(crate::surface::chooser::NAME_ID);
        }
        let close = Task::batch([self.close_menu(), self.close_launcher(), self.close_overview()]);
        let id = window::Id::unique();
        self.chooser_surface = Some(id);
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
                namespace: Some("amity-chooser".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    /// Answers the file chooser's request and shows the next one, or closes the dialog.
    fn finish_chooser(&mut self, chosen: crate::notifications::Chosen) -> Task<Message> {
        if let Some(ask) = self.chooser_ask.take() {
            ask.answer(chosen);
        }
        self.chooser = None;
        if !self.chooser_queue.is_empty() {
            let next = self.chooser_queue.remove(0);
            return self.ask_chooser(next);
        }
        match self.chooser_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    fn cancel_chooser(&mut self) -> Task<Message> {
        self.finish_chooser(crate::notifications::Chosen {
            code: 1,
            paths: Vec::new(),
            filter: None,
        })
    }

    /// The confirm button, or Enter: the files chosen go back to the application.
    fn confirm_chooser(&mut self) -> Task<Message> {
        let Some(chooser) = &mut self.chooser else {
            return Task::none();
        };
        match chooser.confirm() {
            Some(paths) => {
                let filter = chooser.filter;
                self.chooser_folder = paths.first().and_then(|path| {
                    if matches!(
                        chooser.request.mode,
                        crate::chooser::Mode::Open { directory: true, .. }
                    ) {
                        Some(path.clone())
                    } else {
                        path.parent().map(|parent| parent.to_owned())
                    }
                });
                self.finish_chooser(crate::notifications::Chosen {
                    code: 0,
                    paths,
                    filter,
                })
            }
            None => iced::widget::operation::focus(crate::surface::chooser::NAME_ID),
        }
    }

    fn ask_permission(&mut self, ask: std::sync::Arc<crate::notifications::AccessAsk>) -> Task<Message> {
        // At most a few wait: an application cannot fill the screen with prompts.
        if self.prompts.len() >= 8 {
            ask.answer(crate::notifications::Answer::Deny);
            return Task::none();
        }
        let name = crate::logic::entry_for(&ask.app_id, &self.catalogue)
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| application_name(&ask.app_id, &self.catalogue));
        let title = if ask.title.is_empty() {
            format!("{name} asks for permission")
        } else {
            ask.title.clone()
        };
        let subtitle = if ask.subtitle.is_empty() {
            ask.body.clone()
        } else {
            ask.subtitle.clone()
        };
        let prompt = crate::surface::install::Prompt {
            app: ask.app_id.clone(),
            picture: app_picture(&ask.app_id, &self.catalogue),
            title,
            subtitle,
            grant: ask.grant_label.clone().unwrap_or_else(|| "Allow once".to_owned()),
            deny: ask.deny_label.clone().unwrap_or_else(|| "Deny".to_owned()),
        };
        self.prompts.push_back((ask, prompt));
        if self.prompt_surface.is_some() {
            return Task::none();
        }
        let id = window::Id::unique();
        self.prompt_surface = Some(id);
        let (room_x, room_y) = crate::surface::install::PROMPT_ROOM;
        let size = crate::surface::install::PROMPT;
        let width = size.width + 2.0 * room_x;
        Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((width as u32, (size.height + room_y + 130.0) as u32)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Right,
                exclusive_zone: None,
                margin: Some((
                    (crate::surface::install::PROMPT_TOP - room_y) as i32,
                    (crate::surface::install::PROMPT_RIGHT - room_x) as i32,
                    0,
                    0,
                )),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-permission".to_owned()),
            },
            id,
        })
    }

    /// The install dialog's and the permission prompt's state for tests (debug state).
    pub fn install_state(&self) -> serde_json::Value {
        serde_json::json!({
            "queued": self.install_queue.iter().cloned().collect::<Vec<_>>(),
            "dialog": self.install_dialog.as_ref().map(|dialog| serde_json::json!({
                "id": dialog.offer.id,
                "name": dialog.offer.name,
                "summary": dialog.offer.summary,
                "source": dialog.offer.source,
                "publisher": dialog.offer.publisher,
                "verified": dialog.offer.verified,
                "size": dialog.offer.size,
                "version": dialog.offer.version,
                "icon": dialog.offer.icon,
                "asks": dialog.offer.asks.iter().map(|ask| (ask.title, ask.detail.clone(), ask.on)).collect::<Vec<_>>(),
                "installing": dialog.installing,
                "error": dialog.error,
            })),
            "prompt": self.prompts.front().map(|(_, prompt)| serde_json::json!({
                "app": prompt.app, "title": prompt.title, "subtitle": prompt.subtitle,
                "grant": prompt.grant, "deny": prompt.deny,
            })),
            "waiting": self.prompts.len(),
        })
    }

    /// Opens the capture tool (screenshot 26) on the screen the pointer is on, with the region
    /// it had last, over the desktop veiled around the region.
    fn open_capture(&mut self) -> Task<Message> {
        if self.capture_surface.is_some() {
            return Task::none();
        }
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
            self.close_snap(),
            self.close_overview(),
        ]);
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        let settings = amity_config::Screenshots::load();
        self.capture_tool = Some(crate::surface::capture::Tool {
            mode: crate::capture::Mode::Region,
            region: self
                .capture_region
                .unwrap_or_else(|| crate::capture::first_region(screen)),
            window: None,
            timer: settings.timer,
            folder: settings.folder,
            folders_open: false,
        });
        self.capture_drag = None;
        // The card is shown on the tool's surface while it is open.
        let card = match self.card_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        };
        let id = window::Id::unique();
        self.capture_surface = Some(id);
        let taskbar = self.place_taskbar(false);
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
                namespace: Some("amity-capture".to_owned()),
            },
            id,
        });
        Task::batch([close, card, taskbar, open])
    }

    fn close_capture(&mut self) -> Task<Message> {
        self.capture_tool = None;
        self.capture_drag = None;
        let tool = match self.capture_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        };
        // The card of the last capture stays a moment on its own.
        let card = if self.capture_card.is_some() {
            self.show_card()
        } else {
            Task::none()
        };
        Task::batch([tool, card, self.place_taskbar(false)])
    }

    /// In the window mode: the visible workspace's window under the pointer.
    fn capture_hover(&mut self) {
        let point = self.capture_pointer;
        let visible = self.visible_space();
        let found = self
            .windows
            .iter()
            .filter(|window| window.space == visible && !window.minimized)
            .find_map(|window| {
                let [x, y, width, height] = window.place?;
                let place = iced::Rectangle::new(
                    Point::new(x as f32, y as f32),
                    iced::Size::new(width as f32, height as f32),
                );
                place.contains(point).then_some((window.id, place))
            });
        if let Some(tool) = &mut self.capture_tool {
            if tool.mode == crate::capture::Mode::Window {
                tool.window = found;
            }
        }
    }

    /// What the tool would capture now: the region, the window under the pointer or the
    /// whole screen.
    fn capture_area(&self) -> Option<iced::Rectangle> {
        let tool = self.capture_tool.as_ref()?;
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        match tool.mode {
            crate::capture::Mode::Region => {
                Some(tool.region).filter(|region| crate::capture::usable(*region))
            }
            crate::capture::Mode::Window => tool.window.map(|(_, place)| place),
            crate::capture::Mode::FullScreen => Some(iced::Rectangle::new(Point::ORIGIN, screen)),
        }
    }

    /// Takes a capture: the tool closes, the timer (if any) runs, then the compositor is
    /// asked for the frame.
    fn start_capture(&mut self, purpose: CapturePurpose) -> Task<Message> {
        let Some(area) = self.capture_area() else {
            return Task::none();
        };
        let settings = amity_config::Screenshots::load();
        let timer = self.capture_tool.as_ref().map_or(0, |tool| tool.timer);
        self.capture_job = Some(CaptureJob {
            area,
            purpose,
            folder: settings.folder,
        });
        let close = self.close_capture_quietly();
        if timer > 0 && purpose == CapturePurpose::Save {
            self.countdown = timer;
            let pill = self.show_pill(format!("Capturing in {timer} s"), false);
            return Task::batch([close, pill, later(1000, Message::CaptureSecond)]);
        }
        // The tool's surface is gone from the screen before the frame is drawn.
        Task::batch([close, later(250, Message::CaptureSend)])
    }

    /// Closes the tool without showing the card alone.
    fn close_capture_quietly(&mut self) -> Task<Message> {
        self.capture_tool = None;
        self.capture_drag = None;
        let tool = match self.capture_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        };
        // The taskbar is back before the frame is taken.
        Task::batch([tool, self.place_taskbar(false)])
    }

    /// A second of the timer, or of a recording.
    fn capture_second(&mut self) -> Task<Message> {
        if let Some((_, started)) = &self.recording {
            let seconds = started.elapsed().as_secs();
            if self.pill.as_ref().is_some_and(|(_, recording)| *recording) {
                self.pill = Some((format!("Recording {}:{:02}", seconds / 60, seconds % 60), true));
            }
            return later(1000, Message::CaptureSecond);
        }
        if self.countdown > 1 {
            self.countdown -= 1;
            self.pill = Some((format!("Capturing in {} s", self.countdown), false));
            return later(1000, Message::CaptureSecond);
        }
        self.countdown = 0;
        let pill = self.close_pill();
        Task::batch([pill, later(250, Message::CaptureSend)])
    }

    /// The compositor wrote the frame: it is cut to the area and saved, copied or sent to
    /// Amity.
    fn captured(&mut self, frame: PathBuf, width: u32, height: u32, error: Option<String>) -> Task<Message> {
        let Some(job) = self.capture_job.take() else {
            return Task::none();
        };
        if let Some(error) = error {
            return self.say_not_made("The screenshot", error);
        }
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        let bytes = match std::fs::read(&frame) {
            Ok(bytes) => bytes,
            Err(error) => return self.say_not_made("The screenshot", error.to_string()),
        };
        let _ = std::fs::remove_file(&frame);
        let Some((frame_width, _, pixels)) = crate::capture::read_ppm(&bytes) else {
            return self.say_not_made("The screenshot", "the frame could not be read".to_owned());
        };
        let part = crate::capture::in_pixels(job.area, screen, (width, height), false);
        let picture = crate::capture::cut(pixels, frame_width, part);
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let now = chrono::Local::now();
        use chrono::Timelike;
        match job.purpose {
            CapturePurpose::Save => {
                let folder = amity_config::Screenshots {
                    folder: job.folder,
                    timer: 0,
                }
                .folder_in(&home);
                if let Err(error) = std::fs::create_dir_all(&folder) {
                    return self.say_not_made("The screenshot", format!("{}: {error}", folder.display()));
                }
                let path = crate::capture::file_name(&folder, "shot", now.hour(), now.minute(), "png");
                if let Err(error) = picture.save(&path) {
                    return self.say_not_made("The screenshot", format!("{}: {error}", path.display()));
                }
                let card = crate::surface::capture::Card {
                    title: "Screenshot saved",
                    path: crate::capture::shown_path(&path, &home),
                    picture: Some(image::Handle::from_path(&path)),
                    recording: false,
                };
                self.capture_serial += 1;
                self.capture_card = Some((card, path, self.capture_serial));
                self.show_card()
            }
            CapturePurpose::Copy => {
                let mut png = Vec::new();
                if let Err(error) =
                    picture.write_to(&mut std::io::Cursor::new(&mut png), ::image::ImageFormat::Png)
                {
                    return self.say_not_made("The screenshot", error.to_string());
                }
                copy_to_clipboard("image/png", png, "The screenshot is on the clipboard")
            }
            CapturePurpose::Ask => {
                let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
                    return Task::none();
                };
                let path =
                    runtime
                        .join("amityos")
                        .join(format!("asked-{:02}{:02}.png", now.hour(), now.minute()));
                if let Err(error) = picture.save(&path) {
                    return self.say_not_made("The screenshot", error.to_string());
                }
                let request = amityd::Request {
                    text: "What is in this screenshot?".to_owned(),
                    workspace: None,
                    folder: None,
                    attachment: Some(path),
                    tools: Vec::new(),
                };
                on_worker(
                    move || {
                        let result = amityd::provider().ask(&request);
                        Some(Asked { request, result })
                    },
                    Message::CaptureAnswered,
                )
            }
        }
    }

    /// Starts a recording of the screen or of the region; the pill shows how long it runs
    /// and stops it.
    fn start_recording(&mut self, region: bool) -> Task<Message> {
        let area = if region { self.capture_area() } else { None };
        if region && area.is_none() {
            return Task::none();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let folder = amity_config::Screenshots::load().folder_in(&home);
        if let Err(error) = std::fs::create_dir_all(&folder) {
            return self.say_not_made("The recording", format!("{}: {error}", folder.display()));
        }
        let now = chrono::Local::now();
        use chrono::Timelike;
        let path = crate::capture::file_name(&folder, "recording", now.hour(), now.minute(), "mp4");
        let close = self.close_capture_quietly();
        channel::send(&ShellMessage::Record {
            path: path.display().to_string(),
            region: area.map(|area| {
                [
                    area.x.round() as i32,
                    area.y.round() as i32,
                    area.width.round() as i32,
                    area.height.round() as i32,
                ]
            }),
        });
        self.recording = Some((path, std::time::Instant::now()));
        let pill = self.show_pill("Recording 0:00".to_owned(), true);
        Task::batch([close, pill, later(1000, Message::CaptureSecond)])
    }

    /// A recording ended.
    fn recorded(&mut self, path: PathBuf, error: Option<String>) -> Task<Message> {
        self.recording = None;
        let pill = self.close_pill();
        if let Some(error) = error {
            return Task::batch([pill, self.say_not_made("The recording", error)]);
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let card = crate::surface::capture::Card {
            title: "Recording saved",
            path: crate::capture::shown_path(&path, &home),
            picture: None,
            recording: true,
        };
        self.capture_serial += 1;
        self.capture_card = Some((card, path, self.capture_serial));
        Task::batch([pill, self.show_card()])
    }

    /// The card of the last capture on its own surface at the top right, for a few seconds.
    fn show_card(&mut self) -> Task<Message> {
        let Some((_, _, serial)) = &self.capture_card else {
            return Task::none();
        };
        let serial = *serial;
        let hide = later(8000, Message::CloseCard(serial));
        if self.card_surface.is_some() || self.capture_surface.is_some() {
            return hide;
        }
        let id = window::Id::unique();
        self.card_surface = Some(id);
        let size = crate::surface::capture::CARD;
        let open = Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((size.width as u32, size.height as u32)),
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Right,
                exclusive_zone: None,
                margin: Some((24, 24, 0, 0)),
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-capture-card".to_owned()),
            },
            id,
        });
        Task::batch([open, hide])
    }

    fn close_card(&mut self) -> Task<Message> {
        match self.card_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// The pill at the top of the screen.
    fn show_pill(&mut self, words: String, recording: bool) -> Task<Message> {
        self.pill = Some((words, recording));
        if self.pill_surface.is_some() {
            return Task::none();
        }
        let id = window::Id::unique();
        self.pill_surface = Some(id);
        Task::done(Message::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((260, 44)),
                layer: Layer::Overlay,
                anchor: Anchor::Top,
                exclusive_zone: None,
                margin: Some((16, 0, 0, 0)),
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-capture-pill".to_owned()),
            },
            id,
        })
    }

    fn close_pill(&mut self) -> Task<Message> {
        self.pill = None;
        match self.pill_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// The capture tool's state for tests (debug state).
    pub fn capture_state(&self) -> serde_json::Value {
        let rectangle = |bounds: &iced::Rectangle| [bounds.x, bounds.y, bounds.width, bounds.height];
        serde_json::json!({
            "tool": self.capture_tool.as_ref().map(|tool| serde_json::json!({
                "mode": format!("{:?}", tool.mode),
                "region": rectangle(&tool.region),
                "window": tool.window.map(|(id, place)| (id, rectangle(&place))),
                "timer": tool.timer,
                "folder": tool.folder,
                "folders_open": tool.folders_open,
            })),
            "card": self.capture_card.as_ref().map(|(card, path, _)| serde_json::json!({
                "title": card.title, "shown": card.path, "path": path, "alone": self.card_surface.is_some(),
            })),
            "pill": self.pill.as_ref().map(|(words, _)| words.clone()),
            "recording": self.recording.as_ref().map(|(path, _)| path.clone()),
        })
    }

    /// Opens the workspace overview (screenshot 10) on the screen the pointer is on: a
    /// surface on the top layer that covers the screen, over the blurred desktop. The
    /// compositor draws the windows' pictures into the places worked out here.
    fn open_overview(&mut self) -> Task<Message> {
        if self.overview_surface.is_some() {
            return Task::none();
        }
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
            self.close_snap(),
        ]);
        self.read_spaces();
        self.overview = Some(crate::overview::Open {
            selected: self.focused,
            ..crate::overview::Open::default()
        });
        self.relayout_overview();
        let id = window::Id::unique();
        self.overview_surface = Some(id);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-overview".to_owned(),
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
                layer: Layer::Top,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(-1),
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                output_option: OutputOption::Active,
                events_transparent: false,
                namespace: Some("amity-overview".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_overview(&mut self) -> Task<Message> {
        let snap = self.close_snap();
        if self.overview.take().is_some() {
            channel::send(&ShellMessage::Overview {
                thumbnails: Vec::new(),
            });
        }
        match self.overview_surface.take() {
            Some(id) => Task::batch([snap, Task::done(Message::RemoveWindow(id))]),
            None => snap,
        }
    }

    /// Works out again where the overview's parts stand (the windows or the workspaces
    /// changed) and tells the compositor what to draw where.
    fn relayout_overview(&mut self) {
        if self.overview.is_none() {
            return;
        }
        let spaces: Vec<(u64, String)> = self
            .spaces
            .as_ref()
            .map(|(_, catalog)| {
                catalog
                    .listed()
                    .map(|space| (space.id, amity_spaces::Catalog::title(space)))
                    .collect()
            })
            .unwrap_or_else(|| vec![(amity_spaces::places::PERSONAL, "Personal".to_owned())]);
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        let layout = crate::overview::layout(
            screen,
            self.taskbar_reserved(),
            &spaces,
            self.visible_space(),
            &self.windows,
        );
        let focused = self.focused;
        let Some(open) = &mut self.overview else {
            return;
        };
        let present = |id: Option<u64>| id.filter(|id| layout.windows.iter().any(|shown| shown.id == *id));
        open.selected = present(open.selected)
            .or(present(focused))
            .or(layout.windows.first().map(|shown| shown.id));
        let thumbnails = layout.thumbnails();
        open.layout = layout;
        if open.sent != thumbnails {
            open.sent = thumbnails.clone();
            channel::send(&ShellMessage::Overview { thumbnails });
        }
    }

    /// Shows the next (1) or previous (-1) workspace in the catalogue's order, around at
    /// the ends.
    fn step_workspace(&mut self, step: i32) -> Task<Message> {
        self.read_spaces();
        let Some((_, catalog)) = &self.spaces else {
            return Task::none();
        };
        let listed: Vec<u64> = catalog.listed().map(|space| space.id).collect();
        let Some(at) = listed.iter().position(|id| *id == catalog.visible) else {
            return Task::none();
        };
        if listed.len() < 2 {
            return Task::none();
        }
        let next = listed[(at as i32 + step).rem_euclid(listed.len() as i32) as usize];
        self.switch_space(next)
    }

    /// The snap layouts' shortcut: in the overview for the window chosen there, beside its
    /// picture; otherwise for the window with the keyboard (`id`, at `place`), beside it.
    fn snap_layouts_asked(&mut self, id: u64, place: [i32; 4]) -> Task<Message> {
        if self.snap_surface.is_some() {
            return self.close_snap();
        }
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        let chosen = self.overview.as_ref().and_then(|open| {
            let selected = open.selected?;
            open.layout
                .windows
                .iter()
                .find(|shown| shown.id == selected)
                .map(|shown| (selected, shown.bounds))
        });
        let (window, bounds) = match chosen {
            Some(chosen) => chosen,
            None if id != 0 && self.overview.is_none() => (
                id,
                iced::Rectangle::new(
                    Point::new(place[0] as f32, place[1] as f32),
                    iced::Size::new(place[2] as f32, place[3] as f32),
                ),
            ),
            None => return Task::none(),
        };
        self.open_snap(window, crate::overview::snap_anchor(bounds, screen, snap::SIZE))
    }

    /// Opens the snap layouts for `window`, their top left corner at `at`.
    fn open_snap(&mut self, window: u64, at: Point) -> Task<Message> {
        let close = self.close_menu();
        self.snap = Some(snap::Picker {
            window,
            at,
            hovered: None,
            asking: false,
        });
        channel::send(&ShellMessage::Glass {
            namespace: "amity-snap".to_owned(),
            regions: vec![GlassRegion {
                x: at.x.round() as i32,
                y: at.y.round() as i32,
                width: snap::SIZE.width as i32,
                height: snap::SIZE.height as i32,
                radius: snap::CORNER as u16,
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            }],
        });
        if self.snap_surface.is_some() {
            return close;
        }
        let id = window::Id::unique();
        self.snap_surface = Some(id);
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
                namespace: Some("amity-snap".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_snap(&mut self) -> Task<Message> {
        self.snap = None;
        match self.snap_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// "Let Amity arrange this workspace": Amity is asked, with the workspace's name and
    /// its windows' titles; what it answers is shown in a notification.
    fn ask_amity_to_arrange(&mut self) -> Task<Message> {
        let Some(picker) = &mut self.snap else {
            return Task::none();
        };
        if picker.asking {
            return Task::none();
        }
        picker.asking = true;
        let visible = self.visible_space();
        let titles: Vec<String> = self
            .windows
            .iter()
            .filter(|window| window.space == visible && !window.minimized)
            .map(|window| window.title.clone())
            .collect();
        let workspace = self
            .spaces
            .as_ref()
            .and_then(|(_, catalog)| catalog.space(visible).map(amity_spaces::Catalog::title));
        let request = amityd::Request {
            text: format!("Arrange the windows of this workspace: {}", titles.join(", ")),
            workspace,
            folder: None,
            attachment: None,
            tools: Vec::new(),
        };
        on_worker(
            move || {
                let result = amityd::provider().ask(&request);
                Some(Asked { request, result })
            },
            Message::SnapAnswered,
        )
    }

    /// The overview's state for tests (debug state).
    pub fn overview_state(&self) -> serde_json::Value {
        let Some(open) = &self.overview else {
            return serde_json::Value::Null;
        };
        let rectangle = |bounds: &iced::Rectangle| [bounds.x, bounds.y, bounds.width, bounds.height];
        serde_json::json!({
            "selected": open.selected,
            "windows": open.layout.windows.iter().map(|shown| serde_json::json!({
                "id": shown.id, "title": shown.title, "bounds": rectangle(&shown.bounds),
            })).collect::<Vec<_>>(),
            "cards": open.layout.cards.iter().map(|card| serde_json::json!({
                "space": card.space, "title": card.title, "visible": card.visible,
                "bounds": rectangle(&card.bounds), "windows": card.windows.len(),
            })).collect::<Vec<_>>(),
            "new": rectangle(&open.layout.new_card),
        })
    }

    /// The snap layouts' state for tests (debug state).
    pub fn snap_state(&self) -> serde_json::Value {
        match &self.snap {
            Some(picker) => serde_json::json!({
                "window": picker.window,
                "at": [picker.at.x, picker.at.y],
                "hovered": picker.hovered,
                "asking": picker.asking,
            }),
            None => serde_json::Value::Null,
        }
    }

    /// The visible workspace: Personal until the catalogue says another.
    fn visible_space(&self) -> u64 {
        self.spaces
            .as_ref()
            .map_or(amity_spaces::places::PERSONAL, |(_, catalog)| catalog.visible)
    }

    /// Reads the catalogue of workspaces.
    fn read_spaces(&mut self) {
        let Some(places) = amity_spaces::Places::detect() else {
            return;
        };
        let path = places.catalog();
        self.spaces_stamp = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .ok();
        match amity_spaces::Catalog::load(&path) {
            Ok(catalog) => self.spaces = Some((places, catalog)),
            Err(error) => eprintln!("amity-shell: the workspaces cannot be read: {error}"),
        }
    }

    /// Whether the catalogue was written since it was read.
    fn spaces_changed(&self) -> bool {
        let Some(places) = self.spaces.as_ref().map(|(places, _)| places) else {
            return false;
        };
        std::fs::metadata(places.catalog())
            .and_then(|metadata| metadata.modified())
            .ok()
            != self.spaces_stamp
    }

    /// The menu of the taskbar's workspace: the workspaces, the visible one ticked, and
    /// the workspace settings.
    fn open_workspace_menu(&mut self, bounds: iced::Rectangle) -> Task<Message> {
        self.read_spaces();
        let Some((_, catalog)) = &self.spaces else {
            return Task::none();
        };
        let mut rows = vec![menu::Row::Heading("Workspaces")];
        for space in catalog.listed() {
            rows.push(menu::Row::Item {
                symbol: (space.id == catalog.visible).then_some(Icon::Check),
                emblem: false,
                label: amity_spaces::Catalog::title(space),
                keys: None,
                destructive: false,
                choice: menu::Choice::SwitchSpace(space.id),
            });
        }
        rows.push(menu::Row::Line);
        rows.push(menu::Row::Item {
            symbol: Some(Icon::Settings),
            emblem: false,
            label: "Workspace settings".to_owned(),
            keys: None,
            destructive: false,
            choice: menu::Choice::WorkspaceSettings,
        });
        let reserved = self.taskbar_reserved();
        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
        let (y, above) = match self.appearance.taskbar_position {
            TaskbarPosition::Bottom => (screen.height - reserved - menu::TASKBAR_GAP, true),
            TaskbarPosition::Top => (reserved + menu::TASKBAR_GAP, false),
        };
        self.open_menu(menu::Menu {
            rows,
            at: Point::new(TASKBAR_SIDE_MARGIN as f32 + bounds.x - menu::TASKBAR_LEFT, y),
            width: menu::DESKTOP_WIDTH,
            above,
            highlighted: None,
        })
    }

    /// Shows workspace `id`: the compositor shows its windows (the others keep running),
    /// and the first time in this session its applications are started.
    fn switch_space(&mut self, id: u64) -> Task<Message> {
        self.read_spaces();
        let Some((places, catalog)) = &mut self.spaces else {
            return Task::none();
        };
        if let Err(error) = catalog.switch_to(id) {
            return self.say_not_made("The workspace", error.to_string());
        }
        if let Err(error) = catalog.save(&places.catalog()) {
            eprintln!("amity-shell: the visible workspace was not kept: {error}");
        }
        let apps = catalog
            .space(id)
            .map(|space| space.apps.clone())
            .unwrap_or_default();
        self.spaces_stamp = std::fs::metadata(places.catalog())
            .and_then(|metadata| metadata.modified())
            .ok();
        channel::send(&ShellMessage::VisibleSpace { id });
        self.refresh_taskbar();
        self.relayout_overview();
        if self.opened_spaces.insert(id) {
            for app in apps {
                if let Some(entry) = self.catalogue.iter().find(|entry| entry.id == app).cloned() {
                    if let Err(error) = self.start_app(&entry, &[]) {
                        eprintln!(
                            "amity-shell: {} did not start in the workspace: {error}",
                            entry.name
                        );
                    }
                }
            }
        }
        Task::none()
    }

    /// Where an application started in workspace `id` runs: the workspace's slice, folders
    /// and confinement; `None` in Personal (the session's own).
    fn launch_place_in(&self, id: u64) -> Option<amity_apps::Place> {
        let (places, catalog) = self.spaces.as_ref()?;
        if id == amity_spaces::places::PERSONAL {
            return None;
        }
        let space = places.space(id);
        if let Err(error) = amity_spaces::storage::make(&amity_spaces::System, &space) {
            eprintln!("amity-shell: the workspace's folders could not be made: {error}");
        }
        if let Err(error) = amity_spaces::storage::link_shares(&space, catalog.shares_into(id)) {
            eprintln!("amity-shell: the workspace's shared folders could not be linked: {error}");
        }
        let document = amity_spaces::environment::load(&space.environment()).unwrap_or_default();
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let mut place = amity_spaces::launch::place(
            catalog,
            places,
            id,
            &document,
            runtime.as_deref(),
            amity_spaces::launch::WRAPPER,
        )
        .ok()?;
        // A workspace for a project starts its applications in the project.
        let project = catalog
            .space(id)
            .and_then(|record| record.folder.as_ref())
            .and_then(|folder| {
                let link = space.shared().join(folder.file_name()?);
                link.is_dir().then_some(link)
            });
        if project.is_some() {
            place.home = project;
        }
        Some(place)
    }

    /// Once a minute: whether an update is due (scheduled for now, or automatic at
    /// night) or updates are to be looked for; that is done off the interface's thread.
    fn updates_minute(&mut self) -> Task<Message> {
        self.update_age += 1;
        if self.update_age < 60 || self.updating {
            return Task::none();
        }
        self.update_age = 0;
        let settings = <amity_config::Updates as amity_config::Settings>::load();
        let now = unix_now();
        if crate::updates::due(&settings, now, crate::updates::local_hour(now)) {
            let version = settings.available.clone().unwrap_or_default();
            self.updating = true;
            return on_worker(
                || Some(crate::updates::install()),
                move |result: Option<Result<(), String>>| Message::UpdateInstalled(version.clone(), result),
            );
        }
        if crate::updates::check_due(&settings, now) {
            self.updating = true;
            return on_worker(|| Some(crate::updates::check()), Message::UpdateChecked);
        }
        Task::none()
    }

    /// Starts an application and remembers its service, so that the crash dialog can
    /// name it and say how long it ran.
    fn start_app(
        &mut self,
        entry: &DesktopEntry,
        targets: &[String],
    ) -> Result<amity_apps::launch::CommandLine, amity_apps::LaunchError> {
        self.start_app_in(entry, targets, self.visible_space())
    }

    /// Starts an application in workspace `space`.
    fn start_app_in(
        &mut self,
        entry: &DesktopEntry,
        targets: &[String],
        space: u64,
    ) -> Result<amity_apps::launch::CommandLine, amity_apps::LaunchError> {
        let place = self.launch_place_in(space);
        let line = self.app_launcher.launch_in(entry, targets, place.as_ref())?;
        if let Some(unit) = &line.unit {
            const KEPT: usize = 500;
            if self.launched.len() >= KEPT {
                if let Some(oldest) = self
                    .launched
                    .iter()
                    .min_by_key(|(_, (_, started))| *started)
                    .map(|(unit, _)| unit.clone())
                {
                    self.launched.remove(&oldest);
                }
            }
            self.launched
                .insert(unit.clone(), (entry.id.clone(), std::time::Instant::now()));
        }
        Ok(line)
    }

    /// An application's service ended: when it quit unexpectedly, the crash dialog says
    /// so, and its report is asked for.
    fn app_ended(&mut self, ended: crate::crash::Ended) -> Task<Message> {
        let started = self.launched.remove(&ended.unit);
        if !ended.is_crash() {
            return Task::none();
        }
        // The application: the one the shell started in that service, else the
        // installed application whose id the service's name holds.
        let entry = started
            .as_ref()
            .and_then(|(id, _)| self.catalogue.iter().find(|entry| &entry.id == id))
            .or_else(|| {
                let component = ended.application()?;
                self.catalogue
                    .iter()
                    .find(|entry| amity_apps::launch::unit_component(&entry.id) == component)
            })
            .cloned();
        let name = entry
            .as_ref()
            .map(|entry| entry.name.clone())
            .or_else(|| ended.application())
            .unwrap_or_else(|| "An application".to_owned());
        let uptime = started.map(|(_, at)| at.elapsed());
        let (amity_title, amity_text) = match self.amity {
            AmityLink::Cloud => (
                "Amity can look at the crash".to_owned(),
                "Ask Amity about it: it reads the crash report with you and says what to try.".to_owned(),
            ),
            _ => (
                "Amity has not looked at the crash".to_owned(),
                "Amity Cloud is not available yet. A stand-in answers in its place, and it cannot read crash reports.".to_owned(),
            ),
        };
        let dialog = CrashDialog {
            name,
            reopen: entry.is_some(),
            entry: entry.map(|entry| entry.id),
            body: "Your other apps are fine.".to_owned(),
            amity_title,
            amity_text,
            details_open: true,
            lines: crate::crash::detail_lines(None, &ended, uptime),
            include: true,
            sent: None,
            report: None,
            uptime,
            ended: Some(ended.clone()),
        };
        let open = self.open_crash(dialog);
        // systemd-coredump writes its report a moment after the service ended.
        let unit = ended.unit;
        let read = on_worker(
            {
                let unit = unit.clone();
                move || {
                    for _ in 0..8 {
                        if let Some(report) = crate::crash::read(&unit) {
                            return Some(Some(report));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(750));
                    }
                    Some(None)
                }
            },
            move |report: Option<Option<crate::crash::Report>>| {
                Message::CrashReport(unit.clone(), report.flatten())
            },
        );
        Task::batch([open, read])
    }

    /// Opens the crash dialog, in place of any other of the shell's dialogs.
    fn open_crash(&mut self, mut dialog: CrashDialog) -> Task<Message> {
        // With crash reports allowed (Settings > Privacy & permissions), the report is kept
        // to be sent without a press on "Send report".
        if <amity_config::Diagnostics as amity_config::Settings>::load().crash_reports {
            if let Some(home) = home_directory() {
                let application = dialog.entry.clone().unwrap_or_else(|| dialog.name.clone());
                dialog.sent = Some(
                    match crate::crash::keep(&home, &application, &crash_report_text(&dialog)) {
                        Ok(_) => "Report kept for sending".to_owned(),
                        Err(error) => format!("The report was not kept: {error}"),
                    },
                );
            }
        }
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        self.crash = Some(dialog);
        if self.crash_surface.is_some() {
            return close;
        }
        let id = window::Id::unique();
        self.crash_surface = Some(id);
        self.sync_taskbar_glass();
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
                namespace: Some("amity-crash".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_crash(&mut self) -> Task<Message> {
        self.crash = None;
        match self.crash_surface.take() {
            Some(id) => {
                self.sync_taskbar_glass();
                Task::done(Message::RemoveWindow(id))
            }
            None => Task::none(),
        }
    }

    /// The visible workspace's title and the listed workspaces' (debug state).
    pub fn workspace_titles(&self) -> Option<(String, Vec<String>)> {
        let (_, catalog) = self.spaces.as_ref()?;
        let title = catalog.space(catalog.visible).map(amity_spaces::Catalog::title)?;
        Some((
            title,
            catalog.listed().map(amity_spaces::Catalog::title).collect(),
        ))
    }

    /// The crash dialog while it is open (debug state).
    pub fn crash_dialog(&self) -> Option<&CrashDialog> {
        self.crash.as_ref()
    }

    /// Shows each display's number on it for three seconds, on a surface of its own on
    /// that display (named by its connector).
    fn identify_displays(&mut self, displays: Vec<(String, u32)>) -> Task<Message> {
        let mut tasks: Vec<Task<Message>> = self
            .identify
            .drain(..)
            .map(|(id, _)| Task::done(Message::RemoveWindow(id)))
            .collect();
        for (connector, number) in displays {
            let id = window::Id::unique();
            self.identify.push((id, number));
            tasks.push(Task::done(Message::NewLayerShell {
                settings: NewLayerShellSettings {
                    size: Some((
                        crate::surface::identify::SIZE as u32,
                        crate::surface::identify::SIZE as u32,
                    )),
                    layer: Layer::Overlay,
                    anchor: Anchor::empty(),
                    exclusive_zone: Some(-1),
                    margin: None,
                    keyboard_interactivity: KeyboardInteractivity::None,
                    output_option: OutputOption::OutputName(connector),
                    events_transparent: true,
                    namespace: Some("amity-identify".to_owned()),
                },
                id,
            }));
        }
        self.identify_left = if self.identify.is_empty() { 0 } else { 3 };
        Task::batch(tasks)
    }

    /// The numbers' time goes by a second; when it is up they go.
    fn identify_second(&mut self) -> Task<Message> {
        if self.identify_left == 0 {
            return Task::none();
        }
        self.identify_left -= 1;
        if self.identify_left > 0 {
            return Task::none();
        }
        Task::batch(
            self.identify
                .drain(..)
                .map(|(id, _)| Task::done(Message::RemoveWindow(id)))
                .collect::<Vec<_>>(),
        )
    }

    /// The numbers shown on the displays now.
    pub fn identified(&self) -> Vec<u32> {
        self.identify.iter().map(|(_, number)| *number).collect()
    }

    /// Opens a menu on a surface over the whole screen, in place of any other dialog.
    fn open_menu(&mut self, open: menu::Menu) -> Task<Message> {
        let close = Task::batch([
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        self.menu = Some(open);
        if self.menu_surface.is_some() {
            // Another menu was open: this one takes its place on the same surface.
            self.menu_glass = None;
            self.sync_menu_glass();
            return close;
        }
        let id = window::Id::unique();
        self.menu_surface = Some(id);
        self.menu_glass = None;
        self.sync_menu_glass();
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
                namespace: Some("amity-menu".to_owned()),
            },
            id,
        });
        Task::batch([close, open])
    }

    fn close_menu(&mut self) -> Task<Message> {
        self.menu = None;
        self.menu_glass = None;
        match self.menu_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// Tells the compositor where the menu's glass is.
    fn sync_menu_glass(&mut self) {
        let (Some(screen), Some(open)) = (self.screen, &self.menu) else {
            return;
        };
        let (left, top) = open.place(screen);
        let place = (left as i32, top as i32, open.width as i32, open.height() as i32);
        if self.menu_glass == Some(place) {
            return;
        }
        self.menu_glass = Some(place);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-menu".to_owned(),
            regions: vec![GlassRegion {
                x: place.0,
                y: place.1,
                width: place.2,
                height: place.3,
                radius: menu::CORNER as u16,
                shadow: GlassShadow::None,
                blur: GlassBlur::Panel,
            }],
        });
    }

    /// The menu of the taskbar button `index` (`bounds` in the bar): the files its
    /// application used last, a new window, pinning, and closing its windows.
    fn open_app_menu(&mut self, index: usize, bounds: iced::Rectangle) -> Task<Message> {
        let Some(button) = self.bar.apps.get(index) else {
            return Task::none();
        };
        let entry = match &button.press {
            Press::Window(id) => self
                .windows
                .iter()
                .find(|window| window.id == *id)
                .and_then(|window| crate::logic::entry_for(&window.app_id, &self.catalogue)),
            Press::Launch(id) => self.catalogue.iter().find(|entry| &entry.id == id),
        }
        .cloned();
        let app_id = match &button.press {
            Press::Window(id) => self
                .windows
                .iter()
                .find(|window| window.id == *id)
                .map(|window| window.app_id.clone()),
            Press::Launch(_) => None,
        };
        let mut rows = Vec::new();
        if let Some(entry) = &entry {
            let program = entry
                .exec
                .split_whitespace()
                .next()
                .and_then(|program| std::path::Path::new(program).file_name())
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let short_id = entry
                .id
                .trim_end_matches(".desktop")
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned();
            let home = self.desktop_places.home.clone();
            let used = home.as_deref().map(crate::recent::read).unwrap_or_default();
            let files = crate::recent::of_application(&used, &[&entry.name, &program, &short_id], 3);
            if !files.is_empty() {
                rows.push(menu::Row::Heading("Recent"));
                for file in files {
                    rows.push(menu::Row::File {
                        name: file
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        place: crate::recent::place_of(&file, home.as_deref()),
                        choice: menu::Choice::OpenRecent(file, entry.id.clone()),
                    });
                }
                rows.push(menu::Row::Line);
            }
            rows.push(menu::Row::Item {
                symbol: None,
                emblem: false,
                label: "New window".to_owned(),
                keys: Some(menu::Keys::ctrl_shift("n")),
                destructive: false,
                choice: menu::Choice::NewWindow(entry.id.clone()),
            });
            let pinned = self.pinned.is_pinned(&entry.id);
            rows.push(menu::Row::Item {
                symbol: None,
                emblem: false,
                label: if pinned {
                    "Unpin from taskbar"
                } else {
                    "Pin to taskbar"
                }
                .to_owned(),
                keys: None,
                destructive: false,
                choice: menu::Choice::TogglePin(entry.id.clone()),
            });
        }
        // Its windows can be closed whether or not it is installed; windows that name
        // no application are not taken for one.
        let key = entry
            .as_ref()
            .map(|entry| entry.id.clone())
            .or(app_id.filter(|id| !id.is_empty()));
        let open_windows = key
            .as_ref()
            .is_some_and(|key| self.windows.iter().any(|window| self.window_belongs(window, key)));
        if let (Some(key), true) = (key, open_windows) {
            rows.push(menu::Row::Item {
                symbol: None,
                emblem: false,
                label: "Close all windows".to_owned(),
                keys: None,
                destructive: true,
                choice: menu::Choice::CloseAll(key),
            });
        }
        if rows.is_empty() {
            return Task::none();
        }
        let reserved = self.taskbar_reserved();
        let screen_height = self.screen.map_or(0.0, |screen| screen.height);
        let (y, above) = match self.appearance.taskbar_position {
            TaskbarPosition::Bottom => (screen_height - reserved - menu::TASKBAR_GAP, true),
            TaskbarPosition::Top => (reserved + menu::TASKBAR_GAP, false),
        };
        self.open_menu(menu::Menu {
            rows,
            at: Point::new(TASKBAR_SIDE_MARGIN as f32 + bounds.x - menu::TASKBAR_LEFT, y),
            width: menu::TASKBAR_WIDTH,
            above,
            highlighted: None,
        })
    }

    /// Whether `window` belongs to the application `key`: its installed application's
    /// id, or for one that is not installed, its own.
    fn window_belongs(&self, window: &WindowInfo, key: &str) -> bool {
        match crate::logic::entry_for(&window.app_id, &self.catalogue) {
            Some(entry) => entry.id == key,
            None => window.app_id == key,
        }
    }

    /// Does what a menu's row says.
    fn choose(&mut self, choice: menu::Choice) -> Task<Message> {
        let folder = crate::desktop::folder_of(&self.desktop_places);
        match choice {
            menu::Choice::NewFolder | menu::Choice::NewFile => {
                let as_folder = choice == menu::Choice::NewFolder;
                let what = if as_folder { "The folder" } else { "The file" };
                let Some(folder) = folder else {
                    return self.say_not_made(what, "there is no Desktop folder".to_owned());
                };
                let base = if as_folder { "New folder" } else { "New file" };
                match make_unique(&folder, base, as_folder) {
                    // The desktop shows it when it next looks at the folder (within a second).
                    Ok(_) => Task::none(),
                    Err(error) => self.say_not_made(what, error.to_string()),
                }
            }
            menu::Choice::TerminalHere => {
                let Some(mut entry) = terminal(&self.catalogue).cloned() else {
                    return self.say_not_started("A terminal", "none is installed".to_owned());
                };
                entry.path = folder.or_else(home_directory).filter(|path| path.is_dir());
                match self.start_app(&entry, &[]) {
                    Ok(_) => Task::none(),
                    Err(error) => self.say_not_started(&entry.name.clone(), error.to_string()),
                }
            }
            menu::Choice::TidyDesktop => {
                // The request is written in Amity's field; the user sends it.
                let open = self.open_launcher();
                let mode = self.set_launcher_mode(LauncherMode::Amity);
                self.query = "Tidy up my desktop".to_owned();
                Task::batch([open, mode])
            }
            menu::Choice::ChangeWallpaper | menu::Choice::DisplaySettings => {
                let page = if choice == menu::Choice::ChangeWallpaper {
                    "appearance"
                } else {
                    "displays"
                };
                match self.open_settings(Some(page)) {
                    Ok(()) => Task::none(),
                    Err(error) => self.say_not_started("Settings", error),
                }
            }
            menu::Choice::OpenRecent(path, id) => {
                let Some(entry) = self.catalogue.iter().find(|entry| entry.id == id).cloned() else {
                    return Task::none();
                };
                match self
                    .app_launcher
                    .launch(&entry, &[path.to_string_lossy().into_owned()])
                {
                    Ok(_) => Task::none(),
                    Err(error) => self.say_not_started(&entry.name.clone(), error.to_string()),
                }
            }
            menu::Choice::NewWindow(id) => {
                let Some(entry) = self.catalogue.iter().find(|entry| entry.id == id).cloned() else {
                    return Task::none();
                };
                match self.start_app(&entry, &[]) {
                    Ok(_) => Task::none(),
                    Err(error) => self.say_not_started(&entry.name.clone(), error.to_string()),
                }
            }
            menu::Choice::TogglePin(id) => {
                // Read again first: what another program wrote is not written over.
                let (mut pinned, moved) = amity_config::Pinned::for_writing();
                if let Some(moved) = moved {
                    eprintln!(
                        "amity-shell: the pinned applications could not be read; the file is now {}",
                        moved.display()
                    );
                }
                pinned.toggle(&id);
                if let Err(error) = amity_config::Settings::save(&pinned) {
                    eprintln!("amity-shell: the pinned applications were not stored: {error}");
                    return self.say_not_made("The pin", error.to_string());
                }
                self.pinned = pinned;
                self.refresh_taskbar();
                Task::none()
            }
            menu::Choice::SwitchSpace(id) => self.switch_space(id),
            menu::Choice::WorkspaceSettings => match self.open_settings(Some("desktops")) {
                Ok(()) => Task::none(),
                Err(error) => self.say_not_started("Settings", error),
            },
            menu::Choice::CloseAll(key) => {
                for window in self
                    .windows
                    .iter()
                    .filter(|window| self.window_belongs(window, &key))
                {
                    channel::send(&ShellMessage::Close { id: window.id });
                }
                Task::none()
            }
        }
    }

    fn read_control(&mut self) -> Task<Message> {
        self.control_age = 0;
        self.control_reading = true;
        on_worker(|| Some(Box::new(ControlReading::read())), Message::ControlRead)
    }

    /// Asks for a slider's value (0 brightness, 1 volume): at once when no change of it
    /// is under way, else when that one has ended (only the last value wanted).
    fn slide(&mut self, slider: usize, fraction: f32) -> Task<Message> {
        self.slid_at = Some(std::time::Instant::now());
        if self.slider_out[slider] {
            self.slider_wanted[slider] = Some(fraction);
            return Task::none();
        }
        self.slider_out[slider] = true;
        let light = self.control.as_ref().and_then(|centre| centre.backlight.clone());
        on_worker(
            move || {
                Some(match (slider, light) {
                    (0, Some(light)) => crate::machine::set_brightness(&light, fraction).err(),
                    (0, None) => None,
                    _ => crate::status::set_volume(fraction).err(),
                })
            },
            move |problem: Option<Option<String>>| Message::SliderDone(slider, problem.flatten()),
        )
    }

    /// Whether a slider was moved a moment ago: a reading does not move it back then.
    fn sliding(&self) -> bool {
        self.slid_at
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(1500))
    }

    fn open_control(&mut self) -> Task<Message> {
        if self.control_surface.is_some() {
            return Task::none();
        }
        let close = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_power(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
        ]);
        self.control = Some(ControlCentre::default());
        // How busy the processor is is between two readings of this opening.
        self.cpu_before = None;
        // The notifications shown at the top right are seen now: they go from there and
        // stay in the notification centre (screenshot 09 shows none beside it).
        self.toasts.clear();
        let toasts = self.sync_toast_surface();
        let id = window::Id::unique();
        self.control_surface = Some(id);
        self.control_glass = None;
        self.sync_control_glass();
        self.bar.control_open = true;
        let read = self.read_control();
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
                namespace: Some("amity-control".to_owned()),
            },
            id,
        });
        Task::batch([close, toasts, read, open])
    }

    fn close_control(&mut self) -> Task<Message> {
        self.control = None;
        self.control_glass = None;
        self.bar.control_open = false;
        match self.control_surface.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }

    /// Asks the system for something from the control centre, off the interface's
    /// thread; one thing at a time.
    fn ask_from_control(
        &mut self,
        saying: &str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Task<Message> {
        let Some(centre) = &mut self.control else {
            return Task::none();
        };
        if centre.busy.is_some() {
            return Task::none();
        }
        centre.busy = Some(saying.to_owned());
        centre.problem = None;
        self.control_task += 1;
        let task = self.control_task;
        on_worker(
            move || Some(work().err()),
            move |done: Option<Option<String>>| {
                Message::ControlDone(
                    task,
                    done.unwrap_or_else(|| Some("The request ended unexpectedly.".to_owned())),
                )
            },
        )
    }

    /// When the focus timer ends, on the user's clock ("01:00"), while it runs.
    fn focus_ends(&self) -> Option<String> {
        let left = self
            .focus_until?
            .checked_duration_since(std::time::Instant::now())?;
        let ends = Local::now() + chrono::Duration::from_std(left).ok()?;
        Some(ends.format("%H:%M").to_string())
    }

    /// Starts Settings, on one of its pages or where it opens by itself.
    fn open_settings(&self, page: Option<&str>) -> Result<(), String> {
        let entry = DesktopEntry {
            id: "org.amityos.Settings".to_owned(),
            name: "Settings".to_owned(),
            generic_name: None,
            comment: None,
            exec: match page {
                Some(page) => format!("amity-settings --page {page}"),
                None => "amity-settings".to_owned(),
            },
            icon: None,
            terminal: false,
            path: None,
            startup_wm_class: None,
            categories: Vec::new(),
            keywords: Vec::new(),
            source: PathBuf::new(),
        };
        self.app_launcher
            .launch(&entry, &[])
            .map(|_| ())
            .map_err(|error| format!("Settings could not be started: {error}"))
    }

    /// Tells the compositor what the taskbar is: glass over its whole surface, which
    /// casts a shadow on the bare desktop and none on a veiled one (screenshot 01
    /// against 07, 15 and 17). Sent again whenever that changes.
    fn sync_taskbar_glass(&mut self) {
        let shadow = if self.dim() == Dim::None {
            GlassShadow::Toast
        } else {
            GlassShadow::None
        };
        if self.taskbar_shadow == Some(shadow) {
            return;
        }
        self.taskbar_shadow = Some(shadow);
        channel::send(&ShellMessage::Glass {
            namespace: "amity-taskbar".to_owned(),
            regions: vec![GlassRegion {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                radius: amity_ui::tokens::radius::TASKBAR as u16,
                shadow,
                blur: GlassBlur::Panel,
            }],
        });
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
            Subscription::run(crate::notifications::service).map(Message::Service),
            Subscription::run_with(self.desktop_places.clone(), crate::desktop::watch)
                .map(Message::DesktopRead),
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::SettingsTick),
            iced::time::every(AMITY_LOOK).map(|_| Message::AmityTick),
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
            launcher::view(self)
        } else if Some(id) == self.offline_surface {
            match &self.offline {
                Some(dialog) => responsive(move |size| offline::view(dialog, size)).into(),
                None => space().into(),
            }
        } else if Some(id) == self.sheet_surface {
            match &self.sheet {
                Some(state) => sheet::view(state),
                None => space().into(),
            }
        } else if Some(id) == self.calendar_surface {
            let (position, reserved) = (self.appearance.taskbar_position, self.taskbar_reserved());
            match &self.calendar {
                Some(state) => responsive(move |size| calendar::view(state, size, position, reserved)).into(),
                None => space().into(),
            }
        } else if Some(id) == self.control_surface {
            let (position, reserved) = (self.appearance.taskbar_position, self.taskbar_reserved());
            match &self.control {
                Some(centre) => {
                    let focus_until = self.focus_ends();
                    let (status, amity, history) = (self.status, self.amity, &self.history);
                    responsive(move |size| {
                        control::view(
                            control::Shown {
                                centre,
                                status,
                                amity,
                                focus_until: focus_until.clone(),
                                notifications: history,
                                now: std::time::SystemTime::now(),
                            },
                            size,
                            position,
                            reserved,
                        )
                    })
                    .into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.lock_surface {
            match &self.lock {
                Some(lock) => {
                    let backdrop = &self.backdrop;
                    responsive(move |size| crate::surface::lock::view(lock, backdrop, size)).into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.chooser_surface {
            match &self.chooser {
                Some(chooser) => {
                    let reserved = self.taskbar_reserved();
                    responsive(move |size| crate::surface::chooser::view(chooser, size, reserved)).into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.install_surface {
            match &self.install_dialog {
                Some(dialog) => {
                    let prompt_shown = self.prompt_surface.is_some();
                    let reserved = self.taskbar_reserved();
                    responsive(move |size| {
                        crate::surface::install::view(dialog, prompt_shown, size, reserved)
                    })
                    .into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.prompt_surface {
            match self.prompts.front() {
                Some((_, prompt)) => crate::surface::install::prompt(prompt),
                None => space().into(),
            }
        } else if Some(id) == self.capture_surface {
            match &self.capture_tool {
                Some(tool) => {
                    let card = self.capture_card.as_ref().map(|(card, _, _)| card);
                    let shown = match (tool.mode, tool.window) {
                        (crate::capture::Mode::Window, Some((_, place))) => place,
                        _ => tool.region,
                    };
                    let words = format!("{} × {}", shown.width.round(), shown.height.round());
                    responsive(move |size| crate::surface::capture::view(tool, card, words.clone(), size))
                        .into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.card_surface {
            match &self.capture_card {
                Some((card, _, _)) => crate::surface::capture::card_alone(card),
                None => space().into(),
            }
        } else if Some(id) == self.pill_surface {
            match &self.pill {
                Some((words, recording)) => crate::surface::capture::pill(words.clone(), *recording),
                None => space().into(),
            }
        } else if Some(id) == self.overview_surface {
            match &self.overview {
                Some(open) => {
                    let titles: Vec<crate::surface::overview::Titled> = open
                        .layout
                        .windows
                        .iter()
                        .filter_map(|shown| {
                            let window = self.windows.iter().find(|window| window.id == shown.id)?;
                            Some(crate::surface::overview::Titled {
                                id: shown.id,
                                title: window.title.clone(),
                                picture: window_picture(window, &self.catalogue),
                            })
                        })
                        .collect();
                    let backdrop = &self.backdrop;
                    responsive(move |size| {
                        crate::surface::overview::view(&open.layout, &titles, open.selected, backdrop, size)
                    })
                    .into()
                }
                None => space().into(),
            }
        } else if Some(id) == self.snap_surface {
            match &self.snap {
                Some(picker) => snap::view(picker),
                None => space().into(),
            }
        } else if let Some((_, number)) = self.identify.iter().find(|(surface, _)| *surface == id) {
            crate::surface::identify::view(*number)
        } else if Some(id) == self.crash_surface {
            match &self.crash {
                Some(dialog) => responsive(move |size| crash::view(dialog, size)).into(),
                None => space().into(),
            }
        } else if Some(id) == self.menu_surface {
            match &self.menu {
                Some(open) => responsive(move |size| menu::view(open, size)).into(),
                None => space().into(),
            }
        } else if Some(id) == self.wifi_surface {
            let (position, reserved) = (self.appearance.taskbar_position, self.taskbar_reserved());
            match &self.wifi {
                Some(state) => responsive(move |size| wifi::view(state, size, position, reserved)).into(),
                None => space().into(),
            }
        } else if Some(id) == self.switcher_surface {
            overlay::switcher(self)
        } else if Some(id) == self.toast_surface {
            toast::view(&self.toasts)
        } else {
            let dim = self.dim();
            let icon_scale = self.appearance.icon_size.factor();
            // The taskbar and its margin are not part of the desktop's grid.
            let reserved = (taskbar::HEIGHT as i32 + TASKBAR_BOTTOM_MARGIN) as f32;
            let top_inset = match self.appearance.taskbar_position {
                TaskbarPosition::Top => reserved,
                TaskbarPosition::Bottom => 0.0,
            };
            // The desktop covers the screen: its size is the screen's, which the shell
            // needs to say where a dialog on it stands.
            sensor(responsive(move |size| {
                let rows = background::rows_for(size.height - reserved);
                // Items that would stand beyond the screen's right edge are not drawn.
                let shown = (rows * background::columns_for(size.width)).min(self.desktop.len());
                background::view(
                    &self.backdrop,
                    &self.desktop[..shown],
                    rows,
                    dim,
                    icon_scale,
                    top_inset,
                )
            }))
            .on_show(Message::ScreenSized)
            .on_resize(Message::ScreenSized)
            .into()
        }
    }

    /// What the launcher's search lists: the matching applications, best first, then the
    /// files that were found.
    pub fn search_rows(&self) -> Vec<SearchRow<'_>> {
        let applications = self
            .results
            .iter()
            .filter_map(|&index| self.catalogue.get(index))
            .map(SearchRow::App);
        let files = self.prompt.files.iter().take(FILE_ROWS).map(SearchRow::File);
        applications.chain(files).collect()
    }

    /// The rows of the search that are on the screen: the page with the highlighted row,
    /// each with its place in the whole list, and how many rows there are in all.
    pub fn search_page(&self) -> (Vec<(usize, SearchRow<'_>)>, usize) {
        let rows = self.search_rows();
        let total = rows.len();
        let first = page_start(self.selected.min(total.saturating_sub(1)), SEARCH_ROWS);
        let page = rows
            .into_iter()
            .enumerate()
            .skip(first)
            .take(SEARCH_ROWS)
            .collect();
        (page, total)
    }

    /// The picture of an installed application.
    pub fn picture_of(&self, entry: &DesktopEntry) -> Picture {
        entry_picture(entry)
    }

    pub fn launcher_open(&self) -> bool {
        self.launcher.is_some()
    }

    /// The file chooser while it is shown.
    pub fn chooser(&self) -> Option<&crate::chooser::Chooser> {
        self.chooser.as_ref().filter(|_| self.chooser_surface.is_some())
    }

    pub fn power_dialog(&self) -> Option<&PowerDialog> {
        self.power.as_ref().filter(|_| self.power_surface.is_some())
    }

    pub fn taskbar(&self) -> &Taskbar {
        &self.bar
    }

    /// The dialog that says Amity cannot be reached, while it is on the screen.
    pub fn offline_dialog(&self) -> Option<&OfflineDialog> {
        self.offline.as_ref().filter(|_| self.offline_surface.is_some())
    }

    /// The shortcut sheet, while it is on the screen.
    pub fn sheet_state(&self) -> Option<&SheetState> {
        self.sheet.as_ref().filter(|_| self.sheet_surface.is_some())
    }

    /// The calendar above the clock, while it is on the screen.
    pub fn calendar_state(&self) -> Option<&CalendarState> {
        self.calendar.as_ref().filter(|_| self.calendar_surface.is_some())
    }

    /// How many notifications the focus timer keeps back.
    pub fn kept_back(&self) -> usize {
        self.kept_back.len()
    }

    /// What stands on the desktop: each item's name, and whether it is selected.
    pub fn desktop_items(&self) -> Vec<(&str, bool)> {
        self.desktop
            .iter()
            .map(|item| (item.name.as_str(), item.selected))
            .collect()
    }

    /// The Wi-Fi picker, while it is on the screen.
    pub fn wifi_picker(&self) -> Option<&WifiPicker> {
        self.wifi.as_ref().filter(|_| self.wifi_surface.is_some())
    }

    /// Where the picker's panel is on the screen, as the compositor was told: its left,
    /// top, width and height.
    pub fn wifi_panel(&self) -> Option<(i32, i32, i32, i32)> {
        self.wifi_glass.filter(|_| self.wifi_surface.is_some())
    }

    /// The control centre, while it is on the screen.
    pub fn control_centre(&self) -> Option<&ControlCentre> {
        self.control.as_ref().filter(|_| self.control_surface.is_some())
    }

    /// When the focus timer ends, while it runs.
    pub fn focus_end(&self) -> Option<String> {
        self.focus_ends()
    }

    /// The titles of the notifications that are kept for the notification centre, the
    /// newest first.
    pub fn kept_titles(&self) -> Vec<&str> {
        self.history.iter().map(|toast| toast.title.as_str()).collect()
    }

    /// The rows of the menu that is open (their words; "-" for a line), the one the
    /// keyboard is on, and where the panel stands.
    pub fn menu_rows(&self) -> Option<(Vec<String>, Option<usize>, Option<(f32, f32)>)> {
        let open = self.menu.as_ref()?;
        let rows = open
            .rows
            .iter()
            .map(|row| match row {
                menu::Row::Heading(words) => words.to_uppercase(),
                menu::Row::Item { label, .. } => label.clone(),
                menu::Row::File { name, place, .. } => format!("{name} · {place}"),
                menu::Row::Line => "-".to_owned(),
            })
            .collect();
        Some((
            rows,
            open.highlighted,
            self.screen.map(|screen| open.place(screen)),
        ))
    }

    /// The applications pinned to the taskbar, and the names of the taskbar's buttons.
    pub fn taskbar_apps(&self) -> (&[String], Vec<&str>) {
        (
            &self.pinned.apps,
            self.bar.apps.iter().map(|button| button.name.as_str()).collect(),
        )
    }

    /// Whether the notification service is on the bus.
    pub fn serving(&self) -> bool {
        self.service.is_some()
    }

    /// The titles of the notifications that are shown, the newest first.
    pub fn toast_titles(&self) -> Vec<&str> {
        self.toasts.iter().map(|toast| toast.title.as_str()).collect()
    }

    /// [`Shell::update`], after which what the shell shows is written for tests when
    /// the environment asks for that.
    pub fn update_and_report(&mut self, message: Message) -> Task<Message> {
        let mut task = self.update(message);
        if !self.closing.is_empty() {
            let numbers = std::mem::take(&mut self.closing);
            if let Some(connection) = self.service.clone() {
                let told = self.signal(async move {
                    for number in numbers {
                        crate::notifications::closed(
                            connection.clone(),
                            number,
                            crate::notifications::Closed::Dismissed,
                        )
                        .await?;
                    }
                    Ok(())
                });
                task = Task::batch([task, told]);
            }
        }
        if let Some(path) = &self.state_file {
            crate::debug::write(path, self);
        }
        task
    }

    /// The desktop was read: the home folder stands first, then what is in the user's
    /// Desktop folder. What was selected stays selected if it is still there.
    fn take_desktop(&mut self, read: crate::desktop::Read) {
        let selected = self
            .desktop
            .iter()
            .find(|item| item.selected)
            .and_then(|item| item.path.clone());
        let home = read.home.into_iter().map(|home| DesktopItem {
            name: "Home".to_owned(),
            picture: Picture::Art(Art::Home),
            selected: false,
            path: Some(home),
        });
        let entries = read.entries.into_iter().map(|entry| DesktopItem {
            name: entry.name,
            picture: Picture::Art(if entry.folder { Art::Folder } else { Art::Document }),
            selected: false,
            path: Some(entry.path),
        });
        let mut items: Vec<DesktopItem> = home.chain(entries).collect();
        // Nobody's files stand on the first-run setup's desktop.
        if setup_mode() {
            items.clear();
        }
        for item in &mut items {
            item.selected = selected.is_some() && item.path == selected;
        }
        self.desktop = items;
        // The places of the items may have changed: a press before this and one after
        // it are not two presses on one item.
        self.desktop_pressed = None;
    }

    /// Opens a desktop item with the application that opens its kind, off the
    /// interface's thread.
    fn open_desktop_item(&mut self, index: usize) -> Task<Message> {
        let Some((name, path)) = self
            .desktop
            .get(index)
            .and_then(|item| Some((item.name.clone(), item.path.clone()?)))
        else {
            return Task::none();
        };
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(crate::desktop::open(&path));
                });
                receiver.await.ok().flatten()
            },
            move |problem| Message::ItemOpened(name.clone(), problem),
        )
    }

    /// Rebuilds the taskbar from the session's state.
    fn refresh_taskbar(&mut self) {
        // Only the visible workspace's windows have buttons.
        let visible = self.visible_space();
        let windows: Vec<WindowInfo> = self
            .windows
            .iter()
            .filter(|window| window.space == visible)
            .cloned()
            .collect();
        self.bar = session_taskbar(
            &windows,
            self.focused,
            &self.catalogue,
            self.now,
            &self.appearance,
            self.amity,
        );
        self.bar.apps = with_pins(
            std::mem::take(&mut self.bar.apps),
            &self.pinned.apps,
            &self.windows,
            &self.catalogue,
        );
        if let Some((_, catalog)) = &self.spaces {
            if let Some(space) = catalog.space(catalog.visible) {
                self.bar.workspace = amity_spaces::Catalog::title(space);
                self.bar.sections.workspace = true;
            }
        }
        self.bar.calendar_open = self.calendar_surface.is_some();
        self.bar.wifi_open = self.wifi_surface.is_some();
        self.bar.control_open = self.control_surface.is_some();
        // The status symbols say what the system said last; where it said nothing (no
        // Wi-Fi device, no sound server, no battery) there is no symbol, and without any
        // the taskbar has no place for them.
        self.bar.status = self.status;
        self.bar.sections.status = self.status != Status::default();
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
        // While the capture tool is open its tool bar takes the taskbar's place (screenshot
        // 26): the bar steps aside, keeping its room so that windows keep their size.
        let capturing = self.capture_surface.is_some();
        let wanted = (should_hide_taskbar(self.appearance.taskbar_auto_hide, &self.windows, self.focused)
            && !self.taskbar_revealed)
            || capturing;
        if wanted == self.taskbar_hidden && !force {
            return Task::none();
        }
        self.taskbar_hidden = wanted;
        let position = self.appearance.taskbar_position;
        let (anchor, margin, zone) = taskbar_placement(position, wanted);
        // Brought back over a maximized window, the bar must not push the window aside.
        let zone = if capturing {
            taskbar_placement(position, false).2
        } else if self.taskbar_revealed {
            0
        } else {
            zone
        };
        let id = self.taskbar;
        let mut tasks = vec![
            Task::done(Message::AnchorChange { id, anchor }),
            Task::done(Message::MarginChange { id, margin }),
            Task::done(Message::ExclusiveZoneChange { id, zone_size: zone }),
        ];
        // While the bar is hidden, a strip at its edge waits for the pointer.
        let needs_strip = (wanted && !capturing) || self.taskbar_revealed;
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
        // While the session is locked notifications are not drawn (the lock screen lists
        // them), and no surface is made for them: the toolkit would give the newest
        // surface what is typed into the password field.
        if self.lock.is_some() {
            return match self.toast_surface.take() {
                Some(id) => Task::done(Message::RemoveWindow(id)),
                None => Task::none(),
            };
        }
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

    /// The launcher as it opens: asking Amity, with what is known at once. The projects
    /// are looked up after it is shown.
    fn fresh_launcher(&self) -> LauncherState {
        let status = amityd::provider().status();
        let link = match (status.link, status.source) {
            (amityd::Link::Offline, _) => AmityLink::Offline,
            (amityd::Link::SignedOut, _) => AmityLink::SignedOut,
            (amityd::Link::Connected, amityd::Source::StandIn) => AmityLink::StandIn,
            (amityd::Link::Connected, amityd::Source::Cloud) => AmityLink::Cloud,
        };
        let (folder, folder_path) = Self::working_folder();
        LauncherState {
            link,
            folder,
            folder_path,
            tools: tools(&self.catalogue),
            commands: <amity_config::Amity as amity_config::Settings>::load().commands,
            // The searches are numbered on from the last opening: what an earlier search
            // still brings back never has the number of a new one.
            search: self.prompt.search + 1,
            ..LauncherState::default()
        }
    }

    /// The folder requests to Amity are about, as it is shown and as a path: the
    /// projects folder where there is one, the home directory otherwise. Cloning makes
    /// the projects folder.
    fn working_folder() -> (String, PathBuf) {
        match home_directory() {
            Some(home) if projects_folder(&home).is_dir() => {
                ("~/projects".to_owned(), projects_folder(&home))
            }
            Some(home) => ("~".to_owned(), home),
            None => ("no home directory".to_owned(), PathBuf::new()),
        }
    }

    /// Looks the user's projects up, off the interface's thread.
    fn find_projects(&self) -> Task<Message> {
        match home_directory() {
            Some(home) => on_worker(move || recent_projects(&home), Message::ProjectsFound),
            None => Task::none(),
        }
    }

    fn open_launcher(&mut self) -> Task<Message> {
        if self.launcher.is_some() {
            return Task::none();
        }
        // One of the shell's dialogs at a time has the keyboard.
        let close_offline = Task::batch([
            self.close_menu(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        // Rescan on every open, so newly installed applications appear.
        self.catalogue = amity_apps::installed_applications();
        self.launch_error = None;
        self.launcher_work += 1;
        self.query.clear();
        self.prompt = self.fresh_launcher();
        let find_projects = self.find_projects();
        self.refresh_results();
        let id = window::Id::unique();
        self.launcher = Some(id);
        // The whole surface is a scrim: the desktop behind it is blurred beyond
        // recognition.
        channel::send(&ShellMessage::Glass {
            namespace: "amity-launcher".to_owned(),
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
                namespace: Some("amity-launcher".to_owned()),
            },
            id,
        });
        Task::batch([close_offline, open, find_projects])
    }

    /// Turns the launcher's field to another use, emptied.
    fn set_launcher_mode(&mut self, mode: LauncherMode) -> Task<Message> {
        self.prompt.mode = mode;
        // What the field was used for before is over: nothing is waited for, and what
        // still comes back from it is not shown.
        self.prompt.busy = false;
        self.launcher_work += 1;
        self.prompt.notice = None;
        self.prompt.files.clear();
        self.prompt.search += 1;
        self.launch_error = None;
        self.query.clear();
        self.refresh_results();
        iced::widget::operation::focus(QUERY_ID)
    }

    /// Looks for files that match the search text, off the interface's thread. Every
    /// search has a number, so that a slow one that was overtaken is dropped.
    fn find_files(&mut self) -> Task<Message> {
        self.prompt.search += 1;
        self.prompt.files.clear();
        let (number, query) = (self.prompt.search, self.query.clone());
        let Some(home) = home_directory() else {
            return Task::none();
        };
        if query.trim().chars().count() < amity_fs::search::SHORTEST {
            return Task::none();
        }
        on_worker(
            move || {
                amity_fs::search::find_files(&home, &query, FILE_ROWS)
                    .into_iter()
                    .filter_map(|path| {
                        Some(FoundFile {
                            name: path.file_name()?.to_str()?.to_owned(),
                            location: amity_fs::usage::tilde(path.parent()?, &home),
                            path,
                        })
                    })
                    .collect()
            },
            move |files| Message::FilesFound(number, files),
        )
    }

    /// Enter in the launcher's field, or its button.
    fn submit_launcher(&mut self) -> Task<Message> {
        // A launcher that is closing takes no second Enter.
        if self.launcher.is_none() || self.prompt.busy {
            return Task::none();
        }
        let refuse = |shell: &mut Shell, text: &str| -> Task<Message> {
            shell.prompt.notice = Some(Notice {
                text: text.to_owned(),
                failed: true,
            });
            Task::none()
        };
        match self.prompt.mode {
            LauncherMode::Search => self.activate(self.selected),
            LauncherMode::Amity => {
                let text = self.query.trim().to_owned();
                if text.is_empty() {
                    return Task::none();
                }
                let request = amityd::Request {
                    text,
                    workspace: self.prompt.workspace.map(|kind| kind.title().to_owned()),
                    folder: Some(self.prompt.folder_path.clone()).filter(|path| path.is_absolute()),
                    attachment: None,
                    tools: Vec::new(),
                };
                self.prompt.busy = true;
                self.prompt.notice = None;
                self.launcher_work += 1;
                let work = self.launcher_work;
                on_worker(
                    move || {
                        let result = amityd::provider().ask(&request);
                        Some(Asked { request, result })
                    },
                    move |asked| Message::AmityAnswered(work, asked),
                )
            }
            LauncherMode::Clone => {
                let Some(address) = repository_address(&self.query).map(str::to_owned) else {
                    return refuse(
                        self,
                        "That is not the address of a repository. It looks like \
                         https://example.org/team/project.git or git@example.org:team/project.git.",
                    );
                };
                let Some(name) = clone_folder_name(&address).map(str::to_owned) else {
                    return refuse(
                        self,
                        "That address does not end in the name of a repository, so there is no name \
                         for its folder.",
                    );
                };
                let Some(home) = home_directory() else {
                    return refuse(self, "There is no home directory to clone into.");
                };
                self.prompt.busy = true;
                self.prompt.notice = None;
                self.launcher_work += 1;
                let work = self.launcher_work;
                on_worker(
                    move || clone_repository(address, projects_folder(&home), name, home),
                    move |said| Message::LauncherSaid(work, true, said),
                )
            }
        }
    }

    /// One of the launcher's actions, on the highlighted project.
    fn launcher_action(&mut self, action: LauncherAction) -> Task<Message> {
        if self.launcher.is_none() || self.prompt.mode == LauncherMode::Search {
            return Task::none();
        }
        match action {
            // Builds are not remembered yet: there is no last one to run.
            LauncherAction::RunLastBuild => Task::none(),
            LauncherAction::CloneRepository => self.set_launcher_mode(LauncherMode::Clone),
            LauncherAction::OpenTerminal => {
                let Some(mut entry) = terminal(&self.catalogue).cloned() else {
                    return Task::none();
                };
                // It starts in the highlighted project, or where projects are kept.
                let folder = self
                    .prompt
                    .projects
                    .get(self.prompt.project)
                    .map_or_else(|| self.prompt.folder_path.clone(), |project| project.path.clone());
                entry.path = Some(folder).filter(|path| path.is_dir());
                self.launch(&entry, &[])
            }
        }
    }

    /// Starts an application and closes the launcher, or says why it did not start.
    fn launch(&mut self, entry: &DesktopEntry, targets: &[String]) -> Task<Message> {
        match self.start_app(entry, targets) {
            Ok(_) => self.close_launcher(),
            Err(err) => {
                eprintln!("amity-shell: launching {} failed: {err}", entry.id);
                self.launch_error = Some(format!("{} could not be started: {err}", entry.name));
                Task::none()
            }
        }
    }

    /// Opens a file or folder with the application that is set for it.
    fn open_path(&mut self, path: &std::path::Path) -> Task<Message> {
        match std::process::Command::new("xdg-open").arg(path).spawn() {
            // Waited for, so that the finished process does not stay behind.
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.close_launcher()
            }
            Err(error) => {
                self.launch_error = Some(format!("{} could not be opened: {error}", path.display()));
                Task::none()
            }
        }
    }

    /// Opens the power dialog, with "Shut down" chosen unless a dialog is already set.
    fn open_power(&mut self) -> Task<Message> {
        if self.power_surface.is_some() {
            return Task::none();
        }
        // One dialog at a time has the keyboard.
        let close_launcher = Task::batch([
            self.close_menu(),
            self.close_launcher(),
            self.close_offline(),
            self.close_sheet(),
            self.close_calendar(),
            self.close_wifi(),
            self.close_control(),
        ]);
        if self.power.is_none() {
            let user = std::env::var("USER").unwrap_or_default();
            let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
            self.power = Some(PowerDialog {
                choice: PowerChoice::ShutDown,
                user: real_name(&passwd, &user),
                since: self.started.format("%H:%M").to_string(),
                // Amity's tasks are not known to the shell yet.
                unsaved: Vec::new(),
                amity_tasks: 0,
                error: None,
            });
        }
        self.refresh_unsaved();
        // An application that quit says nothing more: its documents are let go.
        let owners: Vec<Task<Message>> = match &self.service {
            Some(connection) => self
                .unsaved
                .iter()
                .filter_map(|unsaved| Some((unsaved.key.clone(), unsaved.saver.clone()?)))
                .map(|(key, saver)| {
                    let connection = connection.clone();
                    Task::perform(crate::notifications::has_owner(connection, saver), move |owned| {
                        Message::UnsavedOwner(key.clone(), owned)
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        let close_launcher = Task::batch([close_launcher, Task::batch(owners)]);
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

    /// The power dialog's list of unsaved work, from what the shell was told.
    fn refresh_unsaved(&mut self) {
        let listed: Vec<UnsavedApp> = self
            .unsaved
            .iter()
            .map(|unsaved| UnsavedApp {
                app: crate::logic::entry_for(&unsaved.app, &self.catalogue)
                    .map(|entry| entry.name.clone())
                    .unwrap_or_else(|| application_name(&unsaved.app, &self.catalogue)),
                picture: app_picture(&unsaved.app, &self.catalogue),
                file: unsaved.what.clone(),
                saveable: unsaved.saver.is_some(),
                key: unsaved.key.clone(),
            })
            .collect();
        if let Some(dialog) = &mut self.power {
            dialog.unsaved = listed;
        }
    }

    /// Asks the application of `key` to save its document.
    fn ask_to_save(&self, key: &str) -> Task<Message> {
        let (Some(connection), Some(unsaved)) = (
            self.service.clone(),
            self.unsaved.iter().find(|known| known.key == key),
        ) else {
            return Task::none();
        };
        let Some(saver) = unsaved.saver.clone() else {
            return Task::none();
        };
        let (key, document) = (key.to_owned(), unsaved.what.clone());
        Task::perform(
            crate::notifications::ask_to_save(connection, saver, document),
            move |result| Message::UnsavedSaved(key.clone(), result),
        )
    }

    /// Carries out the dialog's choice. The dialog stays until the command has ended:
    /// it closes when all went well and says what went wrong otherwise.
    /// The confirm button: the applications that can save are asked to first ("Save all
    /// and …"), and the choice is carried out once all of them have.
    fn confirm_power_saving(&mut self) -> Task<Message> {
        let saveable: Vec<crate::notifications::Unsaved> = self
            .unsaved
            .iter()
            .filter(|unsaved| unsaved.saver.is_some())
            .cloned()
            .collect();
        let Some(connection) = self.service.clone().filter(|_| !saveable.is_empty()) else {
            return self.confirm_power();
        };
        if let Some(dialog) = &mut self.power {
            dialog.error = None;
        }
        Task::perform(
            async move {
                let mut results = Vec::new();
                for unsaved in saveable {
                    let saver = unsaved.saver.clone().unwrap_or_default();
                    let result =
                        crate::notifications::ask_to_save(connection.clone(), saver, unsaved.what.clone())
                            .await;
                    results.push((unsaved.key, result));
                }
                results
            },
            Message::PowerSavedAll,
        )
    }

    fn confirm_power(&mut self) -> Task<Message> {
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
            Some(id) => {
                // Nothing that is still under way is shown when the launcher is next
                // open.
                self.launcher_work += 1;
                self.prompt.busy = false;
                Task::done(Message::RemoveWindow(id))
            }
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

    /// Opens a row of the launcher's search: starts the application, or opens the file.
    fn activate(&mut self, row: usize) -> Task<Message> {
        // A launcher that is closing opens nothing a second time.
        if self.launcher.is_none() {
            return Task::none();
        }
        enum Found {
            App(DesktopEntry),
            File(PathBuf),
        }
        let found = match self.search_rows().get(row) {
            Some(SearchRow::App(entry)) => Found::App((*entry).clone()),
            Some(SearchRow::File(file)) => Found::File(file.path.clone()),
            None => return Task::none(),
        };
        match found {
            Found::App(entry) => self.launch(&entry, &[]),
            Found::File(path) => self.open_path(&path),
        }
    }

    /// The surface that has the keyboard: the one dialog that is open. No other surface
    /// of the shell takes the keyboard.
    fn keyboard_surface(&self) -> Option<window::Id> {
        self.power_surface
            .filter(|_| self.lock.is_some())
            .or(self.wifi_surface.filter(|_| self.lock.is_some()))
            .or(self.lock_surface)
            .or(self.snap_surface)
            .or(self.install_surface)
            .or(self.chooser_surface)
            .or(self.capture_surface)
            .or(self.crash_surface)
            .or(self.menu_surface)
            .or(self.power_surface)
            .or(self.sheet_surface)
            .or(self.calendar_surface)
            .or(self.wifi_surface)
            .or(self.control_surface)
            .or(self.offline_surface)
            .or(self.launcher)
            .or(self.overview_surface)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // A key belongs to the dialog that has the keyboard, whatever surface it is said
        // to come from: the toolkit names the surface that was made last, and a
        // notification that appears while a dialog is open is a newer one, although it
        // never has the keyboard.
        let message = match message {
            Message::Key(id, key) => Message::Key(self.keyboard_surface().unwrap_or(id), key),
            Message::BackTab(id) => Message::BackTab(self.keyboard_surface().unwrap_or(id)),
            other => other,
        };
        match message {
            Message::Channel(channel::Event::Message(message)) => match message {
                CompositorMessage::Hello { protocol } => {
                    if protocol != amity_ipc::SHELL_PROTOCOL_VERSION {
                        eprintln!("amity-shell: the compositor speaks channel protocol {protocol}");
                    }
                    // The compositor shows the workspace that was visible last.
                    self.read_spaces();
                    channel::send(&ShellMessage::VisibleSpace {
                        id: self.visible_space(),
                    });
                    Task::none()
                }
                CompositorMessage::Windows { windows, focused } => {
                    self.windows = windows;
                    self.focused = focused;
                    if !self.restored {
                        self.restored = true;
                        self.restore_session();
                    }
                    self.relayout_overview();
                    self.refresh_taskbar();
                    self.sync_taskbar_glass();
                    self.place_taskbar(false)
                }
                CompositorMessage::Switcher { state } => self.set_switcher(state),
                CompositorMessage::ToggleLauncher => self.update(Message::ToggleLauncher),
                CompositorMessage::Overview => {
                    if self.overview_surface.is_some() {
                        self.close_overview()
                    } else {
                        self.open_overview()
                    }
                }
                CompositorMessage::StepWorkspace { step } => self.step_workspace(step),
                CompositorMessage::Locked => self.open_lock(),
                CompositorMessage::Screenshot => {
                    if self.recording.is_some() {
                        self.update(Message::StopRecording)
                    } else if self.capture_surface.is_some() {
                        self.close_capture()
                    } else {
                        self.open_capture()
                    }
                }
                CompositorMessage::Captured {
                    path,
                    width,
                    height,
                    error,
                } => self.captured(PathBuf::from(path), width, height, error),
                CompositorMessage::Recorded { path, error } => self.recorded(PathBuf::from(path), error),
                CompositorMessage::SnapLayouts { id, place } => self.snap_layouts_asked(id, place),
                CompositorMessage::Dismiss => {
                    let launcher = self.close_launcher();
                    let power = self.close_power();
                    let sheet = self.update(Message::CloseSheet);
                    let control = self.close_control();
                    let menu = self.close_menu();
                    Task::batch([
                        launcher,
                        power,
                        sheet,
                        control,
                        menu,
                        self.update(Message::CloseOffline),
                    ])
                }
                CompositorMessage::Power => self.open_power(),
                CompositorMessage::ShortcutSheet => {
                    if self.sheet_surface.is_some() {
                        self.update(Message::CloseSheet)
                    } else {
                        self.open_sheet()
                    }
                }
                CompositorMessage::OpenSettings => match self.open_settings(None) {
                    Ok(()) => Task::none(),
                    Err(problem) => self.say_not_started("Settings", problem),
                },
                CompositorMessage::ControlCenter => self.update(Message::ToggleControl),
                CompositorMessage::IdentifyDisplays { displays } => self.identify_displays(displays),
                CompositorMessage::OpenTerminal => self.start_terminal(),
                CompositorMessage::RunShortcut { keys } => self.run_shortcut(&keys),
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
                if let Some(lock) = &mut self.lock {
                    lock.time = self.now.format("%H:%M").to_string();
                    lock.date = self.now.format("%A, %-d %B").to_string();
                }
                self.refresh_taskbar();
                // The clocks of the calendar, and at midnight its day.
                if self.calendar.is_some() {
                    self.read_places();
                }
                self.refresh_calendar();
                Task::none()
            }
            Message::SettingsTick => {
                // This tick comes once a second: the focus timer counts by it, and the
                // desktop looks whether its folder has changed.
                let focus = self.second();
                // Every third second the system is asked about its Wi-Fi, sound and
                // battery, off this thread.
                self.status_age += 1;
                let status = if self.status_age >= STATUS_SECONDS {
                    self.status_age = 0;
                    on_worker(crate::status::read_status, Message::StatusRead)
                } else {
                    Task::none()
                };
                // While the Wi-Fi picker is open and nothing is under way, the networks
                // are read again every few seconds.
                let networks = match &self.wifi {
                    Some(picker) if picker.busy.is_none() => {
                        self.wifi_age = self.wifi_age.saturating_add(1);
                        // One reading at a time, unless one has not come back for long.
                        let due = if self.wifi_reading {
                            self.wifi_age >= WIFI_READING_LOST
                        } else {
                            self.wifi_age >= STATUS_SECONDS
                        };
                        if due {
                            self.read_wifi(false)
                        } else {
                            Task::none()
                        }
                    }
                    _ => Task::none(),
                };
                // While the control centre is open it is read every two seconds.
                let centre = match &self.control {
                    Some(_) => {
                        self.control_age = self.control_age.saturating_add(1);
                        // One reading at a time, unless one has not come back for long.
                        let due = if self.control_reading {
                            self.control_age >= 20
                        } else {
                            self.control_age >= 2
                        };
                        if due {
                            self.read_control()
                        } else {
                            Task::none()
                        }
                    }
                    None => Task::none(),
                };
                // Applications' notifications leave the top right when their time is up;
                // they stay in the notification centre.
                let now = std::time::Instant::now();
                let shown = self.toasts.len();
                self.toasts
                    .retain(|toast| toast.until.is_none_or(|until| until > now));
                let expired = if self.toasts.len() == shown {
                    Task::none()
                } else {
                    self.sync_toast_surface()
                };
                let identify = self.identify_second();
                let updates = self.updates_minute();
                // Settings may have changed the workspaces.
                if self.spaces_changed() {
                    let visible = self.visible_space();
                    self.read_spaces();
                    if self.visible_space() != visible {
                        channel::send(&ShellMessage::VisibleSpace {
                            id: self.visible_space(),
                        });
                    }
                    self.refresh_taskbar();
                }
                let focus = Task::batch([focus, status, networks, centre, expired, identify, updates]);
                self.clear_old_trash();
                let stamp = Appearance::stamp();
                if stamp == self.appearance_stamp {
                    return focus;
                }
                self.appearance_stamp = stamp;
                self.appearance = Appearance::load();
                Task::batch([focus, self.apply_appearance()])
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
                // The launcher's field has the keyboard from the start.
                if Some(id) == self.launcher {
                    iced::widget::operation::focus(QUERY_ID)
                } else if Some(id) == self.sheet_surface {
                    // The same for the shortcut sheet's search.
                    iced::widget::operation::focus(sheet::SEARCH_ID)
                } else if Some(id) == self.lock_surface {
                    // And for the lock screen's password.
                    iced::widget::operation::focus(crate::surface::lock::PASSWORD_ID)
                } else if Some(id) == self.chooser_surface {
                    // And for the file chooser's name.
                    iced::widget::operation::focus(crate::surface::chooser::NAME_ID)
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
                // Closed from outside: the desktop is no longer veiled for it, and the
                // taskbar's field can open it again.
                if Some(id) == self.offline_surface {
                    self.offline_surface = None;
                    self.offline = None;
                    self.offline_glass = None;
                    self.sync_taskbar_glass();
                }
                if Some(id) == self.switcher_surface {
                    self.switcher_surface = None;
                }
                if Some(id) == self.sheet_surface {
                    self.sheet_surface = None;
                    self.sheet = None;
                }
                if Some(id) == self.calendar_surface {
                    self.calendar_surface = None;
                    self.calendar = None;
                    self.calendar_glass = None;
                    self.bar.calendar_open = false;
                }
                if Some(id) == self.wifi_surface {
                    self.wifi_surface = None;
                    self.wifi = None;
                    self.wifi_glass = None;
                    self.bar.wifi_open = false;
                }
                if Some(id) == self.control_surface {
                    self.control_surface = None;
                    self.control = None;
                    self.control_glass = None;
                    self.bar.control_open = false;
                }
                if Some(id) == self.menu_surface {
                    self.menu_surface = None;
                    self.menu = None;
                    self.menu_glass = None;
                }
                if Some(id) == self.crash_surface {
                    self.crash_surface = None;
                    self.crash = None;
                }
                if Some(id) == self.install_surface {
                    self.install_surface = None;
                    self.install_dialog = None;
                    self.install_busy = false;
                }
                // The chooser's surface went away: its request is answered as cancelled.
                if Some(id) == self.chooser_surface {
                    self.chooser_surface = None;
                    self.chooser = None;
                    if let Some(ask) = self.chooser_ask.take() {
                        ask.cancel();
                    }
                    for ask in self.chooser_queue.drain(..) {
                        ask.cancel();
                    }
                }
                // The lock screen's surface went away while the session is still locked
                // (the compositor keeps it locked): it is shown again.
                if Some(id) == self.lock_surface {
                    self.lock_surface = None;
                    if self.lock.is_some() {
                        return self.show_lock_surface();
                    }
                }
                if Some(id) == self.prompt_surface {
                    self.prompt_surface = None;
                }
                let mut taskbar = Task::none();
                if Some(id) == self.capture_surface {
                    self.capture_surface = None;
                    self.capture_tool = None;
                    taskbar = self.place_taskbar(false);
                }
                if Some(id) == self.card_surface {
                    self.card_surface = None;
                }
                if Some(id) == self.pill_surface {
                    self.pill_surface = None;
                }
                if Some(id) == self.overview_surface {
                    self.overview_surface = None;
                    if self.overview.take().is_some() {
                        channel::send(&ShellMessage::Overview {
                            thumbnails: Vec::new(),
                        });
                    }
                }
                if Some(id) == self.snap_surface {
                    self.snap_surface = None;
                    self.snap = None;
                }
                self.identify.retain(|(surface, _)| *surface != id);
                if Some(id) == self.toast_surface {
                    self.toast_surface = None;
                }
                taskbar
            }
            Message::AppPressed(index) => {
                match self.bar.apps.get(index).map(|button| button.press.clone()) {
                    Some(Press::Window(id)) => {
                        if let Some(window) = self.windows.iter().find(|window| window.id == id) {
                            channel::send(&task_action(window, self.focused));
                        }
                    }
                    Some(Press::Launch(desktop_id)) => {
                        if let Some(entry) = self
                            .catalogue
                            .iter()
                            .find(|entry| entry.id == desktop_id)
                            .cloned()
                        {
                            if let Err(err) = self.start_app(&entry, &[]) {
                                eprintln!("amity-shell: launching {desktop_id} failed: {err}");
                            }
                        }
                    }
                    None => {}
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
                let limit = match self.prompt.mode {
                    LauncherMode::Search => QUERY_LIMIT,
                    LauncherMode::Amity | LauncherMode::Clone => REQUEST_LIMIT,
                };
                self.query = query.chars().take(limit).collect();
                self.launch_error = None;
                if self.prompt.mode == LauncherMode::Search {
                    self.refresh_results();
                    return self.find_files();
                }
                Task::none()
            }
            Message::Submit => self.submit_launcher(),
            Message::Activate(row) => self.activate(row),
            Message::WorkspacePressed(kind) => {
                // Pressing the chosen kind again takes the choice back.
                self.prompt.workspace = (self.prompt.workspace != Some(kind)).then_some(kind);
                Task::none()
            }
            Message::ProjectPressed(index) => {
                let Some(path) = self
                    .prompt
                    .projects
                    .get(index)
                    .map(|project| project.path.clone())
                else {
                    return Task::none();
                };
                self.prompt.project = index;
                self.open_path(&path)
            }
            Message::LauncherAction(action) => self.launcher_action(action),
            Message::ProjectsFound(projects) => {
                self.prompt.projects = projects;
                self.prompt.project = 0;
                Task::none()
            }
            Message::LauncherSaid(work, clone, said) => {
                // An empty text is a worker that died.
                let said = if said.text.is_empty() {
                    Notice {
                        text: "That did not finish.".to_owned(),
                        failed: true,
                    }
                } else {
                    said
                };
                let cloned = clone && !said.failed;
                // A new project belongs in the list of an open launcher, whether or not
                // this launcher still waits for the clone.
                let projects = if cloned && self.launcher.is_some() {
                    let (folder, folder_path) = Self::working_folder();
                    self.prompt.folder = folder;
                    self.prompt.folder_path = folder_path;
                    self.find_projects()
                } else {
                    Task::none()
                };
                // What comes back from an earlier opening of the launcher, or from before
                // its field was turned to another use, is not shown.
                if work != self.launcher_work || self.launcher.is_none() {
                    return projects;
                }
                self.prompt.busy = false;
                self.prompt.notice = Some(said);
                if cloned {
                    self.prompt.mode = LauncherMode::Amity;
                    self.query.clear();
                }
                projects
            }
            Message::AmityAnswered(work, asked) => {
                // What comes back from an earlier opening of the launcher, or from before
                // its field was turned to another use, is not shown. A request that
                // could not be sent is kept all the same: it was made, and its answer
                // will be offered when Amity is back.
                if work != self.launcher_work || self.launcher.is_none() {
                    if let Some(Asked {
                        request,
                        result: Err(amityd::Error::Offline),
                    }) = asked
                    {
                        if self.waiting.push(request).is_ok() {
                            self.amity = AmityLink::Offline;
                            self.refresh_taskbar();
                            self.refresh_offline();
                        }
                    }
                    return Task::none();
                }
                self.prompt.busy = false;
                let failed = |text: String| Some(Notice { text, failed: true });
                match asked {
                    // A worker that died.
                    None => self.prompt.notice = failed("That did not finish.".to_owned()),
                    Some(Asked {
                        result: Ok(reply), ..
                    }) => {
                        self.amity_last_answered = Some(Local::now());
                        self.prompt.notice = Some(Notice {
                            text: reply.text,
                            failed: false,
                        });
                    }
                    // Amity cannot be reached: the request waits until it can be, and
                    // the dialog that explains this takes the launcher's place.
                    Some(Asked {
                        request,
                        result: Err(amityd::Error::Offline),
                    }) => match self.waiting.push(request) {
                        Ok(()) => {
                            self.amity = AmityLink::Offline;
                            self.refresh_taskbar();
                            return self.open_offline();
                        }
                        Err(error) => {
                            self.prompt.notice = failed(format!(
                                "Amity Cloud cannot be reached, and the request could not be kept for later: \
                                 {error}."
                            ));
                        }
                    },
                    Some(Asked {
                        result: Err(error), ..
                    }) => self.prompt.notice = failed(error.to_string()),
                }
                Task::none()
            }
            Message::AmityTick => self.look_at_amity(),
            Message::AmitySeen(status) => self.amity_seen(status),
            Message::WaitingSent(sent) => {
                self.sending = false;
                match sent {
                    Some(Asked {
                        request,
                        result: Ok(reply),
                    }) => {
                        // It waits no longer; what Amity said is offered in a
                        // notification.
                        if self.waiting.requests().first() == Some(&request) {
                            self.waiting.take_first();
                        }
                        self.amity_last_answered = Some(Local::now());
                        let id = self.notify(
                            ToastKind::Information,
                            "Amity answered",
                            request.text.clone(),
                            &[("Show answer", ANSWER_KEY), ("Dismiss", "dismiss")],
                        );
                        self.answers.push((id, reply.text));
                        // No more than a few answers are offered at once: the oldest
                        // makes way, so that many requests that waited do not fill the
                        // screen.
                        while self.answers.len() > ANSWERS_SHOWN {
                            let (oldest, _) = self.answers.remove(0);
                            self.toasts.retain(|toast| toast.id != oldest);
                            // Also where it is kept back by the focus timer: its answer
                            // is gone with it.
                            self.kept_back.retain(|toast| toast.id != oldest);
                        }
                        let toasts = self.sync_toast_surface();
                        Task::batch([toasts, self.send_waiting()])
                    }
                    // Nothing was in it: it would never be answered.
                    Some(Asked {
                        request,
                        result: Err(amityd::Error::EmptyRequest),
                    }) => {
                        if self.waiting.requests().first() == Some(&request) {
                            self.waiting.take_first();
                        }
                        self.send_waiting()
                    }
                    // Amity is away again, or the worker died: the request goes on
                    // waiting, and the next look at the link decides.
                    Some(Asked { result: Err(_), .. }) | None => Task::none(),
                }
            }
            Message::OpenOffline => self.open_offline(),
            Message::CloseOffline => self.close_offline(),
            Message::OfflineView => {
                if let Some(dialog) = &mut self.offline {
                    dialog.listed = !dialog.listed && !dialog.waiting.is_empty();
                }
                // The dialog is of another height now.
                self.sync_offline_glass();
                Task::none()
            }
            Message::OfflineForget => {
                // What could not be forgotten on the disk goes on waiting, and shows.
                let _ = self.waiting.clear();
                self.refresh_offline();
                Task::none()
            }
            Message::OfflineRetry => {
                if let Some(dialog) = &mut self.offline {
                    dialog.trying = true;
                }
                self.look_at_amity()
            }
            Message::OfflineNetwork => match self.open_settings(Some("network")) {
                Ok(()) => self.close_offline(),
                Err(problem) => {
                    if let Some(dialog) = &mut self.offline {
                        dialog.detail = problem;
                    }
                    Task::none()
                }
            },
            Message::CloseSheet => self.close_sheet(),
            Message::SheetQuery(query) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.search(query.chars().take(QUERY_LIMIT).collect());
                }
                Task::none()
            }
            Message::ScreenSized(size) => {
                if self.screen != Some(size) {
                    self.screen = Some(size);
                    self.sync_offline_glass();
                    self.sync_calendar_glass();
                    self.sync_wifi_glass();
                    self.sync_control_glass();
                }
                Task::none()
            }
            Message::ToggleWifi(button) => {
                if self.wifi_surface.is_some() {
                    self.close_wifi()
                } else {
                    self.open_wifi(button)
                }
            }
            Message::CloseWifi => self.close_wifi(),
            Message::WifiRead(reading, wifi) => {
                if reading != self.wifi_read {
                    return Task::none();
                }
                self.wifi_reading = false;
                let (Some(picker), Some(mut wifi)) = (&mut self.wifi, wifi) else {
                    return Task::none();
                };
                let known = picker.wifi.as_ref().filter(|known| known.problem.is_none());
                if wifi.problem.is_some() {
                    // A reading that failed once or twice after a good one is not shown:
                    // the third in a row is.
                    picker.failures = picker.failures.saturating_add(1);
                    if known.is_some() && picker.failures < 3 {
                        return Task::none();
                    }
                } else {
                    picker.failures = 0;
                    // A network that is opened for its password and is missing from
                    // this reading stays, with what was typed, until it has been missing
                    // from three readings in a row.
                    if let Some(chosen) = picker.chosen.clone() {
                        if wifi.others.iter().any(|network| network.ssid == chosen) {
                            picker.missing = 0;
                        } else {
                            picker.missing += 1;
                            let before = known
                                .and_then(|known| known.others.iter().find(|network| network.ssid == chosen))
                                .cloned();
                            match before {
                                Some(network) if picker.missing < 3 => wifi.others.push(network),
                                _ => {
                                    picker.chosen = None;
                                    picker.password.clear();
                                    picker.missing = 0;
                                }
                            }
                        }
                    }
                }
                picker.wifi = Some(wifi);
                self.sync_wifi_glass();
                Task::none()
            }
            Message::WifiSwitch => {
                let on = self
                    .wifi
                    .as_ref()
                    .and_then(|picker| picker.wifi.as_ref())
                    .filter(|wifi| wifi.device.is_some())
                    .map(|wifi| !wifi.enabled);
                match on {
                    Some(on) => self.ask_network_manager(
                        format!("Turning Wi-Fi {}…", if on { "on" } else { "off" }),
                        None,
                        move || amity_net::switch(&amity_net::Nmcli, on),
                    ),
                    None => Task::none(),
                }
            }
            Message::WifiDisconnect => {
                let device = self
                    .wifi
                    .as_ref()
                    .and_then(|picker| picker.wifi.as_ref())
                    .filter(|wifi| wifi.connected.is_some())
                    .and_then(|wifi| wifi.device.clone());
                match device {
                    Some(device) => {
                        self.ask_network_manager("Disconnecting…".to_owned(), None, move || {
                            amity_net::disconnect(&amity_net::Nmcli, &device)
                        })
                    }
                    None => Task::none(),
                }
            }
            Message::WifiChoose(name) => {
                let found = self.wifi.as_ref().and_then(|picker| {
                    let wifi = picker.wifi.as_ref()?;
                    let network = wifi.others.iter().find(|network| network.ssid == name)?;
                    Some((
                        wifi.device.clone()?,
                        network.clone(),
                        wifi.kept.contains(&network.ssid),
                    ))
                });
                let Some((device, network, kept)) = found else {
                    return Task::none();
                };
                if self.wifi.as_ref().is_some_and(|picker| picker.busy.is_some()) {
                    return Task::none();
                }
                // A network that needs nothing typed is connected to at once.
                if kept || !network.secured() {
                    if let Some(picker) = &mut self.wifi {
                        picker.chosen = None;
                        picker.naming = None;
                        picker.password.clear();
                    }
                    return self.join_wifi(device, network, None);
                }
                if let Some(picker) = &mut self.wifi {
                    picker.problem = None;
                    picker.naming = None;
                    picker.shown = false;
                    picker.password.clear();
                    picker.chosen = Some(name);
                }
                self.sync_wifi_glass();
                iced::widget::operation::focus(wifi::PASSWORD_ID)
            }
            Message::WifiPassword(password) => {
                if let Some(picker) = &mut self.wifi {
                    picker.password = password.chars().take(128).collect();
                    picker.problem = None;
                    self.sync_wifi_glass();
                }
                Task::none()
            }
            Message::WifiName(name) => {
                if let Some(picker) = &mut self.wifi {
                    if picker.naming.is_some() {
                        // A network's name has 32 bytes at most.
                        let mut name: String = name.chars().take(32).collect();
                        while name.len() > 32 {
                            name.pop();
                        }
                        picker.naming = Some(name);
                        picker.problem = None;
                        self.sync_wifi_glass();
                    }
                }
                Task::none()
            }
            Message::WifiShow => {
                if let Some(picker) = &mut self.wifi {
                    picker.shown = !picker.shown;
                }
                Task::none()
            }
            Message::WifiCancel => {
                if let Some(picker) = &mut self.wifi {
                    picker.chosen = None;
                    picker.naming = None;
                    picker.shown = false;
                    picker.password.clear();
                    picker.problem = None;
                    self.sync_wifi_glass();
                }
                Task::none()
            }
            Message::WifiConnect => self.connect_wifi(),
            Message::WifiNext => match &self.wifi {
                Some(picker) if picker.naming.is_some() => iced::widget::operation::focus(wifi::PASSWORD_ID),
                _ => Task::none(),
            },
            Message::WifiFocus(forward) => {
                let Some(picker) = &self.wifi else {
                    return Task::none();
                };
                // Which of the picker's controls are on its surface, and which has the
                // keyboard, its surface says.
                iced::advanced::widget::operate(wifi::Focusables::new(wifi::controls(picker))).then(
                    move |found| {
                        let Some(at) = wifi::next_focus(&found, forward) else {
                            return Task::none();
                        };
                        // A row the list has scrolled away is scrolled to.
                        let scroll = match wifi::scroll_into_view(&found, at) {
                            Some(y) => iced::widget::operation::scroll_to(
                                wifi::LIST_ID,
                                iced::widget::operation::AbsoluteOffset { x: None, y: Some(y) },
                            ),
                            None => Task::none(),
                        };
                        Task::batch([iced::widget::operation::focus(found.ids[at].clone()), scroll])
                    },
                )
            }
            Message::BackTab(id) => {
                if Some(id) == self.wifi_surface {
                    self.update(Message::WifiFocus(false))
                } else {
                    // Elsewhere Shift+Tab is what Tab is.
                    self.update(Message::Key(id, Key::Named(Named::Tab)))
                }
            }
            Message::WifiJoinOther => {
                let Some(picker) = &mut self.wifi else {
                    return Task::none();
                };
                if picker.busy.is_some() {
                    return Task::none();
                }
                picker.chosen = None;
                picker.shown = false;
                picker.password.clear();
                picker.problem = None;
                picker.naming = Some(String::new());
                self.sync_wifi_glass();
                iced::widget::operation::focus(wifi::NAME_ID)
            }
            Message::WifiSettings => match self.open_settings(Some("network")) {
                Ok(()) => self.close_wifi(),
                Err(problem) => {
                    if let Some(picker) = &mut self.wifi {
                        picker.problem = Some(problem);
                        self.sync_wifi_glass();
                    }
                    Task::none()
                }
            },
            Message::WifiDone(task, problem) => {
                // What an earlier request says is not taken (there is none while one is
                // under way, but a reopened picker must not take another's).
                if task != self.wifi_task {
                    return Task::none();
                }
                self.wifi_under_way = None;
                // What the taskbar's symbol says may have changed too.
                let status = on_worker(crate::status::read_status, Message::StatusRead);
                let Some(picker) = &mut self.wifi else {
                    return status;
                };
                picker.busy = None;
                let joined = picker.joining.take();
                let mut focus = Task::none();
                let mut problem = problem;
                match &problem.clone() {
                    None => {
                        picker.chosen = None;
                        picker.naming = None;
                        picker.shown = false;
                        picker.password.clear();
                    }
                    // A kept network NetworkManager has no password for (or no longer
                    // the right one): it is opened for its password.
                    Some(said) if picker.chosen.is_none() && picker.naming.is_none() => {
                        let asks = said == "The password was not accepted."
                            || said == "The network asks for a password.";
                        let listed = picker.wifi.as_ref().and_then(|wifi| {
                            wifi.others
                                .iter()
                                .find(|network| Some(&network.ssid) == joined.as_ref() && network.secured())
                        });
                        if let (true, Some(network)) = (asks, listed) {
                            picker.chosen = Some(network.ssid.clone());
                            picker.password.clear();
                            picker.shown = false;
                            problem = Some(
                                "Type the network's password: NetworkManager does not have it.".to_owned(),
                            );
                            focus = iced::widget::operation::focus(wifi::PASSWORD_ID);
                        }
                    }
                    Some(_) => {}
                }
                picker.problem = problem;
                self.sync_wifi_glass();
                Task::batch([self.read_wifi(false), status, focus])
            }
            Message::ToggleControl => {
                if self.control_surface.is_some() {
                    self.close_control()
                } else {
                    self.open_control()
                }
            }
            Message::CloseControl => self.close_control(),
            Message::ControlRead(reading) => {
                self.control_reading = false;
                let sliding = self.sliding();
                let (Some(centre), Some(reading)) = (&mut self.control, reading) else {
                    return Task::none();
                };
                let reading = *reading;
                // How busy the processor was since the reading before.
                centre.cpu = match (self.cpu_before, reading.cpu) {
                    (Some(before), Some(now)) => crate::machine::cpu_load(before, now).or(centre.cpu),
                    _ => centre.cpu,
                };
                self.cpu_before = reading.cpu.or(self.cpu_before);
                centre.wifi = Some(reading.wifi);
                centre.bluetooth = Some(reading.bluetooth);
                // While a slider is being moved, what it shows is what was asked for.
                if !sliding || centre.backlight.is_none() {
                    centre.backlight = reading.backlight;
                }
                centre.memory = reading.memory;
                centre.battery = reading.battery;
                Task::none()
            }
            Message::ControlWifi => {
                let on = self
                    .control
                    .as_ref()
                    .and_then(|centre| centre.wifi.as_ref())
                    .filter(|wifi| wifi.device.is_some())
                    .map(|wifi| !wifi.enabled);
                match on {
                    Some(on) => self.ask_from_control(
                        if on {
                            "Turning Wi-Fi on…"
                        } else {
                            "Turning Wi-Fi off…"
                        },
                        move || amity_net::switch(&amity_net::Nmcli, on),
                    ),
                    None => Task::none(),
                }
            }
            Message::ControlAmity => match self.open_settings(Some("amity")) {
                Ok(()) => self.close_control(),
                Err(problem) => {
                    if let Some(centre) = &mut self.control {
                        centre.problem = Some(problem);
                    }
                    Task::none()
                }
            },
            Message::ControlBluetooth => {
                let on = self
                    .control
                    .as_ref()
                    .and_then(|centre| centre.bluetooth.flatten())
                    .map(|on| !on);
                match on {
                    Some(on) => self.ask_from_control(
                        if on {
                            "Turning Bluetooth on…"
                        } else {
                            "Turning Bluetooth off…"
                        },
                        move || crate::machine::set_bluetooth(on),
                    ),
                    None => Task::none(),
                }
            }
            Message::Brightness(fraction) => {
                let Some(light) = self.control.as_mut().and_then(|centre| centre.backlight.as_mut()) else {
                    return Task::none();
                };
                // The slider moves at once; the level follows.
                light.level = ((light.highest as f32 * fraction).round() as u32).clamp(1, light.highest);
                self.slide(0, fraction)
            }
            Message::Volume(fraction) => {
                self.status.volume = Some(fraction);
                self.refresh_taskbar();
                self.slide(1, fraction)
            }
            Message::WorkspaceMenu(bounds) => self.open_workspace_menu(bounds),
            Message::OverviewSpace(id) => {
                if id == self.visible_space() {
                    self.close_overview()
                } else {
                    self.switch_space(id)
                }
            }
            Message::OverviewNew => {
                let close = self.close_overview();
                match self.open_settings(Some("desktops --new-workspace")) {
                    Ok(()) => close,
                    Err(error) => Task::batch([close, self.say_not_started("Settings", error)]),
                }
            }
            Message::OverviewChose(id) => {
                channel::send(&ShellMessage::Activate { id });
                self.close_overview()
            }
            Message::OverviewSnap(id, point) => {
                let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
                self.open_snap(id, crate::overview::snap_at_point(point, screen, snap::SIZE))
            }
            // Super with an arrow steps through the workspaces in the overview only: over the
            // launcher and other surfaces the keys are theirs.
            Message::OverviewStep(step) if self.overview.is_some() => self.step_workspace(step),
            Message::OverviewStep(_) => Task::none(),
            Message::CloseOverview => self.close_overview(),
            Message::InstallRead(what, result) => match result {
                Some(Ok(offer)) => self.open_install(offer),
                Some(Err(error)) => {
                    self.install_busy = false;
                    let said = self.say_not_made(&format!("{what} could not be installed:"), error);
                    Task::batch([said, self.next_install()])
                }
                None => {
                    self.install_busy = false;
                    self.next_install()
                }
            },
            Message::LockPassword(password) => {
                if let Some(lock) = &mut self.lock {
                    if !lock.checking {
                        lock.password = password;
                        lock.said = None;
                    }
                }
                Task::none()
            }
            // Finished, the setup's session ends; closed without finishing, it is shown again.
            Message::SetupEnded(true) => iced::exit(),
            Message::SetupEnded(false) => run_setup(),
            Message::LockSubmit => self.check_lock(false),
            Message::LockKey => self.check_lock(true),
            Message::LockFocus => iced::widget::operation::focus(crate::surface::lock::PASSWORD_ID),
            Message::LockChecked(result, key) => {
                let Some(lock) = &mut self.lock else {
                    return Task::none();
                };
                lock.checking = false;
                match result {
                    Some(Ok(())) => {
                        channel::send(&ShellMessage::Unlock);
                        self.lock = None;
                        let surface = match self.lock_surface.take() {
                            Some(id) => Task::done(Message::RemoveWindow(id)),
                            None => Task::none(),
                        };
                        // What came while locked is shown now.
                        Task::batch([
                            surface,
                            self.close_power(),
                            self.close_wifi(),
                            self.sync_toast_surface(),
                        ])
                    }
                    Some(Err(why)) => {
                        lock.password.clear();
                        lock.said = Some((
                            if key {
                                format!("The security key was not accepted: {why}")
                            } else {
                                "That password is not right. Try again.".to_owned()
                            },
                            true,
                        ));
                        iced::widget::operation::focus(crate::surface::lock::PASSWORD_ID)
                    }
                    None => Task::none(),
                }
            }
            Message::LockWifi => {
                let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
                // Above the lock screen's Wi-Fi button, as above the taskbar's.
                let button = iced::Rectangle::new(
                    Point::new(
                        screen.width - 24.0 - 3.0 * 44.0 - 12.0 - TASKBAR_SIDE_MARGIN as f32,
                        0.0,
                    ),
                    iced::Size::new(44.0, 44.0),
                );
                self.open_wifi(button)
            }
            Message::LockPower => self.open_power(),
            Message::InstallToggle(index) => {
                if let Some(ask) = self
                    .install_dialog
                    .as_mut()
                    .filter(|dialog| !dialog.installing)
                    .and_then(|dialog| dialog.offer.asks.get_mut(index))
                {
                    ask.on = !ask.on;
                }
                Task::none()
            }
            Message::ChooserName(name) => {
                if let Some(chooser) = &mut self.chooser {
                    chooser.rename(name);
                }
                Task::none()
            }
            Message::ChooserRow(index) => {
                let Some(chooser) = &mut self.chooser else {
                    return Task::none();
                };
                let file = chooser.entries.get(index).is_some_and(|entry| !entry.folder);
                match chooser.press(index) {
                    crate::chooser::Pressed::Activated if file => self.confirm_chooser(),
                    _ => Task::none(),
                }
            }
            Message::ChooserGo(folder) => {
                if let Some(chooser) = &mut self.chooser {
                    chooser.formats_open = false;
                    chooser.go(folder);
                }
                iced::widget::operation::focus(crate::surface::chooser::NAME_ID)
            }
            Message::ChooserFormats => {
                if let Some(chooser) = &mut self.chooser {
                    chooser.formats_open = !chooser.formats_open;
                }
                Task::none()
            }
            Message::ChooserFormat(index) => {
                if let Some(chooser) = &mut self.chooser {
                    chooser.set_filter(index);
                }
                iced::widget::operation::focus(crate::surface::chooser::NAME_ID)
            }
            Message::ChooserNewFolder => {
                if let Some(chooser) = &mut self.chooser {
                    chooser.new_folder = Some(String::new());
                    chooser.problem = None;
                }
                iced::widget::operation::focus(crate::surface::chooser::FOLDER_ID)
            }
            Message::ChooserFolderName(name) => {
                if let Some(chooser) = &mut self.chooser {
                    if chooser.new_folder.is_some() {
                        chooser.new_folder = Some(name);
                    }
                }
                Task::none()
            }
            Message::ChooserMakeFolder => {
                let Some(chooser) = &mut self.chooser else {
                    return Task::none();
                };
                chooser.make_folder();
                if chooser.new_folder.is_some() {
                    iced::widget::operation::focus(crate::surface::chooser::FOLDER_ID)
                } else {
                    iced::widget::operation::focus(crate::surface::chooser::NAME_ID)
                }
            }
            Message::ChooserConfirm => self.confirm_chooser(),
            Message::ChooserCancel => self.cancel_chooser(),
            Message::InstallCancel => {
                if self
                    .install_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.installing)
                {
                    return Task::none();
                }
                self.close_install()
            }
            Message::InstallConfirm => {
                let Some(dialog) = self.install_dialog.as_mut().filter(|dialog| !dialog.installing) else {
                    return Task::none();
                };
                dialog.installing = true;
                dialog.error = None;
                let offer = dialog.offer.clone();
                on_worker(
                    move || Some(crate::install::install(&offer)),
                    Message::InstallDone,
                )
            }
            Message::InstallDone(result) => {
                let name = self
                    .install_dialog
                    .as_ref()
                    .map(|dialog| dialog.offer.name.clone())
                    .unwrap_or_default();
                match result {
                    Some(Ok(())) => {
                        let close = self.close_install();
                        self.tell(
                            ToastKind::Success,
                            &format!("{name} is installed"),
                            String::new(),
                            &[],
                        );
                        Task::batch([close, self.sync_toast_surface()])
                    }
                    Some(Err(error)) => {
                        if let Some(dialog) = &mut self.install_dialog {
                            dialog.installing = false;
                            dialog.error = Some(error);
                        }
                        Task::none()
                    }
                    None => Task::none(),
                }
            }
            Message::PromptAnswer(choice) => {
                if let Some((ask, _)) = self.prompts.pop_front() {
                    ask.answer(match choice {
                        0 => crate::notifications::Answer::Once,
                        1 => crate::notifications::Answer::Always,
                        _ => crate::notifications::Answer::Deny,
                    });
                }
                if self.prompts.is_empty() {
                    match self.prompt_surface.take() {
                        Some(id) => Task::done(Message::RemoveWindow(id)),
                        None => Task::none(),
                    }
                } else {
                    Task::none()
                }
            }
            Message::CaptureMode(mode) => {
                if let Some(tool) = &mut self.capture_tool {
                    tool.mode = mode;
                    tool.folders_open = false;
                    tool.window = None;
                }
                if mode == crate::capture::Mode::Window {
                    self.capture_hover();
                }
                Task::none()
            }
            Message::CapturePointer(point) => {
                self.capture_pointer = point;
                let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
                if let (Some(tool), Some(drag)) = (&mut self.capture_tool, self.capture_drag) {
                    tool.region = crate::capture::dragged(tool.region, drag, point, screen);
                }
                self.capture_hover();
                Task::none()
            }
            Message::CapturePress => {
                let point = self.capture_pointer;
                let Some(tool) = &mut self.capture_tool else {
                    return Task::none();
                };
                if tool.folders_open {
                    tool.folders_open = false;
                    return Task::none();
                }
                match tool.mode {
                    crate::capture::Mode::Region => {
                        self.capture_drag = Some(crate::capture::press(tool.region, point));
                        Task::none()
                    }
                    // A press on a window takes it.
                    crate::capture::Mode::Window if tool.window.is_some() => {
                        self.update(Message::CaptureTake)
                    }
                    _ => Task::none(),
                }
            }
            Message::CaptureRelease => {
                self.capture_drag = None;
                if let Some(tool) = &mut self.capture_tool {
                    if !crate::capture::usable(tool.region) {
                        let screen = self.screen.unwrap_or(iced::Size::new(1440.0, 900.0));
                        tool.region = self
                            .capture_region
                            .unwrap_or_else(|| crate::capture::first_region(screen));
                    }
                    self.capture_region = Some(tool.region);
                }
                Task::none()
            }
            Message::CaptureTimer => {
                if let Some(tool) = &mut self.capture_tool {
                    tool.timer = amity_config::Screenshots::next_timer(tool.timer);
                    let stored = amity_config::Screenshots {
                        timer: tool.timer,
                        ..amity_config::Screenshots::load()
                    };
                    if let Err(error) = stored.save() {
                        eprintln!("amity-shell: the capture timer was not kept: {error}");
                    }
                }
                Task::none()
            }
            Message::CaptureFolders => {
                if let Some(tool) = &mut self.capture_tool {
                    tool.folders_open = !tool.folders_open;
                }
                Task::none()
            }
            Message::CaptureFolder(folder) => {
                if let Some(tool) = &mut self.capture_tool {
                    tool.folder = folder.clone();
                    tool.folders_open = false;
                    let stored = amity_config::Screenshots {
                        folder,
                        ..amity_config::Screenshots::load()
                    };
                    if let Err(error) = stored.save() {
                        eprintln!("amity-shell: the capture folder was not kept: {error}");
                    }
                }
                Task::none()
            }
            Message::CaptureTake => self.start_capture(CapturePurpose::Save),
            Message::CaptureCopy => self.start_capture(CapturePurpose::Copy),
            Message::CaptureAskAmity => self.start_capture(CapturePurpose::Ask),
            Message::CaptureRecord(region) => self.start_recording(region),
            Message::CloseCapture => self.close_capture(),
            Message::CaptureSecond => self.capture_second(),
            Message::CaptureSend => {
                let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
                    self.capture_job = None;
                    return self
                        .say_not_made("The screenshot", "the session has no runtime folder".to_owned());
                };
                let folder = runtime.join("amityos");
                let _ = std::fs::create_dir_all(&folder);
                channel::send(&ShellMessage::Capture {
                    path: folder.join("capture.ppm").display().to_string(),
                });
                Task::none()
            }
            Message::CaptureAnswered(asked) => {
                match asked {
                    Some(Asked {
                        result: Ok(reply), ..
                    }) => {
                        self.tell(
                            ToastKind::Information,
                            "Amity",
                            reply.text,
                            &[("Dismiss", "dismiss")],
                        );
                    }
                    Some(Asked {
                        result: Err(error), ..
                    }) => {
                        self.tell(
                            ToastKind::Failure,
                            "Amity could not be asked",
                            error.to_string(),
                            &[("Dismiss", "dismiss")],
                        );
                    }
                    None => {}
                }
                self.sync_toast_surface()
            }
            Message::CaptureCopied(result) => {
                match result {
                    Ok(what) => self.tell(ToastKind::Success, &what, String::new(), &[]),
                    Err(error) => self.tell(
                        ToastKind::Failure,
                        "Nothing was copied",
                        error,
                        &[("Dismiss", "dismiss")],
                    ),
                };
                self.sync_toast_surface()
            }
            Message::CardOpen => {
                let Some((_, path, _)) = &self.capture_card else {
                    return Task::none();
                };
                let path = path.clone();
                let close = self.close_card();
                Task::batch([close, self.open_path(&path)])
            }
            Message::CardShare => {
                let Some((_, path, _)) = &self.capture_card else {
                    return Task::none();
                };
                // A file is shared by being on the clipboard, to be pasted where it goes.
                let uri = format!("file://{}\n", path.display());
                let copy =
                    copy_to_clipboard("text/uri-list", uri.into_bytes(), "The file is on the clipboard");
                Task::batch([self.close_card(), copy])
            }
            Message::CloseCard(serial) => {
                if self
                    .capture_card
                    .as_ref()
                    .is_some_and(|(_, _, shown)| *shown == serial)
                    && self.capture_surface.is_none()
                {
                    self.close_card()
                } else {
                    Task::none()
                }
            }
            Message::StopRecording => {
                if self.recording.is_some() {
                    channel::send(&ShellMessage::StopRecording);
                    self.pill = Some(("Saving the recording…".to_owned(), false));
                }
                Task::none()
            }
            Message::SnapHover(hovered) => {
                if let Some(picker) = &mut self.snap {
                    picker.hovered = hovered;
                }
                Task::none()
            }
            Message::SnapChose(layout, zone) => {
                if let Some(picker) = &self.snap {
                    channel::send(&ShellMessage::Snap {
                        id: picker.window,
                        layout,
                        zone,
                    });
                }
                self.close_snap()
            }
            Message::SnapAmity => self.ask_amity_to_arrange(),
            Message::SnapAnswered(asked) => {
                let close = self.close_snap();
                match asked {
                    Some(Asked {
                        result: Ok(reply), ..
                    }) => {
                        self.tell(
                            ToastKind::Information,
                            "Amity",
                            reply.text,
                            &[("Dismiss", "dismiss")],
                        );
                    }
                    Some(Asked {
                        result: Err(error), ..
                    }) => {
                        self.tell(
                            ToastKind::Failure,
                            "Amity could not be asked",
                            error.to_string(),
                            &[("Dismiss", "dismiss")],
                        );
                    }
                    None => {}
                }
                Task::batch([close, self.sync_toast_surface()])
            }
            Message::CloseSnap => self.close_snap(),
            Message::UpdateChecked(result) => {
                self.updating = false;
                let (mut settings, _) = <amity_config::Updates as amity_config::Settings>::load_for_writing();
                match result.unwrap_or_else(|| Err("the update service was not asked".to_owned())) {
                    Ok(found) => {
                        settings.checked = Some(unix_now());
                        settings.available =
                            found.filter(|version| settings.pending_restart.as_ref() != Some(version));
                    }
                    Err(problem) => eprintln!("amity-shell: updates could not be looked for: {problem}"),
                }
                if let Err(error) = amity_config::Settings::save(&settings) {
                    eprintln!("amity-shell: the update settings were not stored: {error}");
                }
                Task::none()
            }
            Message::UpdateInstalled(version, result) => {
                self.updating = false;
                let (mut settings, _) = <amity_config::Updates as amity_config::Settings>::load_for_writing();
                let result = result.unwrap_or_else(|| Err("the update service was not asked".to_owned()));
                settings.record(&version, unix_now(), result.is_ok());
                settings.scheduled = None;
                if let Err(error) = amity_config::Settings::save(&settings) {
                    eprintln!("amity-shell: the update settings were not stored: {error}");
                }
                match result {
                    Ok(()) => {
                        self.tell(
                            ToastKind::Success,
                            &format!("AmityOS {} installed", ellipsize(&version, 16)),
                            "It starts with the next restart".to_owned(),
                            &[("Dismiss", "dismiss")],
                        );
                    }
                    Err(problem) => {
                        self.tell(
                            ToastKind::Failure,
                            "The update was not installed",
                            problem,
                            &[("Dismiss", "dismiss")],
                        );
                    }
                }
                self.sync_toast_surface()
            }
            Message::CrashReport(unit, report) => {
                let Some(dialog) = self
                    .crash
                    .as_mut()
                    .filter(|dialog| dialog.ended.as_ref().is_some_and(|ended| ended.unit == unit))
                else {
                    return Task::none();
                };
                if let Some(report) = report {
                    dialog.lines = crate::crash::detail_lines(
                        Some(&report),
                        dialog.ended.as_ref().expect("filtered"),
                        dialog.uptime,
                    );
                    dialog.report = Some(report);
                }
                Task::none()
            }
            Message::CrashAsk => {
                let name = self
                    .crash
                    .as_ref()
                    .map(|dialog| dialog.name.clone())
                    .unwrap_or_default();
                let close = self.close_crash();
                let open = self.open_launcher();
                let mode = self.set_launcher_mode(LauncherMode::Amity);
                self.query = format!("Why did {name} quit unexpectedly?");
                Task::batch([close, open, mode])
            }
            Message::CrashDetails => {
                if let Some(dialog) = &mut self.crash {
                    dialog.details_open = !dialog.details_open;
                }
                Task::none()
            }
            Message::CrashInclude => {
                if let Some(dialog) = &mut self.crash {
                    dialog.include = !dialog.include;
                }
                Task::none()
            }
            Message::CrashClose => self.close_crash(),
            Message::CrashSend => {
                let (Some(dialog), Some(home)) = (&self.crash, home_directory()) else {
                    return Task::none();
                };
                let text = crash_report_text(dialog);
                let application = dialog.entry.clone().unwrap_or_else(|| dialog.name.clone());
                let kept = crate::crash::keep(&home, &application, &text);
                if let Some(dialog) = &mut self.crash {
                    dialog.sent = Some(match kept {
                        Ok(_) => "Report kept for sending".to_owned(),
                        Err(error) => format!("The report was not kept: {error}"),
                    });
                }
                Task::none()
            }
            Message::CrashReopen => {
                let entry = self
                    .crash
                    .as_ref()
                    .and_then(|dialog| dialog.entry.clone())
                    .and_then(|id| self.catalogue.iter().find(|entry| entry.id == id).cloned());
                let close = self.close_crash();
                match entry {
                    Some(entry) => match self.start_app(&entry, &[]) {
                        Ok(_) => close,
                        Err(error) => Task::batch([
                            close,
                            self.say_not_started(&entry.name.clone(), error.to_string()),
                        ]),
                    },
                    None => close,
                }
            }
            Message::DesktopMenu(point) => self.open_menu(menu::Menu {
                rows: desktop_menu(),
                at: point,
                width: menu::DESKTOP_WIDTH,
                above: false,
                highlighted: None,
            }),
            Message::AppMenu(index, bounds) => self.open_app_menu(index, bounds),
            Message::CloseMenu => self.close_menu(),
            Message::MenuChose(choice) => {
                let close = self.close_menu();
                Task::batch([close, self.choose(choice)])
            }
            Message::ControlKey(character, shift) => {
                if let Some(open) = &self.menu {
                    return match open.choice_of_keys(true, shift, &character) {
                        Some(choice) => self.update(Message::MenuChose(choice)),
                        None => Task::none(),
                    };
                }
                match character.as_str() {
                    "r" => self.update(Message::LauncherAction(LauncherAction::RunLastBuild)),
                    "`" => self.update(Message::LauncherAction(LauncherAction::OpenTerminal)),
                    _ => Task::none(),
                }
            }
            Message::SliderDone(slider, problem) => {
                self.slider_out[slider] = false;
                if let (Some(problem), Some(centre)) = (problem, &mut self.control) {
                    centre.problem = Some(problem);
                }
                match self.slider_wanted[slider].take() {
                    Some(fraction) => self.slide(slider, fraction),
                    None => Task::none(),
                }
            }
            Message::Mute => on_worker(
                || Some(crate::status::toggle_mute().err()),
                |problem: Option<Option<String>>| Message::ControlDone(0, problem.flatten()),
            ),
            Message::ControlSettings => match self.open_settings(None) {
                Ok(()) => self.close_control(),
                Err(problem) => {
                    if let Some(centre) = &mut self.control {
                        centre.problem = Some(problem);
                    }
                    Task::none()
                }
            },
            Message::ControlPower => {
                let close = self.close_control();
                Task::batch([close, self.open_power()])
            }
            Message::ControlDone(task, problem) => {
                // 0: a slider or the sound's symbol, which say only what went wrong.
                if task != 0 && task != self.control_task {
                    return Task::none();
                }
                if let Some(centre) = &mut self.control {
                    if task != 0 {
                        centre.busy = None;
                    }
                    if problem.is_some() || task != 0 {
                        centre.problem = problem;
                    }
                }
                let status = on_worker(crate::status::read_status, Message::StatusRead);
                Task::batch([self.read_control(), status])
            }
            Message::ClearNotifications => {
                let mut ids: Vec<u32> = self
                    .history
                    .iter()
                    .chain(self.toasts.iter())
                    .chain(self.kept_back.iter())
                    .map(|toast| toast.id)
                    .collect();
                ids.sort_unstable();
                ids.dedup();
                let tasks: Vec<Task<Message>> = ids
                    .into_iter()
                    .map(|id| self.take_notification(id, crate::notifications::Closed::Dismissed))
                    .collect();
                Task::batch(tasks)
            }
            Message::Service(event) => match event {
                crate::notifications::Event::Ready(connection) => {
                    self.service = Some(connection);
                    Task::none()
                }
                crate::notifications::Event::Unavailable(why) => {
                    eprintln!("amity-shell: the notification service is not there: {why}");
                    Task::none()
                }
                crate::notifications::Event::Notify(notification) => {
                    // While the session is locked, what comes is listed on the lock screen
                    // (the newest two); the notifications themselves are not drawn.
                    if let Some(lock) = &mut self.lock {
                        let amity = notification.app.eq_ignore_ascii_case("amity");
                        lock.away.insert(
                            0,
                            crate::surface::lock::Away {
                                picture: app_picture(&notification.app, &self.catalogue),
                                amity,
                                title: notification.summary.chars().take(80).collect(),
                                body: notification.body.chars().take(160).collect(),
                            },
                        );
                        lock.away.truncate(2);
                    }
                    let shown = self.post_app(notification);
                    self.sync_control_glass();
                    shown
                }
                crate::notifications::Event::AppEnded(ended) => self.app_ended(ended),
                crate::notifications::Event::Install(what) => self.ask_install(what),
                crate::notifications::Event::Access(ask) => self.ask_permission(ask),
                crate::notifications::Event::Unsaved(unsaved) => {
                    self.unsaved.retain(|known| known.key != unsaved.key);
                    if self.unsaved.len() < 64 {
                        self.unsaved.push(unsaved);
                    }
                    self.refresh_unsaved();
                    Task::none()
                }
                crate::notifications::Event::Choose(ask) => self.ask_chooser(ask),
                crate::notifications::Event::ChooseClosed(handle) => {
                    self.chooser_queue.retain(|ask| {
                        let keep = ask.handle != handle;
                        if !keep {
                            ask.cancel();
                        }
                        keep
                    });
                    if self.chooser_ask.as_ref().is_some_and(|ask| ask.handle == handle) {
                        self.cancel_chooser()
                    } else {
                        Task::none()
                    }
                }
                crate::notifications::Event::Kept(key) => {
                    self.unsaved.retain(|known| known.key != key);
                    self.refresh_unsaved();
                    Task::none()
                }
                crate::notifications::Event::Close(number) => {
                    let id = self
                        .history
                        .iter()
                        .chain(self.toasts.iter())
                        .chain(self.kept_back.iter())
                        .find(|toast| toast.source.as_ref().map(|(_, id)| *id) == Some(number))
                        .map(|toast| toast.id);
                    match id {
                        Some(id) => self.take_notification(id, crate::notifications::Closed::ByCall),
                        None => Task::none(),
                    }
                }
            },
            Message::ServiceSent(result) => {
                if let Err(problem) = result {
                    eprintln!("amity-shell: an application could not be told: {problem}");
                }
                Task::none()
            }
            Message::ToggleCalendar => {
                if self.calendar_surface.is_some() {
                    self.close_calendar()
                } else {
                    self.open_calendar()
                }
            }
            Message::CloseCalendar => self.close_calendar(),
            Message::CalendarMonth(by) => {
                if self.calendar.is_some() {
                    let (year, month) = self.calendar_month;
                    self.calendar_month = crate::calendar::month_after(year, month, by.clamp(-1, 1));
                    self.refresh_calendar();
                }
                Task::none()
            }
            Message::CalendarsRead(reading, read) => {
                if reading == self.calendars_read {
                    if let Some(read) = read {
                        self.calendars = read;
                        self.refresh_calendar();
                    }
                }
                Task::none()
            }
            Message::FocusToggle => self.toggle_focus(),
            Message::FilesFound(number, files) => {
                if number == self.prompt.search && self.prompt.mode == LauncherMode::Search {
                    self.prompt.files = files;
                    self.selected = self.selected.min(self.search_rows().len().saturating_sub(1));
                }
                Task::none()
            }
            Message::PowerChoose(choice) => {
                if let Some(dialog) = &mut self.power {
                    dialog.choice = choice;
                    dialog.error = None;
                }
                Task::none()
            }
            Message::PowerCancel => self.close_power(),
            Message::PowerConfirm => self.confirm_power_saving(),
            // Applications cannot be asked to save yet.
            Message::PowerSave(index) => {
                let Some(app) = self
                    .power
                    .as_ref()
                    .and_then(|dialog| dialog.unsaved.get(index))
                    .cloned()
                else {
                    return Task::none();
                };
                self.ask_to_save(&app.key)
            }
            Message::UnsavedSaved(key, result) => {
                if let Err(why) = result {
                    let name = self.power.as_ref().and_then(|dialog| {
                        dialog
                            .unsaved
                            .iter()
                            .find(|app| app.key == key)
                            .map(|app| app.app.clone())
                    });
                    if let Some(dialog) = &mut self.power {
                        dialog.error = Some(format!("{} did not save: {why}", name.unwrap_or_default()));
                    }
                }
                Task::none()
            }
            Message::UnsavedOwner(key, owned) => {
                if !owned {
                    self.unsaved.retain(|unsaved| unsaved.key != key);
                    self.refresh_unsaved();
                }
                Task::none()
            }
            Message::PowerSavedAll(results) => {
                let failed: Vec<String> = results
                    .iter()
                    .filter(|(_, result)| result.is_err())
                    .filter_map(|(key, _)| {
                        self.power.as_ref().and_then(|dialog| {
                            dialog
                                .unsaved
                                .iter()
                                .find(|app| app.key == *key)
                                .map(|app| app.app.clone())
                        })
                    })
                    .collect();
                if failed.is_empty() {
                    self.confirm_power()
                } else {
                    if let Some(dialog) = &mut self.power {
                        dialog.error = Some(format!(
                            "{} did not save, so nothing was done.",
                            failed.join(", ")
                        ));
                    }
                    Task::none()
                }
            }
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
                    Key::Named(Named::Enter) => self.confirm_power_saving(),
                    _ => Task::none(),
                }
            }
            Message::Key(id, key) if Some(id) == self.chooser_surface => {
                let Some(chooser) = &mut self.chooser else {
                    return Task::none();
                };
                match key {
                    Key::Named(Named::Escape) if chooser.formats_open => {
                        chooser.formats_open = false;
                        Task::none()
                    }
                    Key::Named(Named::Escape) if chooser.new_folder.is_some() => {
                        chooser.new_folder = None;
                        iced::widget::operation::focus(crate::surface::chooser::NAME_ID)
                    }
                    Key::Named(Named::Escape) => self.cancel_chooser(),
                    Key::Named(Named::ArrowDown) => {
                        chooser.step(1);
                        Task::none()
                    }
                    Key::Named(Named::ArrowUp) => {
                        chooser.step(-1);
                        Task::none()
                    }
                    Key::Named(Named::Enter) => match chooser
                        .selected
                        .and_then(|index| chooser.entries.get(index))
                        .cloned()
                    {
                        Some(entry)
                            if entry.folder && chooser.request.mode != crate::chooser::Mode::SaveFiles =>
                        {
                            chooser.go(entry.path);
                            Task::none()
                        }
                        _ => self.confirm_chooser(),
                    },
                    _ => Task::none(),
                }
            }
            Message::Key(id, key) if Some(id) == self.install_surface => match key {
                Key::Named(Named::Escape) => self.update(Message::InstallCancel),
                Key::Named(Named::Enter) => self.update(Message::InstallConfirm),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.prompt_surface => match key {
                Key::Named(Named::Escape) => self.update(Message::PromptAnswer(2)),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.capture_surface => match key {
                Key::Named(Named::Escape) => {
                    if self.capture_tool.as_ref().is_some_and(|tool| tool.folders_open) {
                        if let Some(tool) = &mut self.capture_tool {
                            tool.folders_open = false;
                        }
                        Task::none()
                    } else {
                        self.close_capture()
                    }
                }
                Key::Named(Named::Enter) => self.update(Message::CaptureTake),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.snap_surface => match key {
                Key::Named(Named::Escape) => self.close_snap(),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.overview_surface => {
                let Some(open) = &mut self.overview else {
                    return Task::none();
                };
                match key {
                    Key::Named(Named::Escape) => self.close_overview(),
                    Key::Named(Named::ArrowRight | Named::ArrowDown | Named::Tab) => {
                        open.selected = crate::overview::step(&open.layout.windows, open.selected, 1);
                        Task::none()
                    }
                    Key::Named(Named::ArrowLeft | Named::ArrowUp) => {
                        open.selected = crate::overview::step(&open.layout.windows, open.selected, -1);
                        Task::none()
                    }
                    Key::Named(Named::Enter) => match open.selected {
                        Some(chosen) => self.update(Message::OverviewChose(chosen)),
                        None => self.close_overview(),
                    },
                    _ => Task::none(),
                }
            }
            Message::Key(id, key) if Some(id) == self.sheet_surface => match key {
                Key::Named(Named::Escape) => self.update(Message::CloseSheet),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.crash_surface => match key {
                Key::Named(Named::Escape) => self.close_crash(),
                Key::Named(Named::Enter) => self.update(Message::CrashReopen),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.menu_surface => match key {
                Key::Named(Named::Escape) => self.close_menu(),
                Key::Named(Named::ArrowDown | Named::Tab) => {
                    if let Some(open) = &mut self.menu {
                        open.step(true);
                    }
                    Task::none()
                }
                Key::Named(Named::ArrowUp) => {
                    if let Some(open) = &mut self.menu {
                        open.step(false);
                    }
                    Task::none()
                }
                Key::Named(Named::Enter) => match self.menu.as_ref().and_then(menu::Menu::highlighted_choice)
                {
                    Some(choice) => self.update(Message::MenuChose(choice)),
                    None => Task::none(),
                },
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.control_surface => match key {
                Key::Named(Named::Escape) => self.close_control(),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.wifi_surface => match key {
                // Escape first takes back what was opened for typing, then closes.
                Key::Named(Named::Escape) => {
                    let typing = self
                        .wifi
                        .as_ref()
                        .is_some_and(|picker| picker.chosen.is_some() || picker.naming.is_some());
                    if typing {
                        self.update(Message::WifiCancel)
                    } else {
                        self.close_wifi()
                    }
                }
                Key::Named(Named::Tab) => self.update(Message::WifiFocus(true)),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.calendar_surface => match key {
                Key::Named(Named::Escape) => self.close_calendar(),
                // The arrows go through the months.
                Key::Named(Named::ArrowLeft) => self.update(Message::CalendarMonth(-1)),
                Key::Named(Named::ArrowRight) => self.update(Message::CalendarMonth(1)),
                _ => Task::none(),
            },
            Message::Key(id, key) if Some(id) == self.offline_surface => match key {
                Key::Named(Named::Escape) => self.update(Message::CloseOffline),
                Key::Named(Named::Enter) => self.update(Message::OfflineRetry),
                _ => Task::none(),
            },
            Message::Key(id, key) => {
                if Some(id) != self.launcher {
                    return Task::none();
                }
                let searching = self.prompt.mode == LauncherMode::Search;
                // Up and Down move through what is listed: the search's rows, or the
                // recent projects.
                let listed = if searching {
                    self.search_rows().len()
                } else {
                    self.prompt.projects.len()
                };
                let moved = |position: usize, down: bool| move_selection(position, listed, down);
                match key {
                    Key::Named(Named::Escape) => self.close_launcher(),
                    Key::Named(Named::Tab) => self.set_launcher_mode(if searching {
                        LauncherMode::Amity
                    } else {
                        LauncherMode::Search
                    }),
                    Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                        let down = key == Key::Named(Named::ArrowDown);
                        if searching {
                            self.selected = moved(self.selected, down);
                        } else {
                            self.prompt.project = moved(self.prompt.project, down);
                        }
                        Task::none()
                    }
                    Key::Named(Named::Enter) => self.submit_launcher(),
                    _ => Task::none(),
                }
            }
            Message::DesktopItemPressed(index) => {
                for (position, item) in self.desktop.iter_mut().enumerate() {
                    item.selected = position == index;
                }
                // A second press on the same item soon after the first opens it.
                let now = std::time::Instant::now();
                let again = self
                    .desktop_pressed
                    .is_some_and(|(pressed, at)| pressed == index && now.duration_since(at) <= DOUBLE_PRESS);
                if again {
                    self.desktop_pressed = None;
                    self.open_desktop_item(index)
                } else {
                    self.desktop_pressed = Some((index, now));
                    Task::none()
                }
            }
            Message::DesktopRead(read) => {
                self.take_desktop(read);
                Task::none()
            }
            Message::DesktopPressed => {
                for item in &mut self.desktop {
                    item.selected = false;
                }
                self.desktop_pressed = None;
                Task::none()
            }
            Message::StatusRead(mut status) => {
                if self.sliding() {
                    status.volume = self.status.volume.or(status.volume);
                }
                if status != self.status {
                    self.status = status;
                    self.refresh_taskbar();
                }
                Task::none()
            }
            Message::ItemOpened(name, problem) => match problem {
                Some(problem) => {
                    eprintln!("amity-shell: {name} could not be opened: {problem}");
                    self.tell(
                        ToastKind::Failure,
                        &format!("{} could not be opened", ellipsize(&name, toast::NAME_FITS)),
                        problem,
                        &[("Dismiss", "dismiss")],
                    );
                    self.sync_toast_surface()
                }
                None => Task::none(),
            },
            Message::ToastAction(id, key)
                if self
                    .toasts
                    .iter()
                    .chain(self.history.iter())
                    .any(|toast| toast.id == id && toast.source.is_some()) =>
            {
                // An application's action goes back to it; "Dismiss" only closes.
                let number = self
                    .toasts
                    .iter()
                    .chain(self.history.iter())
                    .find(|toast| toast.id == id)
                    .and_then(|toast| toast.source.as_ref().map(|(_, number)| *number));
                let resident = self
                    .toasts
                    .iter()
                    .chain(self.history.iter())
                    .any(|toast| toast.id == id && toast.resident);
                if resident && key != "dismiss" {
                    // It stays: the application is told of the action only.
                    return match (number, self.service.clone()) {
                        (Some(number), Some(connection)) => {
                            self.signal(crate::notifications::invoked(connection, number, key))
                        }
                        _ => Task::none(),
                    };
                }
                // The application hears of the action before it hears that the
                // notification was closed: some wait for the one and end on the other.
                let told = match (number, self.service.clone()) {
                    (Some(number), Some(connection)) => self.signal(async move {
                        if key != "dismiss" {
                            crate::notifications::invoked(connection.clone(), number, key).await?;
                        }
                        crate::notifications::closed(
                            connection,
                            number,
                            crate::notifications::Closed::Dismissed,
                        )
                        .await
                    }),
                    _ => Task::none(),
                };
                self.toasts.retain(|toast| toast.id != id);
                self.kept_back.retain(|toast| toast.id != id);
                self.history.retain(|toast| toast.id != id);
                self.sync_control_glass();
                Task::batch([told, self.sync_toast_surface()])
            }
            Message::ToastAction(id, key) => {
                self.toasts.retain(|toast| toast.id != id);
                self.history.retain(|toast| toast.id != id);
                let answer = self
                    .answers
                    .iter()
                    .position(|(toast, _)| *toast == id)
                    .map(|at| self.answers.remove(at).1);
                let toasts = self.sync_toast_surface();
                // "Show answer": the launcher opens with what Amity said.
                match answer.filter(|_| key == ANSWER_KEY) {
                    Some(text) => {
                        let close = self.close_launcher();
                        let open = self.open_launcher();
                        self.prompt.notice = Some(Notice { text, failed: false });
                        Task::batch([toasts, close, open])
                    }
                    None => toasts,
                }
            }
            // Layer-shell requests are carried out by the runtime.
            _ => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AgentKind;

    fn window(id: u64, app_id: &str, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: app_id.into(),
            minimized,
            maximized: false,
            fullscreen: false,
            output: None,
            space: 1,
            place: None,
        }
    }

    #[test]
    fn a_session_taskbar_has_one_button_per_window_in_creation_order() {
        let now = Local::now();
        let windows = [window(2, "foot", false), window(1, "org.example.Editor", true)];
        let bar = session_taskbar(
            &windows,
            Some(2),
            &[],
            now,
            &Appearance::default(),
            AmityLink::StandIn,
        );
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
            AmityLink::StandIn,
        );
        assert_eq!(bar.apps[0].mark, Mark::Running);
    }

    #[test]
    fn parts_without_a_service_are_hidden_in_a_session() {
        let bar = |amity| session_taskbar(&[], None, &[], Local::now(), &Appearance::default(), amity);
        let standing_in = bar(AmityLink::StandIn);
        assert!(standing_in.sections.apps && standing_in.sections.prompt && standing_in.sections.key_caps);
        assert!(!standing_in.sections.status && !standing_in.sections.workspace);
        // Amity's state is shown: what answers is the stand-in, and the taskbar says so.
        assert!(standing_in.sections.agent && !standing_in.offline);
        assert_eq!(
            (standing_in.agent.kind, standing_in.agent.detail.as_str()),
            (AgentKind::StandIn, "stand-in")
        );
        // Not reachable: the prompt's place says so (screenshot 15).
        let offline = bar(AmityLink::Offline);
        assert!(offline.offline);
        assert_eq!(
            (offline.agent.kind, offline.agent.detail.as_str()),
            (AgentKind::Offline, "offline")
        );
        assert_eq!(bar(AmityLink::Cloud).agent.kind, AgentKind::Ready);
        assert!(!bar(AmityLink::SignedOut).offline);
    }

    #[test]
    fn the_taskbar_follows_the_appearance_settings() {
        let appearance = Appearance {
            show_prompt: false,
            icon_size: amity_config::IconSize::Large,
            ..Appearance::default()
        };
        let bar = session_taskbar(&[], None, &[], Local::now(), &appearance, AmityLink::StandIn);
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

    /// A shell as in a session, with no compositor behind it. Nothing it starts is run:
    /// the tasks its updates return are dropped.
    fn session() -> Shell {
        let (mut shell, _) = Shell::boot(false);
        // What waits for Amity in a test is not what waits on this computer, and is not
        // kept on its disk.
        shell.waiting = amityd::Queue::load_from(None);
        shell.amity = AmityLink::StandIn;
        shell
    }

    fn status(link: amityd::Link) -> Option<amityd::Status> {
        use amityd::Provider as _;
        Some(amityd::StandIn::new(link).status())
    }

    fn unanswered(text: &str) -> Option<Asked> {
        Some(Asked {
            request: amityd::Request::new(text),
            result: Err(amityd::Error::Offline),
        })
    }

    #[test]
    fn a_request_made_while_amity_is_away_waits_and_is_sent_when_amity_is_back() {
        let mut shell = session();
        let _ = shell.update(Message::ToggleLauncher);
        shell.query = "Explain the build error".to_owned();
        let _ = shell.update(Message::Submit);
        let work = shell.launcher_work;
        let _ = shell.update(Message::AmityAnswered(
            work,
            unanswered("Explain the build error"),
        ));

        // The launcher made way for the dialog, the taskbar says so, and the request waits.
        assert!(!shell.launcher_open());
        let dialog = shell.offline.clone().expect("the offline dialog");
        assert_eq!(dialog.waiting, ["Explain the build error"]);
        assert!(shell.offline_surface.is_some() && shell.dim() == Dim::Dialog);
        assert!(shell.bar.offline && shell.amity == AmityLink::Offline);
        assert_eq!(shell.waiting.len(), 1);

        // "View" lists what waits; "Try again" is under way until the link was looked at.
        let _ = shell.update(Message::OfflineView);
        assert!(shell.offline.as_ref().unwrap().listed);
        let _ = shell.update(Message::OfflineRetry);
        assert!(shell.offline.as_ref().unwrap().trying);
        let _ = shell.update(Message::AmitySeen(status(amityd::Link::Offline)));
        let dialog = shell.offline.as_ref().unwrap();
        assert!(!dialog.trying && dialog.listed && dialog.waiting.len() == 1);
        // A look that did not finish ends the wait for it too.
        let _ = shell.update(Message::OfflineRetry);
        let _ = shell.update(Message::AmitySeen(None));
        assert!(!shell.offline.as_ref().unwrap().trying);

        // Amity is back: the dialog closes by itself and the request is on its way. It
        // waits until its answer is here.
        let _ = shell.update(Message::AmitySeen(status(amityd::Link::Connected)));
        assert!(shell.offline.is_none() && shell.offline_surface.is_none());
        assert!(!shell.bar.offline && shell.sending && shell.dim() == Dim::None);
        assert_eq!(shell.waiting.len(), 1);
        let answered = Asked {
            request: amityd::Request::new("Explain the build error"),
            result: Ok(amityd::Reply {
                source: amityd::Source::StandIn,
                text: "the answer".to_owned(),
                proposals: Vec::new(),
            }),
        };
        let _ = shell.update(Message::WaitingSent(Some(answered)));
        assert!(shell.waiting.is_empty() && !shell.sending);
        assert_eq!(shell.toast_titles(), ["Amity answered"]);

        // "Show answer" opens the launcher with what Amity said.
        let toast = shell.toasts[0].id;
        let _ = shell.update(Message::ToastAction(toast, ANSWER_KEY.to_owned()));
        assert!(shell.launcher_open() && shell.toasts.is_empty() && shell.answers.is_empty());
        assert_eq!(shell.prompt.notice, Some(said("the answer")));
    }

    #[test]
    fn only_a_few_answers_are_offered_at_once() {
        let mut shell = session();
        for number in 0..5 {
            shell
                .waiting
                .push(amityd::Request::new(format!("request {number}")))
                .unwrap();
        }
        for number in 0..5 {
            let answered = Asked {
                request: amityd::Request::new(format!("request {number}")),
                result: Ok(amityd::Reply {
                    source: amityd::Source::StandIn,
                    text: format!("answer {number}"),
                    proposals: Vec::new(),
                }),
            };
            let _ = shell.update(Message::WaitingSent(Some(answered)));
        }
        assert!(shell.waiting.is_empty());
        // The newest three: the others made way, with their notifications.
        assert_eq!(shell.toasts.len(), ANSWERS_SHOWN);
        let kept: Vec<&str> = shell.answers.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(kept, ["answer 2", "answer 3", "answer 4"]);
        let shown: Vec<u32> = shell.toasts.iter().map(|toast| toast.id).collect();
        assert!(shell.answers.iter().all(|(id, _)| shown.contains(id)));
    }

    #[test]
    fn a_request_made_just_before_the_launcher_closed_still_waits() {
        let mut shell = session();
        let _ = shell.update(Message::ToggleLauncher);
        shell.query = "First".to_owned();
        let _ = shell.update(Message::Submit);
        let asked = shell.launcher_work;
        // The launcher was closed before it was known that Amity is away: no dialog
        // comes up, but the request was made, and waits.
        let _ = shell.update(Message::CloseLauncher);
        let _ = shell.update(Message::AmityAnswered(asked, unanswered("First")));
        assert!(shell.offline.is_none() && !shell.launcher_open());
        assert_eq!(shell.waiting.len(), 1);
        assert!(shell.bar.offline);
        // An answer that comes back late is dropped as before.
        let late = Asked {
            request: amityd::Request::new("First"),
            result: Ok(amityd::Reply {
                source: amityd::Source::StandIn,
                text: "late".to_owned(),
                proposals: Vec::new(),
            }),
        };
        let _ = shell.update(Message::AmityAnswered(asked, Some(late)));
        assert!(shell.prompt.notice.is_none());

        // "Forget these requests" in the dialog: nothing waits any more.
        let _ = shell.update(Message::OpenOffline);
        let _ = shell.update(Message::OfflineView);
        assert!(shell.offline.as_ref().unwrap().listed);
        let _ = shell.update(Message::OfflineForget);
        assert!(shell.waiting.is_empty());
        let dialog = shell.offline.as_ref().unwrap();
        assert!(dialog.waiting.is_empty() && !dialog.listed);

        // Opening the launcher or the power dialog takes the offline dialog's place.
        let _ = shell.update(Message::ToggleLauncher);
        assert!(shell.launcher_open() && shell.offline.is_none() && shell.offline_surface.is_none());
        let _ = shell.update(Message::OpenOffline);
        assert!(shell.offline.is_some() && !shell.launcher_open());
        // The surface closed from outside: the shell's idea of it follows.
        let surface = shell.offline_surface.unwrap();
        let _ = shell.update(Message::SurfaceClosed(surface));
        assert!(shell.offline.is_none() && shell.offline_surface.is_none() && shell.dim() == Dim::None);

        // The queue is full: the launcher stays and says that the request is not kept.
        for number in 0..amityd::Queue::LIMIT {
            shell
                .waiting
                .push(amityd::Request::new(format!("request {number}")))
                .unwrap();
        }
        let _ = shell.update(Message::ToggleLauncher);
        shell.query = "One too many".to_owned();
        let _ = shell.update(Message::Submit);
        let _ = shell.update(Message::AmityAnswered(
            shell.launcher_work,
            unanswered("One too many"),
        ));
        assert!(shell.launcher_open() && shell.offline.is_none() && !shell.prompt.busy);
        let notice = shell.prompt.notice.clone().expect("a notice");
        assert!(
            notice.failed && notice.text.contains("could not be kept"),
            "{}",
            notice.text
        );
        assert_eq!(shell.waiting.len(), amityd::Queue::LIMIT);

        // Amity away again while a waiting request is on its way: it goes on waiting.
        shell.amity = AmityLink::StandIn;
        let _ = shell.update(Message::AmitySeen(status(amityd::Link::Connected)));
        assert!(shell.sending);
        let _ = shell.update(Message::WaitingSent(unanswered("request 0")));
        assert!(!shell.sending && shell.waiting.len() == amityd::Queue::LIMIT);
        assert!(shell.toasts.is_empty());
    }

    fn said(text: &str) -> Notice {
        Notice {
            text: text.to_owned(),
            failed: false,
        }
    }

    #[test]
    fn what_comes_back_late_is_not_shown() {
        let mut shell = session();
        let _ = shell.update(Message::ToggleLauncher);
        assert!(shell.launcher_open());
        shell.query = "Scaffold a game".to_owned();
        let _ = shell.update(Message::Submit);
        assert!(shell.prompt.busy);
        let asked = shell.launcher_work;

        // Tab turns the field to the search: nothing is waited for any more, and the
        // answer to the request is not shown there.
        let launcher = shell.launcher.unwrap();
        let _ = shell.update(Message::Key(launcher, Key::Named(Named::Tab)));
        assert!(!shell.prompt.busy && shell.prompt.mode == LauncherMode::Search);
        let _ = shell.update(Message::LauncherSaid(asked, false, said("late")));
        assert!(shell.prompt.notice.is_none());

        // Closed and opened again: what the earlier launcher asked is not this one's.
        let _ = shell.update(Message::Key(launcher, Key::Named(Named::Tab)));
        shell.query = "Another".to_owned();
        let _ = shell.update(Message::Submit);
        let asked = shell.launcher_work;
        let _ = shell.update(Message::CloseLauncher);
        let _ = shell.update(Message::ToggleLauncher);
        assert!(shell.launcher_open() && !shell.prompt.busy);
        let _ = shell.update(Message::LauncherSaid(asked, false, said("late")));
        assert!(shell.prompt.notice.is_none() && !shell.prompt.busy);

        // The answer to what this launcher asked is shown.
        shell.query = "This one".to_owned();
        let _ = shell.update(Message::Submit);
        let _ = shell.update(Message::LauncherSaid(shell.launcher_work, false, said("answer")));
        assert_eq!(shell.prompt.notice, Some(said("answer")));
        assert!(!shell.prompt.busy);

        // Enter once more while the launcher is closing starts nothing.
        let _ = shell.update(Message::CloseLauncher);
        shell.query = "Again".to_owned();
        let _ = shell.update(Message::Submit);
        assert!(!shell.prompt.busy);
    }

    #[test]
    fn a_clone_is_refused_or_said_where_it_was_asked() {
        assert!(
            home_directory().is_some(),
            "this test needs a home directory in the environment"
        );
        let mut shell = session();
        let _ = shell.update(Message::ToggleLauncher);
        let _ = shell.update(Message::LauncherAction(LauncherAction::CloneRepository));
        assert_eq!(shell.prompt.mode, LauncherMode::Clone);

        // What is not an address, and an address that gives the folder no name, are
        // refused, and nothing is started.
        for (typed, part_of_the_answer) in [
            ("not an address", "not the address"),
            ("https://example.org/.git", "no name"),
        ] {
            shell.query = typed.to_owned();
            let _ = shell.update(Message::Submit);
            let notice = shell.prompt.notice.clone().expect("a refusal");
            assert!(
                notice.failed && notice.text.contains(part_of_the_answer),
                "{typed}"
            );
            assert!(!shell.prompt.busy);
        }

        shell.query = "https://example.org/team/demo.git".to_owned();
        let _ = shell.update(Message::Submit);
        assert!(shell.prompt.busy);
        // A worker that died says nothing. That is a failure: the field stays as it is
        // for another try.
        let _ = shell.update(Message::LauncherSaid(
            shell.launcher_work,
            true,
            Notice::default(),
        ));
        assert_eq!(shell.prompt.mode, LauncherMode::Clone);
        assert!(shell.prompt.notice.as_ref().is_some_and(|notice| notice.failed));
        assert_eq!(shell.query, "https://example.org/team/demo.git");

        // A clone that worked: back to asking Amity, with an empty field.
        let _ = shell.update(Message::Submit);
        let done = said("Cloned demo into ~/projects.");
        let _ = shell.update(Message::LauncherSaid(shell.launcher_work, true, done.clone()));
        assert_eq!(shell.prompt.mode, LauncherMode::Amity);
        assert!(shell.query.is_empty() && !shell.prompt.busy);
        assert_eq!(shell.prompt.notice, Some(done));
    }

    #[test]
    fn the_search_goes_on_page_by_page() {
        let mut shell = session();
        let entry = |number: usize| DesktopEntry {
            id: format!("app-{number:02}"),
            name: format!("App {number:02}"),
            generic_name: None,
            comment: None,
            exec: "x".into(),
            icon: None,
            terminal: false,
            path: None,
            startup_wm_class: None,
            categories: vec![],
            keywords: vec![],
            source: PathBuf::new(),
        };
        shell.catalogue = (0..20).map(entry).collect();
        shell.results = (0..20).collect();
        shell.selected = 0;
        let places = |shell: &Shell| -> Vec<usize> {
            shell
                .search_page()
                .0
                .into_iter()
                .map(|(place, _)| place)
                .collect()
        };
        assert_eq!(places(&shell), (0..9).collect::<Vec<_>>());
        shell.selected = 9;
        assert_eq!(places(&shell), (9..18).collect::<Vec<_>>());
        shell.selected = 19;
        assert_eq!(places(&shell), [18, 19]);
        assert_eq!(shell.search_page().1, 20);
        // A highlight past the end, as after a list got shorter, shows the last page.
        shell.selected = 40;
        assert_eq!(places(&shell), [18, 19]);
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

    #[test]
    fn the_calendar_opens_above_the_clock_and_goes_through_the_months() {
        let mut shell = session();
        let _ = shell.update(Message::ToggleCalendar);
        assert!(shell.calendar_state().is_some() && shell.taskbar().calendar_open);
        let today = shell.now.date_naive();
        let state = shell.calendar_state().unwrap().clone();
        assert_eq!(state.today, Some(chrono::Datelike::day(&today)));
        assert_eq!(state.weekday, today.format("%A").to_string());
        assert_eq!(
            state.month,
            crate::calendar::month_name(chrono::Datelike::month(&today))
        );
        assert_eq!((state.focus.as_str(), state.focusing), ("25:00", false));

        // A year on: another year is said with the month, and today is not in it.
        for _ in 0..12 {
            let _ = shell.update(Message::CalendarMonth(1));
        }
        let later = shell.calendar_state().unwrap();
        assert_eq!(later.today, None);
        assert!(later
            .month
            .ends_with(&(chrono::Datelike::year(&today) + 1).to_string()));
        // What an earlier reading of the calendars brings is not taken; the latest is.
        let found = crate::calendar::Calendars {
            names: vec!["work".to_owned()],
            events: Vec::new(),
        };
        let _ = shell.update(Message::CalendarsRead(
            shell.calendars_read + 5,
            Some(found.clone()),
        ));
        assert!(shell.calendars.names.is_empty());
        let _ = shell.update(Message::CalendarsRead(shell.calendars_read, Some(found)));
        assert_eq!(shell.calendars.names, ["work"]);

        // It opens on this month again, and one of the shell's dialogs at a time is open.
        let _ = shell.update(Message::ToggleCalendar);
        assert!(shell.calendar_state().is_none() && !shell.taskbar().calendar_open);
        let _ = shell.update(Message::ToggleCalendar);
        assert_eq!(
            shell.calendar_state().unwrap().today,
            Some(chrono::Datelike::day(&today))
        );
        let _ = shell.update(Message::ToggleLauncher);
        assert!(shell.calendar_state().is_none() && shell.launcher.is_some());
        let _ = shell.update(Message::ToggleCalendar);
        assert!(shell.calendar_state().is_some() && shell.launcher.is_none());

        // A key is the open dialog's, also when it is said to come from another surface
        // (a notification that appeared meanwhile).
        let elsewhere = window::Id::unique();
        let _ = shell.update(Message::Key(elsewhere, Key::Named(Named::ArrowRight)));
        assert_eq!(shell.calendar_state().unwrap().today, None);
        let _ = shell.update(Message::Key(elsewhere, Key::Named(Named::Escape)));
        assert!(shell.calendar_state().is_none());
        // With no dialog open, a key is nobody's.
        let _ = shell.update(Message::Key(elsewhere, Key::Named(Named::Escape)));
        assert!(shell.calendar_state().is_none() && shell.launcher.is_none());
    }

    #[test]
    fn the_status_symbols_say_what_the_system_says() {
        let mut shell = session();
        // A computer that says nothing of Wi-Fi, sound or battery has no place for them.
        let _ = shell.update(Message::StatusRead(Status::default()));
        assert!(!shell.taskbar().sections.status);

        // A laptop on its battery, connected through Wi-Fi, without a sound server.
        let laptop = Status {
            wifi: Some(true),
            volume: None,
            battery: Some((0.62, false)),
        };
        let _ = shell.update(Message::StatusRead(laptop));
        assert!(shell.taskbar().sections.status);
        assert_eq!(shell.taskbar().status, laptop);
        // It stays when the taskbar is put together again for another reason.
        let _ = shell.update(Message::Tick);
        assert_eq!(shell.taskbar().status, laptop);

        // The system is asked again every few seconds, and what it then says is shown.
        shell.status_age = 0;
        for _ in 0..STATUS_SECONDS {
            let _ = shell.update(Message::SettingsTick);
        }
        assert_eq!(shell.status_age, 0);
        let _ = shell.update(Message::StatusRead(Status::default()));
        assert!(!shell.taskbar().sections.status);
    }

    #[test]
    fn the_desktop_shows_the_home_folder_and_what_is_in_the_desktop_folder() {
        let home = std::env::temp_dir().join(format!("amity-desktop-shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Desktop/photos")).unwrap();
        std::fs::write(home.join("Desktop/notes.txt"), "x").unwrap();
        let mut shell = session();
        // The desktop is read on a thread of its own; here its readings are handed over.
        let places = crate::desktop::Places {
            home: Some(home.clone()),
            config: Some(home.join("settings")),
        };
        let read = |shell: &mut Shell, places: &crate::desktop::Places| {
            let _ = shell.update(Message::DesktopRead(crate::desktop::read(places).0));
        };
        read(&mut shell, &places);
        assert_eq!(
            shell.desktop_items(),
            [("Home", false), ("notes.txt", false), ("photos", false)]
        );

        // A press selects. What is selected stays selected when the folder is read
        // again, wherever it then stands.
        let _ = shell.update(Message::DesktopItemPressed(1));
        assert_eq!(shell.desktop_items()[1], ("notes.txt", true));
        std::fs::write(home.join("Desktop/a first.txt"), "x").unwrap();
        read(&mut shell, &places);
        assert_eq!(
            shell.desktop_items(),
            [
                ("Home", false),
                ("a first.txt", false),
                ("notes.txt", true),
                ("photos", false)
            ]
        );
        // A press beside the items takes the selection away.
        let _ = shell.update(Message::DesktopPressed);
        assert!(shell.desktop_items().iter().all(|(_, selected)| !selected));

        // A second press soon after the first opens the item, and is no first press.
        let _ = shell.update(Message::DesktopItemPressed(3));
        assert!(shell.desktop_pressed.is_some());
        let _ = shell.update(Message::DesktopItemPressed(3));
        assert!(shell.desktop_pressed.is_none());
        // A press on another item is a first press, and so is a late second one.
        let _ = shell.update(Message::DesktopItemPressed(2));
        let _ = shell.update(Message::DesktopItemPressed(3));
        assert_eq!(shell.desktop_pressed.map(|(index, _)| index), Some(3));
        let long_ago = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(2))
            .unwrap();
        shell.desktop_pressed = Some((3, long_ago));
        let _ = shell.update(Message::DesktopItemPressed(3));
        assert!(shell.desktop_pressed.is_some_and(|(_, at)| at > long_ago));

        // What could not be opened is said; what was opened is not.
        let _ = shell.update(Message::ItemOpened(
            "photos".into(),
            Some("nothing here opens it".into()),
        ));
        assert_eq!(shell.toast_titles(), ["photos could not be opened"]);
        let _ = shell.update(Message::ItemOpened("notes.txt".into(), None));
        assert_eq!(shell.toast_titles().len(), 1);

        // Without a Desktop folder the home folder stands alone; without a home
        // directory nothing does.
        std::fs::remove_dir_all(home.join("Desktop")).unwrap();
        read(&mut shell, &places);
        assert_eq!(shell.desktop_items(), [("Home", false)]);
        read(&mut shell, &crate::desktop::Places::default());
        assert!(shell.desktop_items().is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_focus_timer_keeps_notifications_back_until_it_ends() {
        let mut shell = session();
        let _ = shell.update(Message::ToggleCalendar);
        let _ = shell.update(Message::FocusToggle);
        assert!(shell.calendar_state().unwrap().focusing);

        // While it runs, what the shell has to say is kept back: two answers of Amity's.
        let answer = |shell: &mut Shell, number: u32| {
            let answered = Asked {
                request: amityd::Request::new(format!("request {number}")),
                result: Ok(amityd::Reply {
                    source: amityd::Source::StandIn,
                    text: format!("answer {number}"),
                    proposals: Vec::new(),
                }),
            };
            let _ = shell.update(Message::WaitingSent(Some(answered)));
        };
        answer(&mut shell, 1);
        answer(&mut shell, 2);
        assert!(shell.toast_titles().is_empty());
        assert_eq!(shell.kept_back(), 2);
        // What answers something the user has just done is shown at once all the same.
        let _ = shell.say_not_started("A terminal", "none is installed".to_owned());
        assert_eq!(shell.toast_titles(), ["A terminal could not be started"]);
        assert_eq!(shell.kept_back(), 2);
        shell.toasts.clear();
        // It counts down by the second, also while the calendar is closed.
        let _ = shell.update(Message::ToggleCalendar);
        shell.focus_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(90));
        let _ = shell.second();
        assert!(shell.focus_until.is_some());
        let _ = shell.update(Message::ToggleCalendar);
        let left = shell.calendar_state().unwrap().focus.clone();
        assert!(left == "01:30" || left == "01:29", "{left}");
        // The second changes the timer and nothing else of the open calendar.
        let before = shell.calendar_state().unwrap().clone();
        shell.focus_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
        let _ = shell.second();
        let after = shell.calendar_state().unwrap().clone();
        assert!(
            after.focus == "00:30" || after.focus == "00:29",
            "{}",
            after.focus
        );
        assert_eq!(
            CalendarState {
                focus: before.focus.clone(),
                ..after
            },
            before
        );

        // Of the answers that come while it runs no more are kept than are ever offered.
        for number in 3..8 {
            answer(&mut shell, number);
        }
        assert_eq!(shell.kept_back(), ANSWERS_SHOWN);
        let kept: Vec<u32> = shell.kept_back.iter().map(|toast| toast.id).collect();
        assert!(shell.answers.iter().all(|(id, _)| kept.contains(id)));
        let details: Vec<String> = shell.kept_back.iter().map(|toast| toast.detail.clone()).collect();
        assert_eq!(details, ["request 5", "request 6", "request 7"]);

        // Its time is over: it says so, and shows what it kept back, the newest first.
        shell.focus_until = Some(std::time::Instant::now());
        let _ = shell.second();
        assert!(shell.focus_until.is_none());
        assert_eq!(
            shell.toast_titles(),
            [
                "Focus time is over",
                "Amity answered",
                "Amity answered",
                "Amity answered"
            ]
        );
        assert_eq!(shell.toasts[1].detail, "request 7");
        assert_eq!(shell.kept_back(), 0);
        let state = shell.calendar_state().unwrap();
        assert_eq!((state.focus.as_str(), state.focusing), ("25:00", false));

        // Stopped by hand, it says nothing itself, and shows what it kept back.
        shell.toasts.clear();
        shell.answers.clear();
        let _ = shell.update(Message::FocusToggle);
        answer(&mut shell, 9);
        assert!(shell.toast_titles().is_empty());
        let _ = shell.update(Message::FocusToggle);
        assert!(shell.focus_until.is_none());
        assert_eq!(shell.toast_titles(), ["Amity answered"]);
    }
}
