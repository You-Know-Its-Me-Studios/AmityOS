//! User settings shared by the AmityOS components.
//!
//! Each group of settings is one JSON file in `$XDG_CONFIG_HOME/amityos/` (normally
//! `~/.config/amityos/`). Settings writes a file; the shell, the compositor and the
//! applications read it and look at its modification time to notice a change. There is
//! no daemon in between: a setting keeps working when any one component is down.
//!
//! A missing or unreadable file means the defaults. A file is replaced in one step, so
//! a reader never sees half of it. Unknown fields are ignored and missing ones take
//! their default, so an older and a newer component can share a file.

pub mod displays;
pub mod shortcuts;

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Overrides the settings directory (tests, the design verification).
pub const DIR_ENV: &str = "AMITY_CONFIG_DIR";

/// The directory that holds the settings files.
pub fn dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(DIR_ENV).filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("amityos")
}

/// A group of settings with its own file.
pub trait Settings: Serialize + DeserializeOwned + Default {
    /// File name without extension.
    const NAME: &'static str;

    fn path() -> PathBuf {
        dir().join(format!("{}.json", Self::NAME))
    }

    /// The stored settings, or the defaults when there are none or they cannot be read.
    fn load() -> Self {
        load_from(&Self::path())
    }

    /// The stored settings as they are: `None` when there are none, an error when they
    /// are there but cannot be read. For readers that must not take a broken file for
    /// the defaults.
    fn read() -> io::Result<Option<Self>> {
        read_from(&Self::path())
    }

    /// The stored settings for a component that is going to write them. A file that is
    /// there but cannot be read is not taken for the defaults and then written over: it
    /// is moved aside first (`NAME.json.bad`, in place of an older one), and where it is
    /// now is returned with the defaults.
    fn load_for_writing() -> (Self, Option<PathBuf>) {
        load_for_writing_from(&Self::path())
    }

    /// Stores the settings, replacing the file in one step.
    fn save(&self) -> io::Result<()> {
        save_to(&Self::path(), self)
    }

    /// When the file last changed; `None` when it does not exist. Readers compare this
    /// with what they saw last.
    fn stamp() -> Option<SystemTime> {
        fs::metadata(Self::path())
            .and_then(|metadata| metadata.modified())
            .ok()
    }
}

pub fn load_from<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            eprintln!(
                "amity-config: {} is not valid, using defaults: {error}",
                path.display()
            );
            T::default()
        }),
        Err(_) => T::default(),
    }
}

pub fn read_from<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// See [`Settings::load_for_writing`].
pub fn load_for_writing_from<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<PathBuf>) {
    match read_from(path) {
        Ok(stored) => (stored.unwrap_or_default(), None),
        Err(error) => {
            let aside = path.with_extension("json.bad");
            eprintln!(
                "amity-config: {} is not valid ({error}); kept as {}",
                path.display(),
                aside.display()
            );
            let moved = fs::rename(path, &aside).is_ok();
            (T::default(), moved.then_some(aside))
        }
    }
}

pub fn save_to<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut text = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    text.push(b'\n');
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path)
}

/// What the desktop shows behind everything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Wallpaper {
    /// The AmityOS wallpaper.
    #[default]
    Default,
    /// One colour, as `#RRGGBB`.
    Solid { color: String },
    /// An image file.
    Image { path: PathBuf },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarPosition {
    #[default]
    Bottom,
    Top,
}

impl TaskbarPosition {
    pub const ALL: [TaskbarPosition; 2] = [TaskbarPosition::Bottom, TaskbarPosition::Top];
}

impl std::fmt::Display for TaskbarPosition {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            TaskbarPosition::Bottom => "Bottom",
            TaskbarPosition::Top => "Top",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IconSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl IconSize {
    pub const ALL: [IconSize; 3] = [IconSize::Small, IconSize::Medium, IconSize::Large];

    pub fn name(self) -> &'static str {
        match self {
            IconSize::Small => "Small",
            IconSize::Medium => "Medium",
            IconSize::Large => "Large",
        }
    }

    /// Factor on the size of desktop and taskbar icons.
    pub fn factor(self) -> f32 {
        match self {
            IconSize::Small => 0.85,
            IconSize::Medium => 1.0,
            IconSize::Large => 1.2,
        }
    }
}

