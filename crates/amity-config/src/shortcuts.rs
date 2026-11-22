//! The keyboard shortcuts of AmityOS (design screenshots 27 and 33): what each does, the
//! keys it has unless the user gave it others, and the shortcuts the user added.
//!
//! One table for everything that shows or uses shortcuts: the compositor acts on them,
//! the shortcut sheet lists them, and Settings > Keyboard & shortcuts changes them.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Settings;

/// A key with the modifier keys that are held: `super+shift+s`.
///
/// The key is named as xkb names it: `s`, `space`, `Tab`, `Left`, `slash`, `F2`. Letters
/// are lower case.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub logo: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Chord {
    /// What the compositor always does on these keys, whatever the settings say: such
    /// keys cannot be given to a shortcut, which would never get them. The window
    /// switcher has Alt+Tab with and without Shift; Ctrl+Alt with a function key goes to
    /// a text console.
    pub fn fixed(&self) -> Option<&'static str> {
        let function_key = self
            .key
            .strip_prefix('F')
            .and_then(|number| number.parse::<u8>().ok())
            .is_some_and(|number| (1..=12).contains(&number));
        if self.alt && !self.ctrl && !self.logo && self.key == "Tab" {
            Some("Switch windows")
        } else if self.ctrl && self.alt && function_key {
            Some("Text consoles")
        } else {
            None
        }
    }

    /// `super+shift+s`, `ctrl+q`, `F2`. The modifiers in any order and case; the key last.
    pub fn parse(text: &str) -> Option<Chord> {
        let mut chord = Chord {
            logo: false,
            ctrl: false,
            alt: false,
            shift: false,
            key: String::new(),
        };
        let mut parts = text.split('+').map(str::trim).peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                chord.key = key_name(part)?;
                break;
            }
            match part.to_ascii_lowercase().as_str() {
                "super" | "logo" | "meta" => chord.logo = true,
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                _ => return None,
            }
        }
        (!chord.key.is_empty()).then_some(chord)
    }

    /// What the key caps say, in the order they are shown: `["Super", "Shift", "S"]`.
    pub fn caps(&self) -> Vec<String> {
        let mut caps = self.modifier_caps();
        caps.push(key_label(&self.key));
        caps
    }

    /// The caps of the modifier keys alone.
    pub fn modifier_caps(&self) -> Vec<String> {
        [
            (self.logo, "Super"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, name)| name.to_owned())
        .collect()
    }

    /// Whether a modifier is held. A key alone is a shortcut only inside an application.
    pub fn has_modifier(&self) -> bool {
        self.logo || self.ctrl || self.alt || self.shift
    }

    fn same_modifiers(&self, other: &Chord) -> bool {
        (self.logo, self.ctrl, self.alt, self.shift) == (other.logo, other.ctrl, other.alt, other.shift)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.logo, "super"),
            (self.ctrl, "ctrl"),
            (self.alt, "alt"),
            (self.shift, "shift"),
        ] {
            if held {
                write!(formatter, "{name}+")?;
            }
        }
        formatter.write_str(&self.key)
    }
}

impl Serialize for Chord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Chord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Chord, D::Error> {
        let text = String::deserialize(deserializer)?;
        Chord::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("not keys: {text}")))
    }
}

/// The names of the keys a shortcut can have that are not a single character, as xkb
/// names them, with what their key cap says.
const NAMED_KEYS: [(&str, &str); 31] = [
    ("space", "Space"),
    ("Tab", "Tab"),
    ("Return", "Enter"),
    ("Escape", "Esc"),
    ("Delete", "Del"),
    ("BackSpace", "Backspace"),
    ("Insert", "Ins"),
    ("Home", "Home"),
    ("End", "End"),
    ("Page_Up", "PgUp"),
    ("Page_Down", "PgDn"),
    ("Print", "Print"),
    ("Left", "←"),
    ("Right", "→"),
    ("Up", "↑"),
    ("Down", "↓"),
    ("slash", "/"),
    ("period", "."),
    ("comma", ","),
    ("grave", "`"),
    ("minus", "-"),
    ("equal", "="),
    ("semicolon", ";"),
    ("apostrophe", "'"),
    ("bracketleft", "["),
    ("bracketright", "]"),
    ("backslash", "\\"),
    ("plus", "+"),
    ("Menu", "Menu"),
    ("Alt_R", "Right Alt"),
    ("Control_R", "Right Ctrl"),
];

