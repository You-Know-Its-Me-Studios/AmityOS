//! What the shell shows, independent of where the data comes from.
//!
//! The views draw these values. In a session they are filled from the system (windows
//! from the compositor, the clock, files on the desktop, and so on). For the design
//! verification they are filled from `fixture.rs` with the content of a reference
//! screenshot, so that a capture can be compared with it.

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
    /// Pinned, not running.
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
    /// Start the application with this desktop file id.
    Launch(String),
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppButton {
    pub name: String,
    pub picture: Picture,
    pub mark: Mark,
    pub press: Press,
}

/// The four states of the Amity agent (design sheet, "Amity agent states").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentKind {
    Ready,
    Working,
    Waiting,
    Stopped,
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

    /// Amity button, prompt and clock: the form of most application screenshots.
    pub const REDUCED: Sections = Sections {
        apps: false,
        prompt: true,
        key_caps: false,
        agent: false,
        status: false,
        workspace: false,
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
}

/// An item on the desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopItem {
    pub name: String,
    pub picture: Picture,
    pub selected: bool,
    /// What it opens; `None` in fixtures.
    pub path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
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
    /// The file that has changes.
    pub file: String,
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