/// Settings > Appearance (design screenshot 28).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub wallpaper: Wallpaper,
    /// Image files the user added to the wallpaper choices.
    pub added_wallpapers: Vec<PathBuf>,
    /// "violet", "blue", "cyan" or "magenta".
    pub accent: String,
    pub taskbar_position: TaskbarPosition,
    /// The taskbar slides away while a window is maximized.
    pub taskbar_auto_hide: bool,
    /// The prompt in the middle of the taskbar.
    pub show_prompt: bool,
    /// How much of what is behind glass shows through, in percent (0 to 80). The glass
    /// tint's opacity is 100 minus this.
    pub glass_transparency: u8,
    pub icon_size: IconSize,
}

impl Appearance {
    /// The design's glass is 74 % opaque.
    pub const DEFAULT_TRANSPARENCY: u8 = 26;
    pub const MAX_TRANSPARENCY: u8 = 80;

    /// Opacity of the glass tint in percent.
    pub fn glass_opacity(&self) -> u8 {
        100 - self.glass_transparency.min(Self::MAX_TRANSPARENCY)
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            wallpaper: Wallpaper::Default,
            added_wallpapers: Vec::new(),
            accent: "violet".to_owned(),
            taskbar_position: TaskbarPosition::Bottom,
            taskbar_auto_hide: false,
            show_prompt: true,
            glass_transparency: Self::DEFAULT_TRANSPARENCY,
            icon_size: IconSize::Medium,
        }
    }
}

impl Settings for Appearance {
    const NAME: &'static str = "appearance";
}

/// How far Amity may go with one kind of action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allowance {
    Allowed,
    #[default]
    Ask,
    Never,
}

impl Allowance {
    pub const ALL: [Allowance; 3] = [Allowance::Allowed, Allowance::Ask, Allowance::Never];
}

impl std::fmt::Display for Allowance {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Allowance::Allowed => "Allowed",
            Allowance::Ask => "Ask",
            Allowance::Never => "Never",
        })
    }
}

/// Settings > Amity (design screenshot 07): what Amity may do without asking, and what
/// it may remember and see. The defaults are the values the design shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Amity {
    /// Reading and editing files inside the active workspace folder.
    pub files: Allowance,
    /// Running terminal commands.
    pub commands: Allowance,
    /// Installing packages.
    pub packages: Allowance,
    /// Opening, arranging and closing windows.
    pub control_windows: bool,
    pub remember_context: bool,
    pub clipboard_and_screen: bool,
    /// Settings > Privacy & permissions (design screenshot 34): how many days Amity Cloud
    /// keeps conversations (0: until they are deleted), and whether it may use them to
    /// improve Amity.
    pub history_days: u32,
    pub improve_amity: bool,
    /// Programs whose commands Amity may run without asking ("Always for git", design
    /// screenshot 03), when commands are otherwise asked about.
    pub allowed_programs: Vec<String>,
}

impl Amity {
    /// The lengths of history offered, in days; 0 keeps it until it is deleted.
    pub const HISTORY_DAYS: [u32; 5] = [7, 30, 90, 365, 0];
}

impl Default for Amity {
    fn default() -> Self {
        Amity {
            files: Allowance::Allowed,
            commands: Allowance::Ask,
            packages: Allowance::Ask,
            control_windows: true,
            remember_context: true,
            clipboard_and_screen: false,
            history_days: 30,
            improve_amity: false,
            allowed_programs: Vec::new(),
        }
    }
}

impl Settings for Amity {
    const NAME: &'static str = "amity";
}

/// Diagnostics (Phase 8): what the user lets AmityOS keep to send about problems. Both
/// are off until the user turns them on (the first-run setup, Settings > Privacy &
/// permissions). AmityOS has no service that receives reports yet: what is to be sent is
/// kept in `~/.local/state/amityos/crash-reports`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diagnostics {
    /// A report of every application that quits unexpectedly is kept to be sent, without
    /// asking each time.
    pub crash_reports: bool,
}

impl Settings for Diagnostics {
    const NAME: &'static str = "diagnostics";
}