/// The name of a key as it is stored, from how it may be written: its xkb name in any
/// case, the character it gives, or what its cap says. `None` for what is not a key a
/// shortcut can have.
pub fn key_name(written: &str) -> Option<String> {
    let mut characters = written.chars();
    if let (Some(only), None) = (characters.next(), characters.next()) {
        if only.is_ascii_alphanumeric() {
            return Some(only.to_ascii_lowercase().to_string());
        }
        return NAMED_KEYS
            .iter()
            .find(|(_, cap)| *cap == written)
            .map(|(name, _)| (*name).to_owned());
    }
    let lower = written.to_ascii_lowercase();
    if let Some(number) = lower
        .strip_prefix('f')
        .and_then(|digits| digits.parse::<u8>().ok())
    {
        return (1..=12).contains(&number).then(|| format!("F{number}"));
    }
    NAMED_KEYS
        .iter()
        .find(|(name, cap)| name.eq_ignore_ascii_case(written) || cap.eq_ignore_ascii_case(written))
        .map(|(name, _)| (*name).to_owned())
}

/// What the cap of a key says: `S`, `Space`, `←`, `/`, `F2`.
pub fn key_label(key: &str) -> String {
    if let Some((_, cap)) = NAMED_KEYS.iter().find(|(name, _)| *name == key) {
        return (*cap).to_owned();
    }
    if key.chars().count() == 1 {
        return key.to_uppercase();
    }
    key.to_owned()
}

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    LockScreen,
    ControlCenter,
    Screenshot,
    Settings,
    ShortcutSheet,
    AskAmity,
    AskAboutSelection,
    ApproveRequest,
    DenyRequest,
    StopAmityTasks,
    SnapLeft,
    SnapRight,
    Maximize,
    Restore,
    SnapLayouts,
    SwitchWindows,
    CloseWindow,
    Overview,
    NextWorkspace,
    PreviousWorkspace,
    NewWorkspace,
    OpenTerminal,
    PowerDialog,
    SwitchLayout,
}

impl Action {
    pub const ALL: [Action; 24] = [
        Action::LockScreen,
        Action::ControlCenter,
        Action::Screenshot,
        Action::Settings,
        Action::ShortcutSheet,
        Action::AskAmity,
        Action::AskAboutSelection,
        Action::ApproveRequest,
        Action::DenyRequest,
        Action::StopAmityTasks,
        Action::SnapLeft,
        Action::SnapRight,
        Action::Maximize,
        Action::Restore,
        Action::SnapLayouts,
        Action::SwitchWindows,
        Action::CloseWindow,
        Action::Overview,
        Action::NextWorkspace,
        Action::PreviousWorkspace,
        Action::NewWorkspace,
        Action::OpenTerminal,
        Action::PowerDialog,
        Action::SwitchLayout,
    ];

    /// The shortcuts Settings lists first, in the order of screenshot 33. The others that
    /// can be changed follow in the order of [`Action::ALL`].
    pub const SETTINGS_FIRST: [Action; 5] = [
        Action::AskAmity,
        Action::Overview,
        Action::SnapLayouts,
        Action::Screenshot,
        Action::OpenTerminal,
    ];

    /// The shortcuts that can be changed, as Settings lists them.
    pub fn in_settings() -> Vec<Action> {
        let rest = Action::ALL
            .into_iter()
            .filter(|action| action.can_be_changed() && !Action::SETTINGS_FIRST.contains(action));
        Action::SETTINGS_FIRST.into_iter().chain(rest).collect()
    }

