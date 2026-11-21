//! Settings > Keyboard & shortcuts (design screenshot 33): the keyboard's layout and
//! repeat, and the keys of the shortcuts.
//!
//! Every change is stored at once: the keyboard in `keyboard.json`, the shortcuts in
//! `shortcuts.json`. The compositor follows both from the next key on.
//!
//! A shortcut gets new keys by a press on its keys and then the new ones. While the page
//! waits for them, it asks for the system's shortcuts to be off (`Shortcuts::pause`), so
//! that keys that are taken arrive here and can be refused, instead of doing what they do.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use amity_config::{
    shortcuts::{Action, Bound, Chord, CustomShortcut, Shortcuts},
    Keyboard, Settings as _,
};
use amity_ui::{
    controls::switch,
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, field_style, section, DropdownLook},
    surfaces::{card, panel, rows},
    text::{font, label},
    theme,
    tokens::{radius, text as ink, typography},
};
use iced::{
    alignment::{Horizontal, Vertical},
    border,
    keyboard::{
        key::{Code, Named, Physical},
        Key, Modifiers,
    },
    widget::{column, container, row, space, text::Wrapping, text_input},
    Alignment, Background, Border, Color, Element, Length, Padding, Task,
};

use super::on_worker;

/// How long the page waits for new keys before it gives up, in seconds.
const RECORD_SECONDS: u64 = 20;
/// Where the system lists its keyboard layouts.
const LAYOUT_LIST: &str = "/usr/share/X11/xkb/rules/evdev.lst";

/// A keyboard layout as the dropdown offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The name xkb knows it by: `us`.
    pub name: String,
    /// "English (US)"
    pub title: String,
}

impl std::fmt::Display for Layout {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.title)
    }
}

/// The layouts of the system's list (the `! layout` part of xkb's `evdev.lst`), in the
/// order of their titles. Without `custom`: that names a layout the user would have to
/// write first, not one the system has.
pub fn layouts_in(list: &str) -> Vec<Layout> {
    let mut layouts: Vec<Layout> = list
        .lines()
        .skip_while(|line| line.trim() != "! layout")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('!'))
        .filter_map(|line| {
            let (name, title) = line.trim().split_once(char::is_whitespace)?;
            let title = title.trim();
            (!title.is_empty() && name != "custom").then(|| Layout {
                name: name.to_owned(),
                title: title.to_owned(),
            })
        })
        .collect();
    layouts.sort_by(|a, b| a.title.cmp(&b.title));
    layouts
}

/// The layouts to choose from: the system's, or the common one alone where the system
/// has no list. The layout in use is always among them.
fn layouts(current: &str) -> Vec<Layout> {
    let mut layouts = std::fs::read_to_string(Path::new(LAYOUT_LIST))
        .map(|list| layouts_in(&list))
        .unwrap_or_default();
    if !layouts
        .iter()
        .any(|layout| layout.name == Keyboard::COMMON_LAYOUT)
    {
        layouts.insert(
            0,
            Layout {
                name: Keyboard::COMMON_LAYOUT.to_owned(),
                title: "English (US)".to_owned(),
            },
        );
    }
    if !layouts.iter().any(|layout| layout.name == current) {
        layouts.push(Layout {
            name: current.to_owned(),
            title: current.to_owned(),
        });
    }
    layouts
}

/// The name of a key as shortcuts name keys, for a key the toolkit reports. `None` for
/// keys a shortcut cannot have: the modifier keys themselves, and keys without a name
/// here.
pub fn key_name(key: &Key) -> Option<String> {
    let named = |name: &str| Some(name.to_owned());
    match key {
        Key::Character(character) => amity_config::shortcuts::key_name(character.as_str()),
        Key::Named(key) => match key {
            Named::Space => named("space"),
            Named::Tab => named("Tab"),
            Named::Enter => named("Return"),
            Named::Delete => named("Delete"),
            Named::Backspace => named("BackSpace"),
            Named::Insert => named("Insert"),
            Named::Home => named("Home"),
            Named::End => named("End"),
            Named::PageUp => named("Page_Up"),
            Named::PageDown => named("Page_Down"),
            Named::PrintScreen => named("Print"),
            Named::ArrowLeft => named("Left"),
            Named::ArrowRight => named("Right"),
            Named::ArrowUp => named("Up"),
            Named::ArrowDown => named("Down"),
            Named::ContextMenu => named("Menu"),
            Named::F1 => named("F1"),
            Named::F2 => named("F2"),
            Named::F3 => named("F3"),
            Named::F4 => named("F4"),
            Named::F5 => named("F5"),
            Named::F6 => named("F6"),
            Named::F7 => named("F7"),
            Named::F8 => named("F8"),
            Named::F9 => named("F9"),
            Named::F10 => named("F10"),
            Named::F11 => named("F11"),
            Named::F12 => named("F12"),
            _ => None,
        },
        Key::Unidentified => None,
    }
}

/// The key English (US) has at a place of the keyboard: its letter, digit or sign.
///
/// A key that gives a character outside ASCII on the layout in use (a Cyrillic letter,
/// `é`, `ß`) is matched by the compositor as the key English (US) has there, the layout
/// that is always beside the chosen one. So that is how its shortcut is written.
pub fn us_key_at(place: &Physical) -> Option<String> {
    let Physical::Code(code) = place else {
        return None;
    };
    let name = match code {
        Code::KeyA => "a",
        Code::KeyB => "b",
        Code::KeyC => "c",
        Code::KeyD => "d",
        Code::KeyE => "e",
        Code::KeyF => "f",
        Code::KeyG => "g",
        Code::KeyH => "h",
        Code::KeyI => "i",
        Code::KeyJ => "j",
        Code::KeyK => "k",
        Code::KeyL => "l",
        Code::KeyM => "m",
        Code::KeyN => "n",
        Code::KeyO => "o",
        Code::KeyP => "p",
        Code::KeyQ => "q",
        Code::KeyR => "r",
        Code::KeyS => "s",
        Code::KeyT => "t",
        Code::KeyU => "u",
        Code::KeyV => "v",
        Code::KeyW => "w",
        Code::KeyX => "x",
        Code::KeyY => "y",
        Code::KeyZ => "z",
        Code::Digit0 => "0",
        Code::Digit1 => "1",
        Code::Digit2 => "2",
        Code::Digit3 => "3",
        Code::Digit4 => "4",
        Code::Digit5 => "5",
        Code::Digit6 => "6",
        Code::Digit7 => "7",
        Code::Digit8 => "8",
        Code::Digit9 => "9",
        Code::Minus => "minus",
        Code::Equal => "equal",
        Code::BracketLeft => "bracketleft",
        Code::BracketRight => "bracketright",
        Code::Backslash => "backslash",
        Code::Semicolon => "semicolon",
        Code::Quote => "apostrophe",
        Code::Backquote => "grave",
        Code::Comma => "comma",
        Code::Period => "period",
        Code::Slash => "slash",
        _ => return None,
    };
    Some(name.to_owned())
}

