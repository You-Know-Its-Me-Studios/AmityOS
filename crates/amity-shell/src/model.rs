//! What the shell shows, independent of where the data comes from.
//!
//! The views draw these values. They are filled from the system and from nothing else:
//! windows from the compositor, the clock, the user's files and settings. A part whose
//! system code is not written yet stays empty and is not drawn.

use std::path::PathBuf;

use amity_ui::icon::Art;

/// The picture of an application or a desktop item.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    /// One of AmityOS's own drawings.
    Art(Art),
    /// An image file of the installed icon theme (PNG or SVG).
    File(PathBuf),
    /// Initials on a tile, when no icon was found.
    Initials(String),
}

/// The mark under a taskbar button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Pinned, not running. Nothing can be pinned yet, so no button has it.
    #[allow(dead_code)]
    None,
    Running,
    /// The focused window's application.
    Active,
}

/// What pressing a taskbar button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    /// Focus, restore or minimize this window.
    Window(u64),
    /// Start the application with this desktop file id: a pinned application that is
    /// not running. Nothing can be pinned yet, so no button has it.
    #[allow(dead_code)]
    Launch(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppButton {
    pub name: String,
    pub picture: Picture,
    pub mark: Mark,
    pub press: Press,
}

/// The states of the Amity agent: the four of the design sheet ("Amity agent states"),
/// and what stands in their place while Amity itself is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentKind {
    Ready,
    /// At work, and waiting for the user: Amity's stand-in is never either, so nothing
    /// says them yet.
    #[allow(dead_code)]
    Working,
    #[allow(dead_code)]
    Waiting,
    Stopped,
    /// Amity Cloud does not exist yet: its stand-in answers (decision 0006).
    StandIn,
    /// Amity cannot be reached (design screenshot 15).
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub kind: AgentKind,
    /// The words after "amity · ", for example "cloud" or "waiting on you".
    pub detail: String,
}

/// The status icons at the right of the taskbar. `None` hides one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    /// Wi-Fi: connected or not.
    pub wifi: Option<bool>,
    /// Output volume from 0 to 1; `Some(0.0)` is muted.
    pub volume: Option<f32>,
    /// Battery charge from 0 to 1 and whether it is charging.
    pub battery: Option<(f32, bool)>,
}

/// Which parts of the taskbar are shown. Screenshot 01 shows all of them; that is the
/// product's taskbar. The other forms exist for the verification of the other screenshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sections {
    pub apps: bool,
    pub prompt: bool,
    pub key_caps: bool,
    pub agent: bool,
    pub status: bool,
    pub workspace: bool,
}

impl Sections {
    pub const FULL: Sections = Sections {
        apps: true,
        prompt: true,
        key_caps: true,
        agent: true,
        status: true,
        workspace: true,
    };
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taskbar {
    pub sections: Sections,
    pub apps: Vec<AppButton>,
    pub agent: Agent,
    pub status: Status,
    pub workspace: String,
    /// "23:09"
    pub time: String,
    /// "Fri 20 Nov"
    pub date: String,
    /// Factor on the size of application icons (Settings > Appearance, "Icon size").
    pub icon_scale: f32,
    /// Amity cannot be reached: the prompt says so instead of asking for a request.
    pub offline: bool,
    /// The calendar above the clock is open: the clock is drawn as pressed.
    pub calendar_open: bool,
    /// The Wi-Fi picker is open: the Wi-Fi symbol's button is drawn as pressed.
    pub wifi_open: bool,
    /// The control centre is open: the button of the sound and the battery is drawn as
    /// pressed.
    pub control_open: bool,
}

/// The shortcut sheet (design screenshot 27) while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetState {
    /// What is typed in its search field.
    pub query: String,
    /// The cards with all their rows, as the settings have the keys.
    pub groups: Vec<amity_config::shortcuts::SheetGroup>,
    /// The cards and rows that match the search: what is shown.
    pub shown: Vec<amity_config::shortcuts::SheetGroup>,
}

impl SheetState {
    /// The sheet for the keys as they are stored, with nothing searched.
    pub fn of(shortcuts: &amity_config::shortcuts::Shortcuts) -> SheetState {
        let groups = amity_config::shortcuts::sheet(shortcuts);
        SheetState {
            query: String::new(),
            shown: groups.clone(),
            groups,
        }
    }

    /// Searches the sheet: `query` is what the field holds now.
    pub fn search(&mut self, query: String) {
        self.shown = amity_config::shortcuts::search(self.groups.clone(), &query);
        self.query = query;
    }
}