/// Settings > Desktops & workspaces (design screenshot 29): how workspaces behave. The
/// workspaces themselves are the Spaces' catalogue (`amity-spaces`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspaces {
    /// How the screen moves between workspaces: "slide", "fade" or "none".
    pub animation: String,
    /// Each workspace's windows come back after a restart.
    pub restore_windows: bool,
    /// Amity uses only the notes of the workspace it is asked in.
    pub separate_memory: bool,
}

impl Default for Workspaces {
    fn default() -> Self {
        Workspaces {
            animation: "slide".to_owned(),
            restore_windows: true,
            separate_memory: true,
        }
    }
}

impl Settings for Workspaces {
    const NAME: &'static str = "workspaces";
}

impl Workspaces {
    pub const ANIMATIONS: [&'static str; 3] = ["slide", "fade", "none"];
}

/// Settings > Updates (design screenshot 37): when AmityOS updates itself, and what it
/// installed. The updates themselves are systemd-sysupdate's (decision 0009); the shell
/// installs scheduled and automatic ones (`updatectl update`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Installs a new version at night, when the computer is on.
    pub auto_install: bool,
    /// "stable", "beta", "nightly".
    pub channel: String,
    /// When updates were last looked for (seconds since 1970), and the newest version
    /// that was found then.
    pub checked: Option<u64>,
    pub available: Option<String>,
    /// When an update is to be installed (seconds since 1970): "Schedule for tonight".
    pub scheduled: Option<u64>,
    /// A version that was installed and starts with the next restart.
    pub pending_restart: Option<String>,
    /// What was installed, the newest first.
    pub history: Vec<Installed>,
}

/// An update that was installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    /// Seconds since 1970.
    pub time: u64,
    pub ok: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Updates {
            auto_install: true,
            channel: "stable".to_owned(),
            checked: None,
            available: None,
            scheduled: None,
            pending_restart: None,
            history: Vec::new(),
        }
    }
}

impl Settings for Updates {
    const NAME: &'static str = "updates";
}

impl Updates {
    pub const CHANNELS: [&'static str; 3] = ["stable", "beta", "nightly"];
    /// At most this many installed updates are remembered.
    pub const HISTORY: usize = 20;

    /// Remembers an installed update.
    pub fn record(&mut self, version: &str, time: u64, ok: bool) {
        self.history.insert(
            0,
            Installed {
                version: version.to_owned(),
                time,
                ok,
            },
        );
        self.history.truncate(Self::HISTORY);
        if ok {
            self.pending_restart = Some(version.to_owned());
            self.available = None;
        }
    }
}

/// The capture tool (design screenshot 26): where captures are saved and how long it waits
/// before it takes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screenshots {
    /// The folder, as the user sees it: `~/Pictures`, or an absolute path.
    pub folder: String,
    /// Seconds before a capture: one of [`Screenshots::TIMERS`].
    pub timer: u8,
}

impl Default for Screenshots {
    fn default() -> Self {
        Screenshots {
            folder: "~/Pictures".to_owned(),
            timer: 0,
        }
    }
}

impl Settings for Screenshots {
    const NAME: &'static str = "screenshots";
}

impl Screenshots {
    pub const TIMERS: [u8; 4] = [0, 3, 5, 10];
    /// The folders offered, in the home folder.
    pub const FOLDERS: [&'static str; 4] = ["~/Pictures", "~/Desktop", "~/Documents", "~/Videos"];

    /// The timer after `timer` in [`Screenshots::TIMERS`], around at the end.
    pub fn next_timer(timer: u8) -> u8 {
        let at = Self::TIMERS.iter().position(|value| *value == timer).unwrap_or(0);
        Self::TIMERS[(at + 1) % Self::TIMERS.len()]
    }

    /// The folder as a path, `~` being `home`.
    pub fn folder_in(&self, home: &Path) -> PathBuf {
        match self.folder.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None if self.folder == "~" => home.to_path_buf(),
            None if Path::new(&self.folder).is_absolute() => PathBuf::from(&self.folder),
            None => home.join("Pictures"),
        }
    }
}

/// Settings > Sound (design screenshot 32): the alert sound and Amity's voice. The
/// devices and volumes are the sound server's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// The name of a sound of the freedesktop.org sound theme ("bell"), or
    /// [`Sound::NO_ALERT`].
    pub alert_sound: String,
    /// Amity reads short replies aloud (Amity has no voice yet: kept for when it has).
    pub amity_voice: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Sound {
            alert_sound: "bell".to_owned(),
            amity_voice: false,
        }
    }
}