/// Whether a key is one that is held with others: on its own it is not yet a shortcut.
fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Shift
                | Named::Control
                | Named::Alt
                | Named::Super
                | Named::Meta
                | Named::Hyper
                | Named::AltGraph
                | Named::CapsLock
                | Named::NumLock
                | Named::ScrollLock
                | Named::Fn
                | Named::FnLock
                | Named::Symbol
                | Named::SymbolLock
        )
    )
}

/// What tells one stored version of a settings file from the next: when it was written,
/// its size, and which file it is (every save puts a new file in the old one's place).
/// The time alone does not: two saves can fall into the same tick of the clock.
type Stamp = Option<(SystemTime, u64, u64)>;

fn stamp_of(path: &Path) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    let details = std::fs::metadata(path).ok()?;
    Some((details.modified().ok()?, details.len(), details.ino()))
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[derive(Clone, Debug)]
pub struct Model {
    keyboard: Keyboard,
    shortcuts: Shortcuts,
    layouts: Vec<Layout>,
    /// The shortcuts of the system the page lists, in its order.
    listed: Vec<Action>,
    /// The shortcut that is waiting for new keys, and which wait this is: the answer of
    /// an earlier wait's clock is not this one's.
    recording: Option<Bound>,
    wait: u64,
    /// Why the keys that were pressed were not taken.
    refused: Option<String>,
    /// Why the last change was not stored, or what happened to a file that could not be
    /// read.
    problem: Option<String>,
    /// When the two files were last read or written here. Another window of Settings
    /// can have written since: a change is made to what is stored then, not to what
    /// this window read when it opened.
    shortcuts_stamp: Stamp,
    keyboard_stamp: Stamp,
    /// Whether the page shows design reference 33 instead of the system's state: nothing
    /// is stored then, and "Talk to Amity" is drawn as the reference has it.
    fixture: bool,
}

/// A key press as the page takes it while it waits for keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Pressed {
    /// The key itself, without what Shift makes of it.
    pub key: Key,
    /// What the key types with what is held.
    pub typed: Key,
    /// Its place on the keyboard.
    pub place: Physical,
    /// Whether it is a key of the number pad.
    pub number_pad: bool,
    pub modifiers: Modifiers,
}

#[derive(Clone, Debug)]
pub enum Message {
    Layout(Layout),
    RepeatRate(f32),
    RepeatDelay(f32),
    /// The keys of a shortcut were pressed: wait for its new keys, or stop waiting.
    Record(Bound),
    /// A key was pressed while the page waits for keys.
    Key(Pressed),
    /// The page lost the keyboard, or was left.
    StopRecording,
    /// The clock of wait number N ran out.
    RecordingOver(u64),
    AddCustom,
    CustomName(usize, String),
    CustomCommand(usize, String),
    RemoveCustom(usize),
    /// The switch of "Talk to Amity" in the design reference. Amity cannot listen yet.
    TalkToAmity,
}

impl Model {
    pub fn load(fixture: Option<&str>) -> Model {
        if fixture == Some("33") {
            return Model {
                keyboard: Keyboard::default(),
                shortcuts: Shortcuts::default(),
                layouts: layouts(Keyboard::COMMON_LAYOUT),
                listed: Action::SETTINGS_FIRST.to_vec(),
                recording: Some(Bound::Action(Action::SnapLayouts)),
                wait: 0,
                refused: None,
                problem: None,
                shortcuts_stamp: None,
                keyboard_stamp: None,
                fixture: true,
            };
        }
        let mut model = Model {
            keyboard: Keyboard::default(),
            shortcuts: Shortcuts::default(),
            layouts: Vec::new(),
            listed: Action::in_settings(),
            recording: None,
            wait: 0,
            refused: None,
            problem: None,
            shortcuts_stamp: None,
            keyboard_stamp: None,
            fixture: false,
        };
        model.read_shortcuts();
        model.read_keyboard();
        model.layouts = layouts(model.keyboard.layout().0);
        model
    }

    /// Whether the page waits for the new keys of a shortcut: it then wants every key
    /// press of the window.
    pub fn is_recording(&self) -> bool {
        self.recording.is_some() && !self.fixture
    }

    /// Says where a file went that could not be read.
    fn set_aside(&mut self, what: &str, aside: Option<std::path::PathBuf>) {
        if let Some(aside) = aside {
            self.problem = Some(format!(
                "The stored {what} could not be read. The file was kept as {}.",
                aside.display()
            ));
        }
    }

    /// Takes the shortcuts as they are stored. A file that cannot be read is kept aside,
    /// not written over by the next change.
    fn read_shortcuts(&mut self) {
        let (stored, aside) = Shortcuts::load_for_writing();
        self.shortcuts = stored.within_limits();
        // A pause that is over is not kept. One that still runs is another window's.
        if !self.shortcuts.paused(now()) {
            self.shortcuts.paused_until = None;
        }
        self.shortcuts_stamp = stamp_of(&Shortcuts::path());
        self.set_aside("shortcuts", aside);
        // The places of the user's own shortcuts can be others now.
        let gone =
            matches!(&self.recording, Some(Bound::Custom(index)) if *index >= self.shortcuts.custom.len());
        if gone {
            self.recording = None;
            self.refused = None;
        }
    }