/// The calendar above the clock (design screenshot 25), while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarState {
    /// Today: "Friday" and "20 November 2026".
    pub weekday: String,
    pub date: String,
    /// The month that is shown: "November", with its year where that is not this year.
    pub month: String,
    /// Its days in weeks that begin on Monday.
    pub weeks: [[Option<u32>; 7]; 6],
    /// Today's day, if it is in the month that is shown.
    pub today: Option<u32>,
    /// The days of the month that have an event.
    pub marked: std::collections::BTreeSet<u32>,
    /// Today's events and the next ones.
    pub events: Vec<crate::calendar::Listed>,
    /// The clocks of other places: the city and its time, "--:--" where the system does
    /// not know the place.
    pub clocks: Vec<(String, String)>,
    /// What is left of the focus timer, or its whole length while it does not run:
    /// "25:00".
    pub focus: String,
    pub focusing: bool,
}

impl CalendarState {
    /// How long the focus timer runs.
    pub const FOCUS: std::time::Duration = std::time::Duration::from_secs(25 * 60);

    /// The calendar at `now` (the user's own clock; `moment` is the same in seconds
    /// since 1970, which a clock's time alone does not say in the hour it has twice) for
    /// the month `shown`, with the user's calendars and the places whose clocks are
    /// shown. `left` is what is left of the focus timer while it runs.
    pub fn of(
        now: chrono::NaiveDateTime,
        moment: i64,
        shown: (i32, u32),
        calendars: &crate::calendar::Calendars,
        places: &[amity_config::Place],
        clocks: &dyn crate::calendar::Clocks,
        left: Option<std::time::Duration>,
    ) -> CalendarState {
        use chrono::Datelike;
        let today = now.date();
        let (year, month) = shown;
        let name = crate::calendar::month_name(month);
        CalendarState {
            weekday: today.format("%A").to_string(),
            date: today.format("%-d %B %Y").to_string(),
            month: if year == today.year() {
                name.to_owned()
            } else {
                format!("{name} {year}")
            },
            weeks: crate::calendar::month_grid(year, month),
            today: ((year, month) == (today.year(), today.month())).then_some(today.day()),
            marked: crate::calendar::marked_days(calendars, year, month, clocks),
            events: crate::calendar::listed(calendars, now, clocks),
            clocks: places
                .iter()
                .filter(|place| !place.city.trim().is_empty())
                .take(amity_config::WorldClocks::SHOWN)
                .map(|place| {
                    let city: String = place.city.trim().chars().take(24).collect();
                    let time = crate::calendar::time_at(&place.zone, moment, clocks);
                    (city, time.unwrap_or_else(|| "--:--".to_owned()))
                })
                .collect(),
            focus: crate::calendar::countdown(left.unwrap_or(Self::FOCUS)),
            focusing: left.is_some(),
        }
    }

    /// The focus timer a moment later: `left` is what is left of it while it runs.
    /// Nothing else of the calendar changes by the second.
    pub fn count(&mut self, left: Option<std::time::Duration>) {
        self.focus = crate::calendar::countdown(left.unwrap_or(Self::FOCUS));
        self.focusing = left.is_some();
    }
}

/// The control centre (design screenshot 09) while it is open: what was read of the
/// computer for it. The taskbar's status, Amity's link, the focus timer and the
/// notifications are the shell's own and are not copied here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlCentre {
    /// The computer's Wi-Fi as NetworkManager has it; `None` until it was read.
    pub wifi: Option<amity_net::Wifi>,
    /// Bluetooth: `None` until read, `Some(None)` when the computer has none, else
    /// whether it is on.
    pub bluetooth: Option<Option<bool>>,
    pub backlight: Option<crate::machine::Backlight>,
    pub cpu: Option<f32>,
    pub memory: Option<f32>,
    pub battery: Option<crate::machine::Battery>,
    /// What is under way, and what went wrong last.
    pub busy: Option<String>,
    pub problem: Option<String>,
}

/// The Wi-Fi picker above its taskbar button (design screenshot 24), while it is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WifiPicker {
    /// The computer's Wi-Fi as NetworkManager last had it; `None` until it was read.
    pub wifi: Option<amity_net::Wifi>,
    /// The network that is opened for its password, by its name.
    pub chosen: Option<String>,
    pub password: String,
    /// The password is shown as it is typed.
    pub shown: bool,
    /// A network that does not say its name is being named ("Join other network…"):
    /// the name typed so far. Its password is `password`.
    pub naming: Option<String>,
    /// What is under way, in the picker's words: "Connecting to Office Guest…".
    pub busy: Option<String>,
    /// Why the last thing that was asked for did not happen.
    pub problem: Option<String>,
    /// Whether Amity Cloud itself answers (never yet: its stand-in does), which the
    /// line of the connected network then says.
    pub cloud: bool,
    /// The left edge of the taskbar button the picker opens above, in the screen.
    pub button: f32,
    /// Readings in a row in which the opened network was not listed: it is closed after
    /// three, so that one scan that missed it does not throw away what was typed.
    pub missing: u8,
    /// Readings in a row that failed: the last good one is shown until the third.
    pub failures: u8,
    /// The network a request under way joins.
    pub joining: Option<String>,
}