impl Settings for Sound {
    const NAME: &'static str = "sound";
}

impl Sound {
    pub const NO_ALERT: &'static str = "none";

    /// The file of the alert sound: in the sound theme's folders of the system's data
    /// folders; `None` for no alert, or when the theme does not have it.
    pub fn alert_file(&self) -> Option<PathBuf> {
        let name = self.alert_sound.trim();
        if name == Self::NO_ALERT || name.is_empty() || name.contains('/') {
            return None;
        }
        let data = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
        data.split(':')
            .filter(|dir| Path::new(dir).is_absolute())
            .flat_map(|dir| {
                ["oga", "ogg", "wav"].map(|extension| {
                    Path::new(dir).join(format!("sounds/freedesktop/stereo/{name}.{extension}"))
                })
            })
            .find(|file| file.is_file())
    }
}

/// The applications pinned to the taskbar (design screenshots 01 and 20), by their
/// desktop file's id ("org.gnome.TextEditor"), in the order they stand. Until the user
/// pins or unpins one, the system's own are pinned ([`Pinned::current`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pinned {
    pub apps: Vec<String>,
}

impl Settings for Pinned {
    const NAME: &'static str = "pinned";
}

impl Pinned {
    /// At most this many: the taskbar has room for no more beside the prompt.
    pub const MOST: usize = 12;

    /// The system's pins, for a user who has not chosen any: `amityos/pinned.json` in the
    /// system's data folders (`$XDG_DATA_DIRS`), the first found; none without it.
    pub fn system() -> Pinned {
        let folders = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|folders| !folders.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
        Self::system_in(&folders)
    }

    /// [`Pinned::system`] from the data folders named (separated by ":").
    pub fn system_in(folders: &str) -> Pinned {
        folders
            .split(':')
            .filter(|folder| !folder.is_empty())
            .find_map(|folder| {
                read_from::<Pinned>(&Path::new(folder).join("amityos/pinned.json"))
                    .ok()
                    .flatten()
            })
            .map(|mut pinned| {
                pinned.apps.truncate(Self::MOST);
                pinned
            })
            .unwrap_or_default()
    }

    /// The user's pins, or the system's while the user has none stored.
    pub fn current() -> Pinned {
        match Self::read() {
            Ok(Some(pinned)) => pinned,
            Ok(None) => Self::system(),
            Err(_) => Pinned::default(),
        }
    }

    /// The pins to change and store: the user's, or the system's while the user has none
    /// stored (see [`Settings::load_for_writing`] for a file that cannot be read).
    pub fn for_writing() -> (Pinned, Option<PathBuf>) {
        if Self::path().exists() {
            Self::load_for_writing()
        } else {
            (Self::system(), None)
        }
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.apps.iter().any(|app| app == id)
    }

    /// Pins an application at the end, or takes it off: whether it is pinned now.
    pub fn toggle(&mut self, id: &str) -> bool {
        if self.is_pinned(id) {
            self.apps.retain(|app| app != id);
            false
        } else if self.apps.len() < Self::MOST && !id.is_empty() {
            self.apps.push(id.to_owned());
            true
        } else {
            false
        }
    }
}

/// Settings > Developer (design screenshot 36).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Developer {
    pub developer_mode: bool,
    /// The shell terminals start; `None` for the shell of the user's account.
    pub shell: Option<PathBuf>,
}

impl Default for Developer {
    fn default() -> Self {
        Developer {
            developer_mode: true,
            shell: None,
        }
    }
}

impl Settings for Developer {
    const NAME: &'static str = "developer";
}

/// Settings > Keyboard & shortcuts (design screenshot 33): the keyboard itself. The keys
/// of the shortcuts are [`shortcuts::Shortcuts`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyboard {
    /// The xkb layout: `us`, `de`.
    pub layout: String,
    /// The variant of the layout, where it is not the usual one: `dvorak`.
    pub variant: Option<String>,
    /// How often a held key repeats, per second.
    pub repeat_rate: u32,
    /// How long a key is held before it repeats, in milliseconds.
    pub repeat_delay: u32,
}