    /// The words for it in Settings, where they are not those of the shortcut sheet
    /// (screenshot 33 against 27).
    pub fn settings_label(self) -> &'static str {
        match self {
            Action::AskAmity => "Open Amity",
            Action::Overview => "Workspace overview",
            other => other.label(),
        }
    }

    /// The words for it on the shortcut sheet and in Settings.
    pub fn label(self) -> &'static str {
        match self {
            Action::LockScreen => "Lock screen",
            Action::ControlCenter => "Control center",
            Action::Screenshot => "Screenshot",
            Action::Settings => "Settings",
            Action::ShortcutSheet => "Shortcut sheet",
            Action::AskAmity => "Ask Amity",
            Action::AskAboutSelection => "Ask about selection",
            Action::ApproveRequest => "Approve request",
            Action::DenyRequest => "Deny request",
            Action::StopAmityTasks => "Stop all Amity tasks",
            Action::SnapLeft => "Snap left",
            Action::SnapRight => "Snap right",
            Action::Maximize => "Maximize",
            Action::Restore => "Restore",
            Action::SnapLayouts => "Snap layouts",
            Action::SwitchWindows => "Switch windows",
            Action::CloseWindow => "Close window",
            Action::Overview => "Overview",
            Action::NextWorkspace => "Next workspace",
            Action::PreviousWorkspace => "Previous workspace",
            Action::NewWorkspace => "New workspace",
            Action::OpenTerminal => "Open Terminal",
            Action::PowerDialog => "Shut down or restart",
            Action::SwitchLayout => "Switch keyboard layout",
        }
    }

    /// The keys it has unless the user gave it others (screenshots 27 and 33).
    pub fn default_keys(self) -> &'static str {
        match self {
            Action::LockScreen => "super+l",
            Action::ControlCenter => "super+a",
            Action::Screenshot => "super+shift+s",
            Action::Settings => "super+i",
            Action::ShortcutSheet => "super+slash",
            Action::AskAmity => "super+space",
            Action::AskAboutSelection => "ctrl+j",
            Action::ApproveRequest => "ctrl+Return",
            Action::DenyRequest => "Escape",
            Action::StopAmityTasks => "super+period",
            Action::SnapLeft => "super+Left",
            Action::SnapRight => "super+Right",
            Action::Maximize => "super+Up",
            Action::Restore => "super+Down",
            Action::SnapLayouts => "super+z",
            Action::SwitchWindows => "alt+Tab",
            Action::CloseWindow => "ctrl+q",
            Action::Overview => "super+Tab",
            Action::NextWorkspace => "super+ctrl+Right",
            Action::PreviousWorkspace => "super+ctrl+Left",
            Action::NewWorkspace => "super+n",
            Action::OpenTerminal => "ctrl+alt+t",
            Action::PowerDialog => "ctrl+alt+Delete",
            Action::SwitchLayout => "super+shift+space",
        }
    }

    /// Whether the system does this yet. The others are shown as what they will be and
    /// do nothing: their screens are not built.
    pub fn available(self) -> bool {
        matches!(
            self,
            Action::Settings
                | Action::ControlCenter
                | Action::ShortcutSheet
                | Action::AskAmity
                | Action::SnapLeft
                | Action::SnapRight
                | Action::Maximize
                | Action::Restore
                | Action::SwitchWindows
                | Action::CloseWindow
                | Action::OpenTerminal
                | Action::PowerDialog
                | Action::SwitchLayout
                | Action::Overview
                | Action::NextWorkspace
                | Action::PreviousWorkspace
                | Action::SnapLayouts
                | Action::Screenshot
                | Action::LockScreen
        )
    }

    /// Whether the user can give it other keys. The window switcher works while its
    /// modifier is held and steps on every further press of its key; the requests of
    /// Amity are answered inside the surface that shows them.
    pub fn can_be_changed(self) -> bool {
        !matches!(
            self,
            Action::SwitchWindows | Action::ApproveRequest | Action::DenyRequest | Action::AskAboutSelection
        )
    }
}

/// A shortcut the user added: keys that run a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomShortcut {
    pub name: String,
    /// The command line, as in a desktop entry's `Exec` without field codes.
    pub command: String,
    /// `None` until keys were given.
    pub keys: Option<Chord>,
}

/// What a chord does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    Action(Action),
    /// A custom shortcut, by its place in [`Shortcuts::custom`].
    Custom(usize),
}

/// Settings > Keyboard & shortcuts: the keys of the shortcuts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Shortcuts {
    /// The keys the user gave to actions. The others have their own.
    pub keys: BTreeMap<Action, Chord>,
    /// Shortcuts the user added.
    pub custom: Vec<CustomShortcut>,
    /// While Settings waits for the new keys of a shortcut, the system's shortcuts are
    /// off, so that keys that are taken reach Settings and can be refused there. Until
    /// this time, in seconds since 1970; never longer than [`Shortcuts::LONGEST_PAUSE`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_until: Option<u64>,
}

impl Settings for Shortcuts {
    const NAME: &'static str = "shortcuts";
}