impl WifiPicker {
    /// How many networks the list shows without scrolling.
    pub const ROWS: usize = 6;
}

/// The dialog that says Amity cannot be reached (design screenshot 15), while it is
/// open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfflineDialog {
    /// Why, and since when: "No internet connection · last connected 23:02".
    pub detail: String,
    /// The requests that wait for Amity, the oldest first.
    pub waiting: Vec<String>,
    /// Whether the waiting requests are listed ("View").
    pub listed: bool,
    /// Amity is being asked again ("Try again").
    pub trying: bool,
}

impl OfflineDialog {
    /// How many waiting requests the list shows at most.
    pub const LISTED: usize = 5;
}

/// How the wallpaper is veiled, by what stands on the desktop. The later ones veil it
/// more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dim {
    #[default]
    None,
    /// A dialog of the shell stands on the desktop (design screenshot 15).
    Dialog,
    /// The dialog that says an application quit unexpectedly (design screenshot 23).
    Crash,
    /// An application window is open.
    Window,
}

/// An item on the desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopItem {
    pub name: String,
    pub picture: Picture,
    pub selected: bool,
    /// What it opens.
    pub path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    /// Applications' notifications: something done (`*.complete`), something urgent.
    Success,
    Warning,
    Failure,
    Information,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    pub label: String,
    /// Sent back to the application that posted the notification.
    pub key: String,
}

/// A notification shown at the top right of the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u32,
    pub kind: ToastKind,
    pub title: String,
    /// Shown in the code face under the title.
    pub detail: String,
    /// "2 min ago"
    pub age: String,
    /// The first action is the primary one.
    pub actions: Vec<ToastAction>,
    /// The application that sent it and the number its service gave it; `None` for the
    /// shell's own.
    pub source: Option<(String, u32)>,
    /// When it came, for the notification centre's "2m".
    pub at: Option<std::time::SystemTime>,
    /// Whether it stays after one of its actions was pressed (an application's own
    /// asking).
    pub resident: bool,
    /// Until when it stays at the top right; `None` until it is taken away. It stays in
    /// the notification centre either way.
    pub until: Option<std::time::Instant>,
}

/// The dialog that says an application quit unexpectedly (design screenshot 23).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrashDialog {
    /// The application's name, and its desktop file's id when it is installed.
    pub name: String,
    pub entry: Option<String>,
    /// How its service ended.
    pub ended: Option<crate::crash::Ended>,
    /// The words under the title.
    pub body: String,
    /// What Amity says about it.
    pub amity_title: String,
    pub amity_text: String,
    /// "Technical details": open, and its lines (a label, a value, a place).
    pub details_open: bool,
    pub lines: Vec<(String, String, String)>,
    /// Whether the report has what the application had open (its command line).
    pub include: bool,
    /// What became of the report, once it was asked for.
    pub sent: Option<String>,
    /// Whether it can be started again (it is installed).
    pub reopen: bool,
    /// The crash report, once systemd-coredump has it.
    pub report: Option<crate::crash::Report>,
    /// How long it had been running, when the shell started it.
    pub uptime: Option<std::time::Duration>,
}

/// What the power dialog can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerChoice {
    ShutDown,
    Restart,
    Sleep,
    SignOut,
}

impl PowerChoice {
    /// In the order of the dialog's tiles.
    pub const ALL: [PowerChoice; 4] = [
        PowerChoice::ShutDown,
        PowerChoice::Restart,
        PowerChoice::Sleep,
        PowerChoice::SignOut,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PowerChoice::ShutDown => "Shut down",
            PowerChoice::Restart => "Restart",
            PowerChoice::Sleep => "Sleep",
            PowerChoice::SignOut => "Sign out",
        }
    }
}

/// An application with unsaved work, as the power dialog names it.
#[derive(Clone, Debug, PartialEq)]
pub struct UnsavedApp {
    pub app: String,
    pub picture: Picture,
    /// The file that has changes, or the reason the application gave.
    pub file: String,
    /// Whether the application can be asked to save it (AmityOS's own applications).
    pub saveable: bool,
    /// What the shell knows it by.
    pub key: String,
}

/// The power dialog (design screenshot 14).
#[derive(Clone, Debug, PartialEq)]
pub struct PowerDialog {
    pub choice: PowerChoice,
    /// The name people know the user by.
    pub user: String,
    /// "09:12": when the session started.
    pub since: String,
    pub unsaved: Vec<UnsavedApp>,
    /// Tasks Amity is running, which pause with the session.
    pub amity_tasks: usize,
    /// Why the last choice could not be carried out.
    pub error: Option<String>,
}