impl Default for Keyboard {
    fn default() -> Self {
        // The sliders stand where screenshot 33 has them: at 70 % and 35 %.
        Keyboard {
            layout: Self::COMMON_LAYOUT.to_owned(),
            variant: None,
            repeat_rate: 30,
            repeat_delay: 375,
        }
    }
}

impl Settings for Keyboard {
    const NAME: &'static str = "keyboard";
}

impl Keyboard {
    /// The slowest and the fastest repeat the slider offers, per second.
    pub const RATE: (u32, u32) = (2, 42);
    /// The shortest and the longest delay the slider offers, in milliseconds.
    pub const DELAY: (u32, u32) = (200, 700);
    /// The layout that is always there to switch to: commands and code are written
    /// for it.
    pub const COMMON_LAYOUT: &'static str = "us";

    /// Where the slider of the repeat rate stands, from 0 to 1.
    pub fn rate_fraction(&self) -> f32 {
        let (rate, _) = self.repeat();
        (rate - Self::RATE.0) as f32 / (Self::RATE.1 - Self::RATE.0) as f32
    }

    /// Where the slider of the delay stands, from 0 to 1.
    pub fn delay_fraction(&self) -> f32 {
        let (_, delay) = self.repeat();
        (delay - Self::DELAY.0) as f32 / (Self::DELAY.1 - Self::DELAY.0) as f32
    }

    pub fn set_rate_fraction(&mut self, fraction: f32) {
        let span = (Self::RATE.1 - Self::RATE.0) as f32;
        self.repeat_rate = Self::RATE.0 + (fraction.clamp(0.0, 1.0) * span).round() as u32;
    }

    /// In steps of 5 ms: finer than anyone feels.
    pub fn set_delay_fraction(&mut self, fraction: f32) {
        let span = (Self::DELAY.1 - Self::DELAY.0) as f32;
        let steps = (fraction.clamp(0.0, 1.0) * span / 5.0).round() as u32;
        self.repeat_delay = Self::DELAY.0 + steps * 5;
    }

    /// The layouts and their variants as xkb takes them: the chosen layout, and the
    /// common one after it where that is another, so that "Switch keyboard layout" has
    /// something to switch to: `("de,us", ",")`.
    pub fn xkb_layouts(&self) -> (String, String) {
        let (layout, variant) = self.layout();
        if layout == Self::COMMON_LAYOUT && variant.is_none() {
            (layout.to_owned(), String::new())
        } else {
            (
                format!("{layout},{}", Self::COMMON_LAYOUT),
                format!("{},", variant.unwrap_or("")),
            )
        }
    }

    /// The rate and the delay as they are applied: within what the sliders offer,
    /// whatever a file says.
    pub fn repeat(&self) -> (u32, u32) {
        (
            self.repeat_rate.clamp(Self::RATE.0, Self::RATE.1),
            self.repeat_delay.clamp(Self::DELAY.0, Self::DELAY.1),
        )
    }

    /// The layout as it is applied: a name xkb can be given, or `us`.
    pub fn layout(&self) -> (&str, Option<&str>) {
        let plain = |name: &str| {
            !name.is_empty()
                && name.len() <= 32
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        };
        if plain(&self.layout) {
            (
                &self.layout,
                self.variant.as_deref().filter(|variant| plain(variant)),
            )
        } else {
            ("us", None)
        }
    }
}

/// A place whose time the calendar above the clock shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Place {
    /// What the clock is called: "San Francisco".
    pub city: String,
    /// The place's name in the system's list of time zones: `America/Los_Angeles`.
    pub zone: String,
}

/// The clocks of other places in the calendar above the clock (design screenshot 25).
/// No page of Settings changes them yet: the file can be written by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldClocks {
    pub places: Vec<Place>,
}

impl Default for WorldClocks {
    /// The three of screenshot 25.
    fn default() -> Self {
        let place = |city: &str, zone: &str| Place {
            city: city.to_owned(),
            zone: zone.to_owned(),
        };
        WorldClocks {
            places: vec![
                place("San Francisco", "America/Los_Angeles"),
                place("New York", "America/New_York"),
                place("Tokyo", "Asia/Tokyo"),
            ],
        }
    }
}

impl Settings for WorldClocks {
    const NAME: &'static str = "clocks";
}

impl WorldClocks {
    /// How many clocks the calendar has room for.
    pub const SHOWN: usize = 3;
}