    fn read_keyboard(&mut self) {
        let (stored, aside) = Keyboard::load_for_writing();
        self.keyboard = stored;
        self.keyboard_stamp = stamp_of(&Keyboard::path());
        self.set_aside("keyboard settings", aside);
    }

    /// Before a change: what another window of Settings stored since this one read or
    /// wrote is taken first, so that the change is made to it and does not undo it.
    fn refresh(&mut self) {
        if self.fixture {
            return;
        }
        if stamp_of(&Shortcuts::path()) != self.shortcuts_stamp {
            self.read_shortcuts();
        }
        if stamp_of(&Keyboard::path()) != self.keyboard_stamp {
            self.read_keyboard();
        }
    }

    fn store_keyboard(&mut self) {
        if !self.fixture {
            self.problem = self
                .keyboard
                .save()
                .err()
                .map(|error| format!("The setting was not saved: {error}"));
            self.keyboard_stamp = stamp_of(&Keyboard::path());
        }
    }

    fn store_shortcuts(&mut self) {
        if !self.fixture {
            self.problem = self
                .shortcuts
                .save()
                .err()
                .map(|error| format!("The shortcuts were not saved: {error}"));
            self.shortcuts_stamp = stamp_of(&Shortcuts::path());
        }
    }

    /// Stops waiting for keys and turns the system's shortcuts back on. Only a wait of
    /// this window's: a pause that is stored while nothing waits here is another
    /// window's, and ends by itself if that window is gone.
    fn stop_recording(&mut self) {
        if self.recording.take().is_some() {
            self.refused = None;
            self.shortcuts.paused_until = None;
            self.store_shortcuts();
        }
    }

    /// What the page shows of itself, for the tests that press and type at it: which
    /// shortcut waits for keys, why keys were refused, and what went wrong.
    pub fn state(&self) -> serde_json::Value {
        let waiting = self.recording.as_ref().map(|bound| match bound {
            Bound::Action(action) => action.settings_label().to_owned(),
            Bound::Custom(index) => format!("custom {index}"),
        });
        serde_json::json!({
            "waiting_for_keys": waiting,
            "refused": self.refused,
            "problem": self.problem,
            "layout": self.keyboard.layout().0,
            "listed": self.listed.len(),
            "custom": self.shortcuts.custom.len(),
        })
    }

    /// The keys a shortcut has now.
    fn keys_of(&self, bound: &Bound) -> Option<Chord> {
        match bound {
            Bound::Action(action) => Some(self.shortcuts.chord(*action)),
            Bound::Custom(index) => self.shortcuts.custom.get(*index)?.keys.clone(),
        }
    }

    /// What has keys, by the name it has on this page: "“Open Amity”".
    fn name_of(&self, holder: &Bound) -> String {
        let name = match holder {
            Bound::Action(action) => action.settings_label().to_owned(),
            Bound::Custom(index) => self
                .shortcuts
                .custom
                .get(*index)
                .map(|shortcut| shortcut.name.trim().to_owned())
                .unwrap_or_default(),
        };
        if name.is_empty() {
            "another shortcut".to_owned()
        } else {
            format!("“{name}”")
        }
    }