/// The kinds of workspace the launcher offers to start (design screenshot 02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceKind {
    Web,
    Game,
    Mobile,
    Design,
}

impl WorkspaceKind {
    /// In the order of the launcher's cards.
    pub const ALL: [WorkspaceKind; 4] = [
        WorkspaceKind::Web,
        WorkspaceKind::Game,
        WorkspaceKind::Mobile,
        WorkspaceKind::Design,
    ];

    pub fn title(self) -> &'static str {
        match self {
            WorkspaceKind::Web => "Web app",
            WorkspaceKind::Game => "Game dev",
            WorkspaceKind::Mobile => "Mobile app",
            WorkspaceKind::Design => "Design",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            WorkspaceKind::Web => "Next.js · Tailwind · Postgres",
            WorkspaceKind::Game => "Godot · Unity · asset pipeline",
            WorkspaceKind::Mobile => "React Native · Swift · Kotlin",
            WorkspaceKind::Design => "UI kits · brand · prototypes",
        }
    }
}

/// A project of the user, as the launcher lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    pub path: PathBuf,
    /// Where it is, as shown: "~/projects/amity-web".
    pub location: String,
    pub kind: Option<WorkspaceKind>,
    /// When it was last used, as shown: "2m", "Yesterday".
    pub when: String,
}

/// What answers when Amity is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmityLink {
    Cloud,
    /// Amity Cloud does not exist yet: its stand-in answers.
    StandIn,
    Offline,
    SignedOut,
}

impl AmityLink {
    /// What a provider's status says about the link.
    pub fn of(status: &amityd::Status) -> AmityLink {
        match (status.link, status.source) {
            (amityd::Link::Offline, _) => AmityLink::Offline,
            (amityd::Link::SignedOut, _) => AmityLink::SignedOut,
            (amityd::Link::Connected, amityd::Source::StandIn) => AmityLink::StandIn,
            (amityd::Link::Connected, amityd::Source::Cloud) => AmityLink::Cloud,
        }
    }

    /// Whether a request would be answered.
    pub fn answers(self) -> bool {
        matches!(self, AmityLink::Cloud | AmityLink::StandIn)
    }

    /// How the taskbar shows it: the agent's state and the words after "amity ·".
    pub fn agent(self) -> Agent {
        let (kind, detail) = match self {
            AmityLink::Cloud => (AgentKind::Ready, "cloud"),
            AmityLink::StandIn => (AgentKind::StandIn, "stand-in"),
            AmityLink::Offline => (AgentKind::Offline, "offline"),
            AmityLink::SignedOut => (AgentKind::Stopped, "signed out"),
        };
        Agent {
            kind,
            detail: detail.to_owned(),
        }
    }
}

/// What the launcher's field is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherMode {
    /// A request to Amity.
    Amity,
    /// Finding applications and files.
    Search,
    /// The address of a repository to clone.
    Clone,
}

/// What came back from Amity or from an action, shown in the launcher.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub failed: bool,
}

/// One of the launcher's actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherAction {
    RunLastBuild,
    OpenTerminal,
    CloneRepository,
}

/// A file found by the launcher's search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    pub name: String,
    pub path: PathBuf,
    /// Its folder, as shown: "~/Documents".
    pub location: String,
}

/// The launcher (design screenshot 02) while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct LauncherState {
    pub mode: LauncherMode,
    /// The kind of workspace chosen for the request, if any.
    pub workspace: Option<WorkspaceKind>,
    /// The most recently used projects.
    pub projects: Vec<Project>,
    /// The highlighted project: the one the actions are about.
    pub project: usize,
    pub link: AmityLink,
    /// Where new projects go, as shown ("~/projects") and as a path.
    pub folder: String,
    pub folder_path: PathBuf,
    /// The kinds of application Amity can use that are installed.
    pub tools: Vec<&'static str>,
    /// Whether Amity runs commands by itself (Settings > Amity).
    pub commands: amity_config::Allowance,
    pub notice: Option<Notice>,
    /// A request or an action is under way.
    pub busy: bool,
    /// There is a last build to run again. Builds are not remembered yet: there never
    /// is one, and the row that runs it cannot be pressed.
    pub has_build: bool,
    /// Files that match the search, and the number of the search they belong to.
    pub files: Vec<FoundFile>,
    pub search: u64,
}

impl Default for LauncherState {
    fn default() -> Self {
        LauncherState {
            mode: LauncherMode::Amity,
            workspace: None,
            projects: Vec::new(),
            project: 0,
            link: AmityLink::StandIn,
            folder: "~".to_owned(),
            folder_path: PathBuf::new(),
            tools: Vec::new(),
            commands: amity_config::Allowance::Ask,
            notice: None,
            busy: false,
            has_build: false,
            files: Vec::new(),
            search: 0,
        }
    }
}