/// Settings > Storage (design screenshot 35).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Storage {
    /// Items that have been in the trash for [`Storage::trash_days`] are deleted for good.
    pub empty_trash_automatically: bool,
    pub trash_days: u32,
}

impl Default for Storage {
    fn default() -> Self {
        Storage {
            empty_trash_automatically: true,
            trash_days: 30,
        }
    }
}

impl Settings for Storage {
    const NAME: &'static str = "storage";
}

impl Storage {
    /// After how many days in the trash an item is deleted for good, if at all, given
    /// what [`Settings::read`] returned. Without stored settings the defaults apply.
    /// Settings that are there but cannot be read delete nothing: they may have said
    /// "off". At least a day always passes.
    pub fn purge_days(stored: io::Result<Option<Storage>>) -> Option<u32> {
        let settings = stored.ok()?.unwrap_or_default();
        settings
            .empty_trash_automatically
            .then(|| settings.trash_days.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_keep_their_order_and_are_limited() {
        // The system's pins stand until the user's are stored.
        let data = std::env::temp_dir().join(format!("amity-config-pins-{}", std::process::id()));
        std::fs::create_dir_all(data.join("amityos")).unwrap();
        std::fs::write(
            data.join("amityos/pinned.json"),
            r#"{"apps": ["org.test.Files", "org.test.Code"]}"#,
        )
        .unwrap();
        assert_eq!(
            Pinned::system_in(&format!("/nowhere:{}", data.display())).apps,
            ["org.test.Files", "org.test.Code"]
        );
        assert!(Pinned::system_in("/nowhere").apps.is_empty());
        let _ = std::fs::remove_dir_all(&data);
        let mut pinned = Pinned::default();
        assert!(pinned.toggle("org.test.Notes"));
        assert!(pinned.toggle("org.test.Files"));
        assert_eq!(pinned.apps, ["org.test.Notes", "org.test.Files"]);
        assert!(!pinned.toggle("org.test.Notes"));
        assert_eq!(pinned.apps, ["org.test.Files"]);
        assert!(!pinned.toggle(""));
        for n in 0..20 {
            pinned.toggle(&format!("app{n}"));
        }
        assert_eq!(pinned.apps.len(), Pinned::MOST);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amity-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_keyboard_is_applied_within_what_the_sliders_offer() {
        // The defaults stand where screenshot 33 has its sliders.
        let keyboard = Keyboard::default();
        assert!((keyboard.rate_fraction() - 0.70).abs() < 0.001);
        assert!((keyboard.delay_fraction() - 0.35).abs() < 0.001);
        assert_eq!(keyboard.xkb_layouts(), ("us".to_owned(), String::new()));

        let mut changed = keyboard.clone();
        changed.set_rate_fraction(0.0);
        changed.set_delay_fraction(1.0);
        assert_eq!(changed.repeat(), (Keyboard::RATE.0, Keyboard::DELAY.1));
        changed.set_rate_fraction(7.0);
        changed.set_delay_fraction(-1.0);
        assert_eq!(changed.repeat(), (Keyboard::RATE.1, Keyboard::DELAY.0));
        changed.set_delay_fraction(0.501);
        assert_eq!(changed.repeat_delay % 5, 0);

        // What a file says beyond that is not applied.
        let wild: Keyboard = serde_json::from_str(r#"{ "repeat_rate": 5000, "repeat_delay": 0 }"#).unwrap();
        assert_eq!(wild.repeat(), (Keyboard::RATE.1, Keyboard::DELAY.0));

        // Another layout keeps the common one to switch to; a name xkb could not be
        // given is not passed on.
        let german = Keyboard {
            layout: "de".into(),
            variant: Some("nodeadkeys".into()),
            ..Keyboard::default()
        };
        assert_eq!(
            german.xkb_layouts(),
            ("de,us".to_owned(), "nodeadkeys,".to_owned())
        );
        let dvorak = Keyboard {
            variant: Some("dvorak".into()),
            ..Keyboard::default()
        };
        assert_eq!(dvorak.xkb_layouts(), ("us,us".to_owned(), "dvorak,".to_owned()));
        let odd = Keyboard {
            layout: "de,us(x) -option".into(),
            ..Keyboard::default()
        };
        assert_eq!(odd.layout(), ("us", None));
    }

    #[test]
    fn settings_round_trip_through_a_file() {
        let path = scratch("round").join("appearance.json");
        let stored = Appearance {
            wallpaper: Wallpaper::Solid {
                color: "#1E1050".into(),
            },
            accent: "cyan".into(),
            taskbar_auto_hide: true,
            glass_transparency: 40,
            icon_size: IconSize::Large,
            ..Appearance::default()
        };
        save_to(&path, &stored).unwrap();
        assert_eq!(load_from::<Appearance>(&path), stored);
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn missing_broken_and_partial_files_give_defaults() {
        let dir = scratch("defaults");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            load_from::<Appearance>(&dir.join("none.json")),
            Appearance::default()
        );
        fs::write(dir.join("broken.json"), b"{ not json").unwrap();
        assert_eq!(
            load_from::<Appearance>(&dir.join("broken.json")),
            Appearance::default()
        );
        // A file from another version: one known field, one unknown.
        fs::write(
            dir.join("partial.json"),
            br#"{"accent":"blue","from_the_future":1}"#,
        )
        .unwrap();
        let partial = load_from::<Appearance>(&dir.join("partial.json"));
        assert_eq!(partial.accent, "blue");
        assert_eq!(partial.show_prompt, Appearance::default().show_prompt);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_aside_before_it_is_written_over() {
        use crate::shortcuts::Shortcuts;
        let dir = scratch("aside");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shortcuts.json");
        // No file, and a good one: nothing is moved.
        let (none, aside) = load_for_writing_from::<Shortcuts>(&path);
        assert_eq!((none, aside), (Shortcuts::default(), None));
        fs::write(&path, br#"{ "keys": { "ask_amity": "super+g" } }"#).unwrap();
        let (good, aside) = load_for_writing_from::<Shortcuts>(&path);
        assert_eq!(good.keys.len(), 1);
        assert!(aside.is_none() && path.exists());

        // One entry that is no keys makes the whole file unreadable: it is not taken
        // for the defaults and lost at the next change, but kept beside its place.
        let broken = br#"{ "keys": { "ask_amity": "super+g", "settings": "hyper+x" }, "custom": [ { "name": "Notes" } ] }"#;
        fs::write(&path, broken).unwrap();
        let (defaults, aside) = load_for_writing_from::<Shortcuts>(&path);
        assert_eq!(defaults, Shortcuts::default());
        let aside = aside.expect("the broken file is moved aside");
        assert_eq!(aside, dir.join("shortcuts.json.bad"));
        assert!(!path.exists());
        assert_eq!(fs::read(&aside).unwrap(), broken);
        // A second broken file takes the place of the first one kept.
        fs::write(&path, b"{ not json").unwrap();
        let (_, again) = load_for_writing_from::<Shortcuts>(&path);
        assert_eq!(again, Some(aside.clone()));
        assert_eq!(fs::read(&aside).unwrap(), b"{ not json");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn glass_opacity_is_bounded() {
        let mut appearance = Appearance::default();
        assert_eq!(appearance.glass_opacity(), 74);
        appearance.glass_transparency = 200;
        assert_eq!(appearance.glass_opacity(), 20);
    }

    #[test]
    fn the_trash_is_purged_only_on_readable_settings() {
        let on = |days| Storage {
            empty_trash_automatically: true,
            trash_days: days,
        };
        // No stored settings: the defaults.
        assert_eq!(Storage::purge_days(Ok(None)), Some(30));
        assert_eq!(Storage::purge_days(Ok(Some(on(7)))), Some(7));
        assert_eq!(Storage::purge_days(Ok(Some(on(0)))), Some(1));
        let off = Storage {
            empty_trash_automatically: false,
            ..Storage::default()
        };
        assert_eq!(Storage::purge_days(Ok(Some(off))), None);
        // A file that is there but broken may have said "off".
        let dir = std::env::temp_dir().join(format!("amity-config-broken-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("storage.json"), "{ \"empty_trash_automatically\": fal").unwrap();
        let broken = read_from::<Storage>(&dir.join("storage.json"));
        assert!(broken.is_err());
        assert_eq!(Storage::purge_days(broken), None);
        assert!(matches!(
            read_from::<Storage>(&dir.join("missing.json")),
            Ok(None)
        ));
        fs::remove_dir_all(dir).unwrap();
    }
}