    /// Takes the keys that were pressed for the shortcut that waits, or says why not.
    fn take_keys(&mut self, pressed: &Pressed) {
        let Some(bound) = self.recording.clone() else {
            return;
        };
        let Pressed {
            key,
            typed,
            modifiers,
            ..
        } = pressed;
        if *key == Key::Named(Named::Escape) && modifiers.is_empty() {
            return self.stop_recording();
        }
        // A modifier key by itself: the keys are not all down yet.
        if is_modifier(key) {
            return;
        }
        // The compositor does not take a key of the number pad for the key of the same
        // name elsewhere, and the toolkit does not tell them apart by name.
        if pressed.number_pad {
            self.refused = Some("Keys of the number pad cannot be part of a shortcut.".to_owned());
            return;
        }
        let other_script = matches!(key, Key::Character(character) if !character.is_ascii());
        let name = if other_script {
            us_key_at(&pressed.place)
        } else {
            key_name(key)
        };
        let Some(key) = name else {
            self.refused = Some("That key cannot be part of a shortcut.".to_owned());
            return;
        };
        let chord = Chord {
            logo: modifiers.logo(),
            ctrl: modifiers.control(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            key,
        };
        let shown = chord.caps().join(" + ");
        if !(chord.logo || chord.ctrl || chord.alt) {
            self.refused = Some(format!("{shown} is typing. Add Super, Ctrl or Alt."));
            return;
        }
        // Keys the compositor keeps for itself would never reach a shortcut.
        if let Some(kept) = chord.fixed() {
            self.refused = Some(format!("{shown} is used by “{kept}”"));
            return;
        }
        if let Some(holder) = self.shortcuts.holder(&chord, &bound) {
            self.refused = Some(format!("{shown} is used by {}", self.name_of(&holder)));
            return;
        }
        // Where Shift makes another key of the key on this keyboard ("/" is Shift+7 on
        // a German one), the same press is also that key without Shift, and a shortcut
        // that has it would be hidden behind this one.
        let other_key = key_name(typed).filter(|name| chord.shift && *name != chord.key);
        if let Some(other_key) = other_key {
            let also = Chord {
                shift: false,
                key: other_key,
                ..chord.clone()
            };
            if let Some(holder) = self.shortcuts.holder(&also, &bound) {
                self.refused = Some(format!(
                    "{shown} is {} on this keyboard, which is used by {}",
                    also.caps().join(" + "),
                    self.name_of(&holder)
                ));
                return;
            }
        }
        match &bound {
            Bound::Action(action) => self.shortcuts.set(*action, chord),
            Bound::Custom(index) => {
                if let Some(shortcut) = self.shortcuts.custom.get_mut(*index) {
                    shortcut.keys = Some(chord);
                }
            }
        }
        // The keys are stored and the pause lifted in one write.
        self.recording = None;
        self.refused = None;
        self.shortcuts.paused_until = None;
        self.store_shortcuts();
    }

    /// Changes the keyboard's settings and stores them if they are other ones now: a
    /// slider that is dragged reports every move of the pointer.
    fn change_keyboard(&mut self, change: impl FnOnce(&mut Keyboard)) {
        let before = self.keyboard.clone();
        change(&mut self.keyboard);
        if self.keyboard != before {
            self.store_keyboard();
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.refresh();
        match message {
            Message::Layout(layout) => self.change_keyboard(|keyboard| {
                keyboard.layout = layout.name;
                keyboard.variant = None;
            }),
            Message::RepeatRate(fraction) => {
                self.change_keyboard(|keyboard| keyboard.set_rate_fraction(fraction));
            }
            Message::RepeatDelay(fraction) => {
                self.change_keyboard(|keyboard| keyboard.set_delay_fraction(fraction));
            }
            Message::Record(bound) => {
                // A design fixture is looked at, not acted on.
                if self.fixture {
                    return Task::none();
                }
                // A second press on the same keys stops the wait.
                if self.recording.as_ref() == Some(&bound) {
                    self.stop_recording();
                    return Task::none();
                }
                self.recording = Some(bound);
                self.refused = None;
                self.wait += 1;
                self.shortcuts.pause(now(), RECORD_SECONDS);
                self.store_shortcuts();
                let wait = self.wait;
                return on_worker(
                    move || {
                        std::thread::sleep(Duration::from_secs(RECORD_SECONDS));
                        wait
                    },
                    Message::RecordingOver,
                );
            }
            Message::Key(pressed) => {
                if self.is_recording() {
                    self.take_keys(&pressed);
                }
            }
            Message::StopRecording => self.stop_recording(),
            Message::RecordingOver(wait) => {
                if wait == self.wait {
                    self.stop_recording();
                }
            }
            Message::AddCustom => {
                if !self.fixture && self.shortcuts.custom.len() < Shortcuts::CUSTOM_LIMIT {
                    self.stop_recording();
                    self.shortcuts.custom.push(CustomShortcut::default());
                    self.store_shortcuts();
                }
            }
            Message::CustomName(index, name) => {
                if let Some(shortcut) = self.shortcuts.custom.get_mut(index) {
                    shortcut.name = name.chars().take(Shortcuts::NAME_LIMIT).collect();
                    self.store_shortcuts();
                }
            }
            Message::CustomCommand(index, command) => {
                if let Some(shortcut) = self.shortcuts.custom.get_mut(index) {
                    shortcut.command = command.chars().take(Shortcuts::COMMAND_LIMIT).collect();
                    self.store_shortcuts();
                }
            }
            Message::RemoveCustom(index) => {
                if index < self.shortcuts.custom.len() {
                    // The places of the shortcuts after it change: nothing waits for keys.
                    self.stop_recording();
                    self.shortcuts.custom.remove(index);
                    self.store_shortcuts();
                }
            }
            Message::TalkToAmity => {}
        }
        Task::none()
    }
}

/// A wash of the text colour at `percent`.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// A key cap: 25 high, as wide as its text and 9 at each side with its border. Its text
/// is in regular weight here (in medium on the shortcut sheet).
fn cap<'a>(text: &str) -> Element<'a, Message> {
    let fill = over(8);
    container(
        label(text.to_owned(), typography::CAPTION.weight(400).size(12.0, 16.0))
            .color(Color::from_rgb8(0xE4, 0xE1, 0xF7))
            .wrapping(Wrapping::None)
            .nudge(-0.5),
    )
    .height(25)
    .padding(Padding::from([0.0, 9.0]))
    .align_y(Vertical::Center)
    .style(move |_| {
        panel(
            fill,
            Color {
                a: 0.125,
                ..theme::text()
            },
            5.5,
        )
    })
    .into()
}

/// The keys of a shortcut, in the box that is pressed to give it new ones. While it
/// waits for them the box is outlined in the accent and has the focus halo.
fn keys<'a>(caps: Option<Vec<String>>, bound: Bound, recording: bool) -> Element<'a, Message> {
    let content: Element<'a, Message> = match caps {
        Some(caps) => {
            let mut line = row![].spacing(4).align_y(Alignment::Center);
            for text in &caps {
                line = line.push(cap(text));
            }
            line.into()
        }
        None => {
            container(label("Set keys", typography::CAPTION.size(12.0, 16.0)).color(theme::accent_soft()))
                .height(25)
                .padding(Padding::from([0.0, 4.0]))
                .align_y(Vertical::Center)
                .into()
        }
    };
    let slot = pressable(content)
        .padding(5)
        .on_press(Message::Record(bound))
        .style(move |status| {
            if recording {
                Appearance::clear(8.0).border(theme::accent_mid(), 1.0)
            } else if status.hovered || status.pressed {
                Appearance::filled(over(5), 8.0)
            } else {
                Appearance::clear(8.0)
            }
        });
    let halo = if recording {
        Color {
            a: 0.20,
            ..theme::accent_color()
        }
    } else {
        Color::TRANSPARENT
    };
    container(slot)
        .padding(3)
        .style(move |_| container::Style {
            border: Border {
                color: halo,
                width: 3.0,
                radius: 11.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// What stands left of the keys while they are waited for: the invitation, or why the
/// keys that were pressed were not taken.
fn hint<'a>(model: &Model) -> Element<'a, Message> {
    let (text, color) = match &model.refused {
        Some(refused) => (refused.clone(), theme::warning()),
        None => ("Press new keys…".to_owned(), theme::accent_soft()),
    };
    label(text, typography::SMALL.size(12.0, 16.0))
        .color(color)
        .wrapping(Wrapping::None)
        .nudge(-0.5)
        .into()
}

/// The fill of the row whose shortcut waits for keys, with the card's corners where the
/// row is the card's first or last.
fn highlight(first: bool, last: bool) -> container::Style {
    let corner = |rounded: bool| if rounded { 13.0 } else { 0.0 };
    container::Style {
        background: Some(Background::Color(Color {
            a: 0.075,
            ..theme::accent_color()
        })),
        border: Border {
            radius: border::Radius {
                top_left: corner(first),
                top_right: corner(first),
                bottom_right: corner(last),
                bottom_left: corner(last),
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The name of a shortcut, in regular weight, and under it what is to be said about it.
fn shortcut_name<'a>(name: &str, note: Option<&str>) -> Element<'a, Message> {
    let mut text = column![label(name.to_owned(), typography::BODY.size(14.0, 19.6))
        .color(theme::text())
        .nudge(-0.25)];
    if let Some(note) = note {
        text = text.push(label(note.to_owned(), typography::SMALL.size(13.0, 18.2)).color(theme::muted()));
    }
    text.into()
}

/// A row of the list of shortcuts: what stands at its left, and its keys.
fn shortcut_row<'a>(
    model: &Model,
    left: Element<'a, Message>,
    bound: Bound,
    place: (bool, bool),
    after: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let recording = model.recording.as_ref() == Some(&bound);
    let caps = model.keys_of(&bound).map(|chord| chord.caps());
    let mut line = row![left, space().width(Length::Fill)].align_y(Alignment::Center);
    if recording {
        line = line.push(hint(model)).push(space().width(13));
    }
    line = line.push(keys(caps, bound, recording));
    if let Some(after) = after {
        line = line.push(space().width(4)).push(after);
    }
    container(line)
        .width(Length::Fill)
        .height(57)
        .padding(Padding {
            left: 18.0,
            right: 15.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .style(move |_| {
            if recording {
                highlight(place.0, place.1)
            } else {
                container::Style::default()
            }
        })
        .into()
}

/// The fields of a shortcut the user added: its name and the command it runs.
fn custom_fields<'a>(index: usize, shortcut: &CustomShortcut) -> Element<'a, Message> {
    let style = typography::BODY.size(14.0, 20.0);
    let field = |placeholder: &str, value: &str| {
        text_input(placeholder, value)
            .font(font(style))
            .size(style.size)
            .padding(Padding::from([6.0, 10.0]))
            .style(|_, status| field_style(status))
    };
    row![
        field("Name", &shortcut.name)
            .on_input(move |name| Message::CustomName(index, name))
            .width(170),
        field("Command to run", &shortcut.command)
            .on_input(move |command| Message::CustomCommand(index, command))
            .width(300),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// A slider of the keyboard's repeat between the words for its two ends, 12 apart: each
/// word with the whole width the reference gives it, so that the track begins and ends on
/// a pixel. The whole is 604 wide: its left edge is the same in both rows.
fn repeat_slider<'a>(
    low: (&'static str, f32),
    high: (&'static str, f32),
    fraction: f32,
    changed: fn(f32) -> Message,
) -> Element<'a, Message> {
    let word = |(text, width): (&'static str, f32), side: Horizontal| {
        container(
            label(text, typography::SMALL.size(12.0, 16.0))
                .color(theme::muted())
                .wrapping(Wrapping::None)
                .nudge(-0.5),
        )
        .width(width)
        .align_x(side)
    };
    let slider = amity_ui::slider::slider(fraction, changed)
        .thickness(8.0)
        .fill(theme::accent_soft())
        .knob(Color::WHITE)
        .step(0.025);
    // Half a pixel below the middle of its row, as the reference has it.
    container(
        row![word(low, Horizontal::Left), slider, word(high, Horizontal::Right)]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(604)
    .padding(Padding {
        top: 1.0,
        ..Padding::ZERO
    })
    .into()
}

/// The title of a setting and, under it, its description: as `rows::row_text`, half a
/// pixel higher, where this page's reference has its text.
fn titles<'a>(title: &str, description: Option<&str>) -> Element<'a, Message> {
    let mut text = column![label(title.to_owned(), typography::LABEL.size(14.0, 19.6))
        .color(theme::text())
        .nudge(-0.5)];
    if let Some(description) = description {
        text = text.push(
            label(description.to_owned(), typography::SMALL.size(13.0, 18.2))
                .color(theme::muted())
                .nudge(-0.5),
        );
    }
    text.into()
}

/// A control half a pixel below the middle of its row: where the reference has a control
/// of even height in a row of odd height.
fn lowered<'a>(control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(control)
        .padding(Padding {
            top: 1.0,
            ..Padding::ZERO
        })
        .into()
}

/// A row of the keyboard's card: its text at the left, its control at the right.
fn setting_row<'a>(
    text: Element<'a, Message>,
    control: Element<'a, Message>,
    height: f32,
) -> Element<'a, Message> {
    container(row![text, space().width(Length::Fill), control].align_y(Alignment::Center))
        .width(Length::Fill)
        .height(height)
        .padding(Padding {
            left: 18.0,
            right: 18.0,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let keyboard = &model.keyboard;
    let chosen = model
        .layouts
        .iter()
        .find(|layout| layout.name == keyboard.layout().0)
        .cloned();
    let keyboard_card = card(rows([
        setting_row(
            titles(
                "Keyboard layout",
                Some("Switch layouts with Super + Shift + Space"),
            ),
            // Half a pixel less at the left and a wider gap than the usual dropdown has.
            lowered(dropdown_with(
                DropdownLook {
                    left: 12.5,
                    spacing: 6.8,
                    ..DropdownLook::default()
                },
                &model.layouts,
                chosen,
                Message::Layout,
            )),
            63.0,
        ),
        setting_row(
            titles("Key repeat rate", None),
            repeat_slider(
                ("Slow", 27.0),
                ("Fast", 24.0),
                keyboard.rate_fraction(),
                Message::RepeatRate,
            ),
            45.0,
        ),
        setting_row(
            titles("Delay before repeat", None),
            repeat_slider(
                ("Short", 31.0),
                ("Long", 28.0),
                keyboard.delay_fraction(),
                Message::RepeatDelay,
            ),
            45.0,
        ),
    ]))
    .width(Length::Fill);

    // 174 wide: a width that follows the label would not be a whole number.
    let add = pressable(
        row![
            icon(Icon::Plus, 14.0, theme::accent_soft()),
            space().width(5.7),
            label("Add custom shortcut", typography::BUTTON.weight(400)).color(theme::text()),
        ]
        .align_y(Alignment::Center),
    )
    .width(174)
    .height(34)
    .padding(Padding {
        left: 13.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .on_press_maybe((model.shortcuts.custom.len() < Shortcuts::CUSTOM_LIMIT).then_some(Message::AddCustom))
    .style(|status| {
        amity_ui::controls::button_appearance(
            amity_ui::controls::ButtonKind::Secondary,
            radius::SMALL,
            status,
        )
    });
    let heading = row![section("Shortcuts"), space().width(Length::Fill), add]
        .align_y(Alignment::Center)
        .height(34);

    let count = model.listed.len() + model.shortcuts.custom.len();
    let mut list: Vec<Element<'_, Message>> = Vec::with_capacity(count);
    for (index, action) in model.listed.iter().enumerate() {
        // What the system does not do yet is said: its keys can be chosen already.
        let note = (!action.available() && !model.fixture).then_some("Not available yet");
        list.push(shortcut_row(
            model,
            shortcut_name(action.settings_label(), note),
            Bound::Action(*action),
            (index == 0, index + 1 == count),
            None,
        ));
    }
    for (index, shortcut) in model.shortcuts.custom.iter().enumerate() {
        let remove = pressable(icon(Icon::X, 14.0, theme::muted()))
            .width(28)
            .height(28)
            .center()
            .on_press(Message::RemoveCustom(index))
            .style(|status| {
                if status.hovered || status.pressed {
                    Appearance::filled(over(8), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            });
        let place = model.listed.len() + index;
        list.push(shortcut_row(
            model,
            custom_fields(index, shortcut),
            Bound::Custom(index),
            (place == 0, place + 1 == count),
            Some(remove.into()),
        ));
    }
    let shortcuts = card(rows(list)).width(Length::Fill);

    // Amity cannot listen yet: outside the design reference the switch is off and cannot
    // be turned on.
    let (talk_note, talk_switch) = if model.fixture {
        (
            "Hold this key and speak. Release to send.",
            switch(true).on_press(Message::TalkToAmity),
        )
    } else {
        ("Not available yet: Amity cannot listen.", switch(false))
    };
    // A card with a border of the accent, like the other places where Amity is spoken to.
    let talk_edge = Color {
        a: 0.30,
        ..theme::accent_mid()
    };
    let talk = container(
        row![
            emblem(25.0),
            space().width(17.5),
            titles("Talk to Amity", Some(talk_note)),
            space().width(Length::Fill),
            cap("Right Alt"),
            space().width(21),
            lowered(talk_switch),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(65)
    .padding(Padding {
        left: 20.5,
        right: 19.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .style(move |_| panel(theme::raised(), talk_edge, radius::CARD));

    let mut page = column![
        container(crate::page_title("Keyboard & shortcuts")).height(36),
        space().height(22),
        keyboard_card,
        space().height(22),
        heading,
        space().height(10),
        shortcuts,
        space().height(22),
        talk,
    ];
    if let Some(problem) = &model.problem {
        page = page
            .push(space().height(12))
            .push(label(problem.clone(), typography::SMALL).color(theme::danger()));
    }
    page.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page as in a session, storing nothing.
    fn page() -> Model {
        let mut model = Model::load(Some("33"));
        model.listed = Action::in_settings();
        model.recording = None;
        model
    }

    /// A press of a key that types what it is, at a place that says nothing: the place
    /// matters only for a key of another script.
    fn pressed(key: Key, modifiers: Modifiers) -> Pressed {
        Pressed {
            typed: key.clone(),
            key,
            place: Physical::Code(Code::F24),
            number_pad: false,
            modifiers,
        }
    }

    /// What the page does with a key while it waits, without the session's files.
    fn press(model: &mut Model, key: Key, modifiers: Modifiers) {
        model.take_keys(&pressed(key, modifiers));
    }

    /// A press of the key at a place of the keyboard.
    fn press_at(model: &mut Model, key: Key, place: Code, modifiers: Modifiers) {
        model.take_keys(&Pressed {
            place: Physical::Code(place),
            ..pressed(key, modifiers)
        });
    }

    fn character(text: &str) -> Key {
        Key::Character(text.into())
    }

    /// A settings folder of the test's own. The folder is the process's, so the tests
    /// that store settings take their turns.
    fn settings_folder(name: &str) -> (std::sync::MutexGuard<'static, ()>, std::path::PathBuf) {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let folder = std::env::temp_dir().join(format!("amity-settings-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::env::set_var(amity_config::DIR_ENV, &folder);
        (turn, folder)
    }

    #[test]
    fn layouts_come_from_the_systems_list() {
        let list =
            "! model\n  pc105  Generic 105-key PC\n\n! layout\n  custom  A user-defined custom Layout\n  \
                    us   English (US)\n  de   German\n  cz   Czech\n\n! variant\n  \
                    nodeadkeys  de: German (no dead keys)\n";
        let found = layouts_in(list);
        let titles: Vec<&str> = found.iter().map(|layout| layout.title.as_str()).collect();
        assert_eq!(titles, ["Czech", "English (US)", "German"]);
        assert_eq!(found[2].name, "de");
        assert!(layouts_in("no list at all").is_empty());
        // The common layout and the one in use are always offered.
        let offered = layouts("zz-unknown");
        assert!(offered.iter().any(|layout| layout.name == "us"));
        assert!(offered.iter().any(|layout| layout.name == "zz-unknown"));
    }

    #[test]
    fn keys_are_named_as_shortcuts_name_them() {
        assert_eq!(key_name(&character("s")).as_deref(), Some("s"));
        assert_eq!(key_name(&character("/")).as_deref(), Some("slash"));
        assert_eq!(key_name(&Key::Named(Named::Space)).as_deref(), Some("space"));
        assert_eq!(key_name(&Key::Named(Named::ArrowLeft)).as_deref(), Some("Left"));
        assert_eq!(key_name(&Key::Named(Named::F5)).as_deref(), Some("F5"));
        // A modifier key by itself is not a key of a shortcut.
        assert_eq!(key_name(&Key::Named(Named::Shift)), None);
        assert_eq!(key_name(&Key::Named(Named::Super)), None);
        assert_eq!(key_name(&Key::Unidentified), None);
    }

    #[test]
    fn new_keys_are_taken_or_refused_with_the_reason() {
        let mut model = page();
        let snap = Bound::Action(Action::SnapLayouts);
        model.recording = Some(snap.clone());

        // A modifier alone: still waiting.
        press(&mut model, Key::Named(Named::Super), Modifiers::LOGO);
        assert!(model.recording.is_some() && model.refused.is_none());
        // Keys without Super, Ctrl or Alt would be typing.
        press(&mut model, character("z"), Modifiers::SHIFT);
        assert!(model.recording.is_some());
        assert!(model
            .refused
            .as_deref()
            .unwrap()
            .contains("Add Super, Ctrl or Alt"));
        // Keys that are taken, also by a shortcut that is not built yet.
        press(&mut model, Key::Named(Named::Space), Modifiers::LOGO);
        assert_eq!(
            model.refused.as_deref(),
            Some("Super + Space is used by “Open Amity”")
        );
        press(&mut model, character("l"), Modifiers::LOGO);
        assert_eq!(
            model.refused.as_deref(),
            Some("Super + L is used by “Lock screen”")
        );
        // Free keys are taken, and the wait is over.
        press(&mut model, character("y"), Modifiers::LOGO | Modifiers::SHIFT);
        assert!(model.recording.is_none() && model.refused.is_none());
        assert_eq!(
            model.shortcuts.chord(Action::SnapLayouts).to_string(),
            "super+shift+y"
        );
        assert!(model.shortcuts.paused_until.is_none());

        // Its own keys again: nothing is stored for it.
        model.recording = Some(snap);
        press(&mut model, character("z"), Modifiers::LOGO);
        assert!(model.shortcuts.keys.is_empty());

        // Escape gives up and changes nothing.
        model.recording = Some(Bound::Action(Action::AskAmity));
        press(&mut model, Key::Named(Named::Escape), Modifiers::empty());
        assert!(model.recording.is_none());
        assert_eq!(model.shortcuts.chord(Action::AskAmity).to_string(), "super+space");
    }

    #[test]
    fn a_key_of_another_script_is_taken_as_the_key_english_has_there() {
        let mut model = page();
        // A Russian layout: the key at the place of A gives a Cyrillic letter. The
        // compositor matches it as "a", so that is what is stored.
        model.recording = Some(Bound::Action(Action::SnapLayouts));
        press_at(
            &mut model,
            character("ф"),
            Code::KeyA,
            Modifiers::LOGO | Modifiers::SHIFT,
        );
        assert_eq!(
            model.shortcuts.chord(Action::SnapLayouts).to_string(),
            "super+shift+a"
        );
        // A French layout: the key at the place of 2 gives "é".
        model.recording = Some(Bound::Action(Action::SnapLayouts));
        press_at(&mut model, character("é"), Code::Digit2, Modifiers::LOGO);
        assert_eq!(model.shortcuts.chord(Action::SnapLayouts).to_string(), "super+2");
        // A Latin letter is taken as the layout has it, wherever it is: "a" on a French
        // keyboard is at the place of Q.
        model.recording = Some(Bound::Action(Action::SnapLayouts));
        press_at(
            &mut model,
            character("a"),
            Code::KeyQ,
            Modifiers::CTRL | Modifiers::ALT,
        );
        assert_eq!(
            model.shortcuts.chord(Action::SnapLayouts).to_string(),
            "ctrl+alt+a"
        );

        // A key no shortcut can be written with is said to be one, and the wait goes on.
        model.recording = Some(Bound::Action(Action::SnapLayouts));
        press_at(&mut model, character("#"), Code::Backslash, Modifiers::LOGO);
        assert_eq!(
            model.refused.as_deref(),
            Some("That key cannot be part of a shortcut.")
        );
        press_at(&mut model, character("ß"), Code::IntlBackslash, Modifiers::LOGO);
        assert!(model.recording.is_some() && model.refused.is_some());
        press_at(
            &mut model,
            Key::Named(Named::MediaPlay),
            Code::MediaPlayPause,
            Modifiers::LOGO,
        );
        assert!(model.recording.is_some() && model.refused.is_some());
        assert_eq!(us_key_at(&Physical::Code(Code::Slash)).as_deref(), Some("slash"));
        assert_eq!(us_key_at(&Physical::Code(Code::F5)), None);
    }

    #[test]
    fn keys_that_could_never_do_what_they_say_are_refused() {
        let mut model = page();
        let snap = Bound::Action(Action::SnapLayouts);
        model.recording = Some(snap.clone());

        // The number pad's Enter is not the Enter key for the compositor, and the toolkit
        // names both the same.
        model.take_keys(&Pressed {
            number_pad: true,
            ..pressed(Key::Named(Named::Enter), Modifiers::LOGO)
        });
        assert_eq!(
            model.refused.as_deref(),
            Some("Keys of the number pad cannot be part of a shortcut.")
        );
        // The window switcher and the text consoles keep their keys.
        press(
            &mut model,
            Key::Named(Named::Tab),
            Modifiers::ALT | Modifiers::SHIFT,
        );
        assert_eq!(
            model.refused.as_deref(),
            Some("Alt + Shift + Tab is used by “Switch windows”")
        );
        press(
            &mut model,
            Key::Named(Named::F5),
            Modifiers::CTRL | Modifiers::ALT,
        );
        assert_eq!(
            model.refused.as_deref(),
            Some("Ctrl + Alt + F5 is used by “Text consoles”")
        );
        assert!(model.recording.is_some() && model.shortcuts.keys.is_empty());

        // A German keyboard: "/" is Shift+7, so Super+Shift+7 is the same press as the
        // shortcut sheet's Super+/ and would hide it.
        let on_german = Pressed {
            typed: character("/"),
            ..pressed(character("7"), Modifiers::LOGO | Modifiers::SHIFT)
        };
        model.take_keys(&on_german);
        assert_eq!(
            model.refused.as_deref(),
            Some("Super + Shift + 7 is Super + / on this keyboard, which is used by “Shortcut sheet”")
        );
        assert!(model.recording.is_some());
        // The sheet itself can have them: they are its own press.
        model.recording = Some(Bound::Action(Action::ShortcutSheet));
        model.take_keys(&on_german);
        assert_eq!(
            model.shortcuts.chord(Action::ShortcutSheet).to_string(),
            "super+shift+7"
        );
        // On an English keyboard Shift+7 types "&", which is no other shortcut's key.
        model.recording = Some(snap);
        model.take_keys(&Pressed {
            typed: character("&"),
            ..pressed(character("8"), Modifiers::LOGO | Modifiers::SHIFT)
        });
        assert_eq!(
            model.shortcuts.chord(Action::SnapLayouts).to_string(),
            "super+shift+8"
        );
    }

    #[test]
    fn a_change_is_made_to_what_another_window_stored() {
        let (_turn, folder) = settings_folder("windows");
        let mut first = Model::load(None);
        let mut second = Model::load(None);

        // The first window gives Open Amity other keys.
        let _ = first.update(Message::Record(Bound::Action(Action::AskAmity)));
        assert!(Shortcuts::load().paused(now()));
        let _ = first.update(Message::Key(pressed(character("g"), Modifiers::LOGO)));
        assert_eq!(Shortcuts::load().chord(Action::AskAmity).to_string(), "super+g");

        // The second, which read the settings before that, adds a shortcut: the keys of
        // the first are still there.
        let _ = second.update(Message::AddCustom);
        let _ = second.update(Message::CustomName(0, "Notes".to_owned()));
        let stored = Shortcuts::load();
        assert_eq!(stored.chord(Action::AskAmity).to_string(), "super+g");
        assert_eq!(stored.custom.len(), 1);

        // While the first waits for keys again, a change in the second does not end its
        // wait: the system's shortcuts stay off.
        let _ = first.update(Message::Record(Bound::Action(Action::Overview)));
        let _ = second.update(Message::CustomCommand(0, "notes".to_owned()));
        let _ = second.update(Message::RepeatRate(0.5));
        let stored = Shortcuts::load();
        assert!(stored.paused(now()), "the first window still waits");
        assert_eq!(stored.custom[0].command, "notes");
        // And the first, when its keys come, keeps what the second stored meanwhile.
        let _ = first.update(Message::Key(pressed(character("y"), Modifiers::LOGO)));
        let stored = Shortcuts::load();
        assert_eq!(stored.chord(Action::Overview).to_string(), "super+y");
        assert_eq!(stored.custom[0].name, "Notes");
        assert!(stored.paused_until.is_none());
        assert_eq!(Keyboard::load().repeat_rate, 22);

        // The same value again is not written again.
        let before = std::fs::metadata(folder.join("keyboard.json"))
            .unwrap()
            .modified()
            .unwrap();
        std::thread::sleep(Duration::from_millis(30));
        let _ = second.update(Message::RepeatRate(0.5));
        let after = std::fs::metadata(folder.join("keyboard.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn stored_shortcuts_that_cannot_be_read_are_kept_aside() {
        let (_turn, folder) = settings_folder("broken");
        // One entry that is no keys: the file as a whole cannot be read.
        let broken = r#"{ "keys": { "ask_amity": "hyper+x" }, "custom": [ { "name": "Notes", "command": "notes" } ] }"#;
        std::fs::write(folder.join("shortcuts.json"), broken).unwrap();
        let mut model = Model::load(None);
        assert!(model
            .problem
            .as_deref()
            .is_some_and(|problem| problem.contains("shortcuts.json.bad")));
        assert!(model.shortcuts.custom.is_empty());
        // The next change is stored, and what was there is not lost with it.
        let _ = model.update(Message::AddCustom);
        assert_eq!(Shortcuts::load().custom.len(), 1);
        assert_eq!(
            std::fs::read_to_string(folder.join("shortcuts.json.bad")).unwrap(),
            broken
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_users_own_shortcuts_are_added_named_and_removed() {
        let mut model = page();
        // The page of the design reference stores nothing and adds nothing.
        let _ = model.update(Message::AddCustom);
        assert!(model.shortcuts.custom.is_empty());

        model.shortcuts.custom.push(CustomShortcut::default());
        model.shortcuts.custom.push(CustomShortcut::default());
        let _ = model.update(Message::CustomName(1, "n".repeat(Shortcuts::NAME_LIMIT + 10)));
        let _ = model.update(Message::CustomCommand(1, "notes --new".to_owned()));
        assert_eq!(model.shortcuts.custom[1].name.len(), Shortcuts::NAME_LIMIT);
        assert_eq!(model.shortcuts.custom[1].command, "notes --new");

        model.recording = Some(Bound::Custom(1));
        press(&mut model, character("n"), Modifiers::LOGO | Modifiers::SHIFT);
        assert_eq!(
            model.shortcuts.custom[1]
                .keys
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("super+shift+n")
        );
        // The same keys for another are refused, by the first one's name.
        model.recording = Some(Bound::Custom(0));
        press(&mut model, character("n"), Modifiers::LOGO | Modifiers::SHIFT);
        assert!(model
            .refused
            .as_deref()
            .unwrap()
            .contains(&"n".repeat(Shortcuts::NAME_LIMIT)));

        // Removing one ends a wait: the places of the others change.
        let _ = model.update(Message::RemoveCustom(0));
        assert!(model.recording.is_none());
        assert_eq!(model.shortcuts.custom.len(), 1);
        assert_eq!(model.shortcuts.custom[0].command, "notes --new");
        let _ = model.update(Message::RemoveCustom(7));
        assert_eq!(model.shortcuts.custom.len(), 1);
    }

    #[test]
    fn the_clock_of_an_earlier_wait_does_not_end_this_one() {
        let mut model = page();
        model.recording = Some(Bound::Action(Action::AskAmity));
        model.wait = 3;
        let _ = model.update(Message::RecordingOver(2));
        assert!(model.recording.is_some());
        let _ = model.update(Message::RecordingOver(3));
        assert!(model.recording.is_none());
    }
}