impl Shortcuts {
    /// The keys of an action as they are now.
    pub fn chord(&self, action: Action) -> Chord {
        self.keys
            .get(&action)
            .filter(|_| action.can_be_changed())
            .cloned()
            .unwrap_or_else(|| Chord::parse(action.default_keys()).expect("the defaults are keys"))
    }

    /// Everything that has keys and exists, with its keys: the actions the system does,
    /// then the user's own shortcuts. Where two have the same keys, the first has them.
    pub fn bindings(&self) -> Vec<(Chord, Bound)> {
        let mut bindings: Vec<(Chord, Bound)> = Vec::new();
        let actions = Action::ALL
            .into_iter()
            .filter(|action| action.available())
            .map(|action| (self.chord(action), Bound::Action(action)));
        let custom = self
            .custom
            .iter()
            .enumerate()
            .filter(|(_, shortcut)| !shortcut.command.trim().is_empty())
            .filter_map(|(index, shortcut)| Some((shortcut.keys.clone()?, Bound::Custom(index))));
        for (chord, bound) in actions.chain(custom) {
            if !bindings.iter().any(|(taken, _)| *taken == chord) {
                bindings.push((chord, bound));
            }
        }
        bindings
    }

    /// What has these keys, other than `except`: for refusing keys that are taken. A
    /// shortcut whose screen is not built has its keys all the same.
    pub fn holder(&self, chord: &Chord, except: &Bound) -> Option<Bound> {
        let action = Action::ALL
            .into_iter()
            .map(Bound::Action)
            .filter(|bound| bound != except)
            .find(|bound| matches!(bound, Bound::Action(action) if self.chord(*action) == *chord));
        action.or_else(|| {
            self.custom
                .iter()
                .enumerate()
                .filter(|(index, _)| Bound::Custom(*index) != *except)
                .find(|(_, shortcut)| shortcut.keys.as_ref() == Some(chord))
                .map(|(index, _)| Bound::Custom(index))
        })
    }

    /// The longest the shortcuts can be off, in seconds: what a file says beyond that is
    /// not believed, so that a Settings that stopped cannot leave them off.
    pub const LONGEST_PAUSE: u64 = 30;

    /// Turns the system's shortcuts off for `seconds` from `now` (seconds since 1970).
    pub fn pause(&mut self, now: u64, seconds: u64) {
        self.paused_until = Some(now.saturating_add(seconds.min(Self::LONGEST_PAUSE)));
    }

    /// Whether the system's shortcuts are off at `now` (seconds since 1970).
    pub fn paused(&self, now: u64) -> bool {
        self.paused_until
            .is_some_and(|until| now < until && until <= now.saturating_add(Self::LONGEST_PAUSE))
    }

    /// The most shortcuts of the user's own that are used, and the longest name and
    /// command, in characters. Settings adds no more and takes no longer ones; what a
    /// file has beyond that is left out when it is read ([`Shortcuts::within_limits`]).
    pub const CUSTOM_LIMIT: usize = 24;
    pub const NAME_LIMIT: usize = 40;
    pub const COMMAND_LIMIT: usize = 300;

    /// The shortcuts without what is beyond the limits: a file is the user's and can
    /// say anything.
    pub fn within_limits(mut self) -> Shortcuts {
        self.custom.truncate(Self::CUSTOM_LIMIT);
        for shortcut in &mut self.custom {
            if shortcut.name.chars().count() > Self::NAME_LIMIT {
                shortcut.name = shortcut.name.chars().take(Self::NAME_LIMIT).collect();
            }
            if shortcut.command.chars().count() > Self::COMMAND_LIMIT {
                shortcut.command = shortcut.command.chars().take(Self::COMMAND_LIMIT).collect();
            }
        }
        self
    }

    /// The stored shortcuts as their users take them: within the limits.
    pub fn stored() -> Shortcuts {
        Shortcuts::load().within_limits()
    }

    /// The custom shortcut that has these keys now, by its place: the one the compositor
    /// would act on, with a command, and not behind a shortcut of the system.
    pub fn custom_with(&self, chord: &Chord) -> Option<usize> {
        self.bindings()
            .into_iter()
            .find(|(taken, _)| taken == chord)
            .and_then(|(_, bound)| match bound {
                Bound::Custom(index) => Some(index),
                Bound::Action(_) => None,
            })
    }

    /// Gives an action other keys. Its own keys again are forgotten, not stored.
    pub fn set(&mut self, action: Action, chord: Chord) {
        if Chord::parse(action.default_keys()).as_ref() == Some(&chord) {
            self.keys.remove(&action);
        } else {
            self.keys.insert(action, chord);
        }
    }
}

/// A row of the shortcut sheet: what is done, the caps of its keys, and whether the
/// system does it yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRow {
    pub label: String,
    pub caps: Vec<String>,
    pub available: bool,
}

/// A card of the shortcut sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetGroup {
    pub title: &'static str,
    pub rows: Vec<SheetRow>,
}

fn row(shortcuts: &Shortcuts, action: Action) -> SheetRow {
    SheetRow {
        label: action.label().to_owned(),
        caps: shortcuts.chord(action).caps(),
        available: action.available(),
    }
}

/// Two actions in one row, as "Snap left / right" with the caps `Super` and `← →`.
/// Where the two no longer differ only in their key, the row shows the first one's keys.
fn pair(shortcuts: &Shortcuts, label: &str, first: Action, second: Action) -> SheetRow {
    let (a, b) = (shortcuts.chord(first), shortcuts.chord(second));
    let caps = if a.same_modifiers(&b) {
        let mut caps = a.modifier_caps();
        caps.push(format!("{} {}", key_label(&a.key), key_label(&b.key)));
        caps
    } else {
        a.caps()
    };
    SheetRow {
        label: label.to_owned(),
        caps,
        available: first.available() && second.available(),
    }
}

/// A row whose keys are not the system's to give: an application's own, or a range.
fn fixed(label: &str, caps: &[&str]) -> SheetRow {
    SheetRow {
        label: label.to_owned(),
        caps: caps.iter().map(|cap| (*cap).to_owned()).collect(),
        available: false,
    }
}

/// The six cards of the shortcut sheet (screenshot 27), with the keys as they are now.
/// The terminal's and the file manager's own shortcuts are listed as the design has
/// them; those applications are not built yet.
pub fn sheet(shortcuts: &Shortcuts) -> Vec<SheetGroup> {
    vec![
        SheetGroup {
            title: "System",
            rows: [
                Action::LockScreen,
                Action::ControlCenter,
                Action::Screenshot,
                Action::Settings,
                Action::ShortcutSheet,
            ]
            .into_iter()
            .map(|action| row(shortcuts, action))
            .collect(),
        },
        SheetGroup {
            title: "Amity",
            rows: [
                Action::AskAmity,
                Action::AskAboutSelection,
                Action::ApproveRequest,
                Action::DenyRequest,
                Action::StopAmityTasks,
            ]
            .into_iter()
            .map(|action| row(shortcuts, action))
            .collect(),
        },
        SheetGroup {
            title: "Windows & snapping",
            rows: vec![
                pair(
                    shortcuts,
                    "Snap left / right",
                    Action::SnapLeft,
                    Action::SnapRight,
                ),
                row(shortcuts, Action::Maximize),
                row(shortcuts, Action::SnapLayouts),
                row(shortcuts, Action::SwitchWindows),
                row(shortcuts, Action::CloseWindow),
            ],
        },
        SheetGroup {
            title: "Workspaces",
            rows: vec![
                row(shortcuts, Action::Overview),
                pair(
                    shortcuts,
                    "Next / previous",
                    Action::PreviousWorkspace,
                    Action::NextWorkspace,
                ),
                fixed("Jump to workspace", &["Super", "1–9"]),
                row(shortcuts, Action::NewWorkspace),
                fixed("Move window to workspace", &["Super", "Shift", "1–9"]),
            ],
        },
        SheetGroup {
            title: "Terminal",
            rows: vec![
                fixed("New terminal", &["Ctrl", "`"]),
                fixed("New tab", &["Ctrl", "T"]),
                fixed("Split pane", &["Ctrl", "Shift", "D"]),
                fixed("Explain last error", &["Ctrl", "Shift", "E"]),
                fixed("Clear", &["Ctrl", "L"]),
            ],
        },
        SheetGroup {
            title: "Files",
            rows: vec![
                fixed("New folder", &["Ctrl", "Shift", "N"]),
                fixed("Rename", &["F2"]),
                fixed("Copy path", &["Ctrl", "Shift", "C"]),
                fixed("Quick preview", &["Space"]),
                fixed("Move to Trash", &["Del"]),
            ],
        },
    ]
}

/// The rows of the sheet whose label or keys contain `query`, whatever the case, card
/// by card; cards without such a row are left out. An empty query keeps everything.
pub fn search(groups: Vec<SheetGroup>, query: &str) -> Vec<SheetGroup> {
    let wanted = query.trim().to_lowercase();
    if wanted.is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .filter_map(|mut group| {
            let whole_card = group.title.to_lowercase().contains(&wanted);
            group.rows.retain(|row| {
                whole_card
                    || row.label.to_lowercase().contains(&wanted)
                    || row.caps.join(" ").to_lowercase().contains(&wanted)
            });
            (!group.rows.is_empty()).then_some(group)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        Chord::parse(text).unwrap_or_else(|| panic!("{text} is keys"))
    }

    #[test]
    fn keys_are_written_and_read_the_same() {
        for (written, stored, caps) in [
            ("super+shift+s", "super+shift+s", vec!["Super", "Shift", "S"]),
            ("Ctrl+Q", "ctrl+q", vec!["Ctrl", "Q"]),
            (
                " shift + SUPER + Left ",
                "super+shift+Left",
                vec!["Super", "Shift", "←"],
            ),
            ("super+/", "super+slash", vec!["Super", "/"]),
            ("ctrl+enter", "ctrl+Return", vec!["Ctrl", "Enter"]),
            ("f2", "F2", vec!["F2"]),
            ("ctrl+alt+delete", "ctrl+alt+Delete", vec!["Ctrl", "Alt", "Del"]),
            ("super+.", "super+period", vec!["Super", "."]),
            ("ctrl+`", "ctrl+grave", vec!["Ctrl", "`"]),
            ("space", "space", vec!["Space"]),
        ] {
            let parsed = chord(written);
            assert_eq!(parsed.to_string(), stored, "{written}");
            assert_eq!(parsed.caps(), caps, "{written}");
            assert_eq!(chord(stored), parsed, "{stored} reads back");
        }
        for not_keys in ["", "super+", "hyper+s", "super+shift", "ctrl+f13", "ctrl+ab", "+"] {
            assert_eq!(Chord::parse(not_keys), None, "{not_keys}");
        }
        assert!(chord("ctrl+q").has_modifier() && !chord("F2").has_modifier());
    }

    #[test]
    fn every_action_has_keys_and_no_two_share_them() {
        let shortcuts = Shortcuts::default();
        let mut seen: Vec<(Chord, Action)> = Vec::new();
        for action in Action::ALL {
            let keys = shortcuts.chord(action);
            assert_eq!(
                keys.to_string(),
                action.default_keys(),
                "{action:?} is stored as written"
            );
            if let Some((_, other)) = seen.iter().find(|(taken, _)| *taken == keys) {
                panic!("{action:?} and {other:?} share {keys}");
            }
            seen.push((keys, action));
        }
        // What Settings lists: everything that can be changed, once, the five of its
        // screenshot first and under its words there.
        let listed = Action::in_settings();
        assert_eq!(listed[..5], Action::SETTINGS_FIRST);
        let changeable = Action::ALL
            .iter()
            .filter(|action| action.can_be_changed())
            .count();
        assert_eq!(listed.len(), changeable);
        assert!(!listed.contains(&Action::SwitchWindows));
        assert_eq!(listed[0].settings_label(), "Open Amity");
        assert_eq!(Action::Screenshot.settings_label(), "Screenshot");
        // What the system does not do yet has no keys in use.
        let bound: Vec<Bound> = shortcuts.bindings().into_iter().map(|(_, bound)| bound).collect();
        assert!(bound.contains(&Bound::Action(Action::AskAmity)));
        assert!(bound.contains(&Bound::Action(Action::LockScreen)));
        assert!(!bound.contains(&Bound::Action(Action::StopAmityTasks)));
    }

    #[test]
    fn changed_keys_and_custom_shortcuts_are_bound_and_stored() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.set(Action::AskAmity, chord("super+g"));
        shortcuts.custom.push(CustomShortcut {
            name: "Notes".into(),
            command: "foot -e nano notes.txt".into(),
            keys: Some(chord("super+shift+n")),
        });
        // Without keys or without a command a custom shortcut does nothing.
        shortcuts.custom.push(CustomShortcut {
            name: "Empty".into(),
            command: "  ".into(),
            keys: Some(chord("super+shift+e")),
        });
        shortcuts.custom.push(CustomShortcut {
            name: "No keys".into(),
            command: "true".into(),
            keys: None,
        });
        // The same keys as an action: the action has them.
        shortcuts.custom.push(CustomShortcut {
            name: "Clash".into(),
            command: "true".into(),
            keys: Some(chord("ctrl+q")),
        });
        let bindings = shortcuts.bindings();
        let of = |keys: &str| {
            bindings
                .iter()
                .find(|(taken, _)| *taken == chord(keys))
                .map(|(_, bound)| bound.clone())
        };
        assert_eq!(of("super+g"), Some(Bound::Action(Action::AskAmity)));
        assert_eq!(of("super+space"), None);
        assert_eq!(of("super+shift+n"), Some(Bound::Custom(0)));
        assert_eq!(of("super+shift+e"), None);
        assert_eq!(of("ctrl+q"), Some(Bound::Action(Action::CloseWindow)));

        // Who has keys, for refusing them to another.
        assert_eq!(
            shortcuts.holder(&chord("super+g"), &Bound::Action(Action::Settings)),
            Some(Bound::Action(Action::AskAmity))
        );
        assert_eq!(
            shortcuts.holder(&chord("super+g"), &Bound::Action(Action::AskAmity)),
            None
        );
        assert_eq!(
            shortcuts.holder(&chord("super+shift+n"), &Bound::Custom(3)),
            Some(Bound::Custom(0))
        );
        // Keys of something that does not exist yet are taken all the same.
        assert_eq!(
            shortcuts.holder(&chord("super+l"), &Bound::Custom(0)),
            Some(Bound::Action(Action::LockScreen))
        );

        // Through the file and back; its own keys again are not stored.
        let text = serde_json::to_string(&shortcuts).unwrap();
        assert!(text.contains("\"ask_amity\":\"super+g\""), "{text}");
        assert_eq!(serde_json::from_str::<Shortcuts>(&text).unwrap(), shortcuts);
        shortcuts.set(Action::AskAmity, chord("super+space"));
        assert!(shortcuts.keys.is_empty());
        // The switcher keeps its keys whatever a file says.
        let forced: Shortcuts =
            serde_json::from_str(r#"{ "keys": { "switch_windows": "super+w" } }"#).unwrap();
        assert_eq!(forced.chord(Action::SwitchWindows), chord("alt+Tab"));
        // The pause Settings asks for while it waits for keys: stored, bounded, and over
        // by itself.
        let mut paused = Shortcuts::default();
        assert!(!paused.paused(1_000));
        paused.pause(1_000, 20);
        assert!(paused.paused(1_000) && paused.paused(1_019) && !paused.paused(1_020));
        paused.pause(1_000, 3_600);
        assert!(!paused.paused(1_000 + Shortcuts::LONGEST_PAUSE));
        let far: Shortcuts = serde_json::from_str(r#"{ "paused_until": 99999999999 }"#).unwrap();
        assert!(!far.paused(1_000), "a pause far in the future is not believed");
        assert!(serde_json::to_string(&paused).unwrap().contains("paused_until"));
        assert!(!serde_json::to_string(&Shortcuts::default())
            .unwrap()
            .contains("paused_until"));
        // A file with keys that are none is not taken for the defaults silently.
        assert!(serde_json::from_str::<Shortcuts>(r#"{ "keys": { "ask_amity": "hyper+x" } }"#).is_err());
    }

    #[test]
    fn keys_the_compositor_keeps_and_what_a_file_may_hold() {
        // The window switcher and the text consoles have their keys whatever is stored.
        assert_eq!(chord("alt+Tab").fixed(), Some("Switch windows"));
        assert_eq!(chord("alt+shift+Tab").fixed(), Some("Switch windows"));
        assert_eq!(chord("ctrl+alt+F5").fixed(), Some("Text consoles"));
        assert_eq!(chord("ctrl+alt+shift+F12").fixed(), Some("Text consoles"));
        assert_eq!(chord("super+Tab").fixed(), None);
        assert_eq!(chord("ctrl+alt+Tab").fixed(), None);
        assert_eq!(chord("ctrl+F5").fixed(), None);
        assert_eq!(chord("super+alt+F5").fixed(), None);
        assert_eq!(chord("ctrl+alt+t").fixed(), None);

        // A file can say anything: what is beyond the limits is left out.
        let mut shortcuts = Shortcuts::default();
        for number in 0..Shortcuts::CUSTOM_LIMIT + 10 {
            shortcuts.custom.push(CustomShortcut {
                name: format!("{number} {}", "n".repeat(500)),
                command: "c".repeat(5000),
                keys: None,
            });
        }
        let kept = shortcuts.within_limits();
        assert_eq!(kept.custom.len(), Shortcuts::CUSTOM_LIMIT);
        assert_eq!(kept.custom[3].name.chars().count(), Shortcuts::NAME_LIMIT);
        assert!(kept.custom[3].name.starts_with("3 "));
        assert_eq!(kept.custom[3].command.len(), Shortcuts::COMMAND_LIMIT);

        // The shortcut that runs on keys is found by the keys, not by a place in the
        // list that may have changed since they were pressed.
        let mut shortcuts = Shortcuts::default();
        let custom = |name: &str, command: &str, keys: &str| CustomShortcut {
            name: name.into(),
            command: command.into(),
            keys: Chord::parse(keys),
        };
        shortcuts.custom = vec![
            custom("No command", "", "super+shift+n"),
            custom("Notes", "notes", "super+shift+n"),
            custom("Behind the launcher", "x", "super+space"),
            custom("Second with the keys", "y", "super+shift+n"),
        ];
        assert_eq!(shortcuts.custom_with(&chord("super+shift+n")), Some(1));
        assert_eq!(shortcuts.custom_with(&chord("super+space")), None);
        assert_eq!(shortcuts.custom_with(&chord("super+shift+q")), None);
    }

    #[test]
    fn the_sheet_has_the_rows_of_its_reference() {
        let groups = sheet(&Shortcuts::default());
        let titles: Vec<&str> = groups.iter().map(|group| group.title).collect();
        assert_eq!(
            titles,
            [
                "System",
                "Amity",
                "Windows & snapping",
                "Workspaces",
                "Terminal",
                "Files"
            ]
        );
        assert!(groups.iter().all(|group| group.rows.len() == 5));
        let find = |label: &str| {
            groups
                .iter()
                .flat_map(|group| &group.rows)
                .find(|row| row.label == label)
                .unwrap_or_else(|| panic!("{label} is on the sheet"))
        };
        assert_eq!(find("Snap left / right").caps, ["Super", "← →"]);
        assert_eq!(find("Next / previous").caps, ["Super", "Ctrl", "← →"]);
        assert_eq!(find("Screenshot").caps, ["Super", "Shift", "S"]);
        assert_eq!(find("Shortcut sheet").caps, ["Super", "/"]);
        assert_eq!(find("Deny request").caps, ["Esc"]);
        assert_eq!(find("Move window to workspace").caps, ["Super", "Shift", "1–9"]);
        assert_eq!(find("Quick preview").caps, ["Space"]);
        assert!(find("Ask Amity").available && find("Lock screen").available);
        assert!(!find("Stop all Amity tasks").available);

        // Changed keys show; a pair that no longer goes together shows its first.
        let mut changed = Shortcuts::default();
        changed.set(Action::SnapRight, chord("super+shift+Right"));
        changed.set(Action::Settings, chord("super+comma"));
        let groups = sheet(&changed);
        let rows: Vec<&SheetRow> = groups.iter().flat_map(|group| &group.rows).collect();
        assert_eq!(
            rows.iter()
                .find(|row| row.label == "Snap left / right")
                .unwrap()
                .caps,
            ["Super", "←"]
        );
        assert_eq!(
            rows.iter().find(|row| row.label == "Settings").unwrap().caps,
            ["Super", ","]
        );
    }

    #[test]
    fn the_sheet_is_searched_by_what_is_done_and_by_keys() {
        let all = || sheet(&Shortcuts::default());
        assert_eq!(search(all(), "  ").len(), 6);
        let found = search(all(), "Snap");
        assert_eq!(found.len(), 1);
        // The whole card when its title matches.
        assert_eq!(found[0].rows.len(), 5);
        let found = search(all(), "screen");
        let labels: Vec<&str> = found
            .iter()
            .flat_map(|group| &group.rows)
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(labels, ["Lock screen", "Screenshot"]);
        // By keys.
        let found = search(all(), "ctrl shift");
        assert!(found.iter().flat_map(|group| &group.rows).count() >= 3);
        assert!(search(all(), "no such thing").is_empty());
    }
}
