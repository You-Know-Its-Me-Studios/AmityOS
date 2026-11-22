//! The keyboard shortcuts the compositor acts on, and the keyboard's own settings, as
//! the user has them (`amity_config::shortcuts`, `amity_config::Keyboard`; Settings >
//! Keyboard & shortcuts, design screenshot 33).
//!
//! Both are read from their files when the compositor starts and again when a file
//! changes. Nothing watches the files: they are looked at when a key is pressed, at most
//! ten times a second, which is when a change first matters.
//!
//! While Settings waits for the new keys of a shortcut it asks, in the shortcuts' file,
//! for the shortcuts to be off for a few seconds: the keys then reach Settings, also
//! those that are taken. The virtual terminals, the power key and the window switcher
//! stay on.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use amity_config::{
    shortcuts::{Action, Bound, Shortcuts},
    Keyboard, Settings as _,
};
use smithay::input::keyboard::{Keysym, ModifiersState};

use crate::{input_handler::KeyAction, layout::Tiling};

/// How often the settings' files are looked at: shorter than the time between a press in
/// Settings and the first key after it.
const LOOK: Duration = Duration::from_millis(100);

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// A chord and what the compositor does on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Binding {
    logo: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: Keysym,
    action: KeyAction,
}

/// What the compositor does for something that has keys. `None` for what it leaves to
/// others: the window switcher is matched by itself, because it also takes Shift and
/// works for as long as its modifier is held.
fn key_action(bound: &Bound) -> Option<KeyAction> {
    Some(match bound {
        Bound::Action(Action::AskAmity) => KeyAction::ToggleLauncher,
        Bound::Action(Action::ShortcutSheet) => KeyAction::ShortcutSheet,
        Bound::Action(Action::Settings) => KeyAction::OpenSettings,
        Bound::Action(Action::ControlCenter) => KeyAction::ControlCenter,
        Bound::Action(Action::OpenTerminal) => KeyAction::OpenTerminal,
        Bound::Action(Action::PowerDialog) => KeyAction::PowerDialog,
        Bound::Action(Action::SnapLeft) => KeyAction::Snap(Tiling::Left),
        Bound::Action(Action::SnapRight) => KeyAction::Snap(Tiling::Right),
        Bound::Action(Action::Maximize) => KeyAction::ToggleMaximize,
        Bound::Action(Action::Restore) => KeyAction::Restore,
        Bound::Action(Action::CloseWindow) => KeyAction::CloseWindow,
        Bound::Action(Action::SwitchLayout) => KeyAction::NextLayout,
        Bound::Action(Action::Overview) => KeyAction::Overview,
        Bound::Action(Action::NextWorkspace) => KeyAction::StepWorkspace(1),
        Bound::Action(Action::PreviousWorkspace) => KeyAction::StepWorkspace(-1),
        Bound::Action(Action::SnapLayouts) => KeyAction::SnapLayouts,
        Bound::Action(Action::Screenshot) => KeyAction::Screenshot,
        Bound::Action(Action::LockScreen) => KeyAction::Lock,
        // The user's own shortcuts are numbered where the bindings are put together.
        Bound::Action(_) | Bound::Custom(_) => return None,
    })
}

/// The symbol of a key by its xkb name, as chords name keys.
fn keysym(name: &str) -> Option<Keysym> {
    let symbol = xkbcommon::xkb::keysym_from_name(name, xkbcommon::xkb::KEYSYM_NO_FLAGS);
    (symbol != Keysym::NoSymbol).then_some(symbol)
}

/// The shortcuts as the compositor matches them.
#[derive(Debug, Clone)]
pub struct Bindings {
    bindings: Vec<Binding>,
    /// The keys of the user's own shortcuts that are bound, as they are written
    /// (`super+shift+n`): `KeyAction::Custom` names one by its place here. The shell is
    /// told the keys, not a place in the settings' list, which may have changed by the
    /// time it reads them.
    custom: Vec<String>,
    /// Until when the shortcuts are off, in seconds since 1970 (Settings is waiting for
    /// new keys).
    paused_until: Option<u64>,
    /// When the settings' file last changed, as far as it was seen, and when it was
    /// last looked at.
    stamp: Option<SystemTime>,
    looked: Option<Instant>,
}

impl Default for Bindings {
    /// The shortcuts with the keys they have by themselves.
    fn default() -> Self {
        Bindings::of(&Shortcuts::default())
    }
}

impl Bindings {
    pub fn of(shortcuts: &Shortcuts) -> Bindings {
        let mut custom: Vec<String> = Vec::new();
        let bindings = shortcuts
            .bindings()
            .into_iter()
            .filter_map(|(chord, bound)| {
                // A key alone, or with Shift, is typing, not a shortcut of the system.
                if !(chord.logo || chord.ctrl || chord.alt) {
                    return None;
                }
                let key = keysym(&chord.key)?;
                let action = match bound {
                    Bound::Custom(_) => {
                        custom.push(chord.to_string());
                        KeyAction::Custom(u32::try_from(custom.len() - 1).ok()?)
                    }
                    Bound::Action(_) => key_action(&bound)?,
                };
                Some(Binding {
                    logo: chord.logo,
                    ctrl: chord.ctrl,
                    alt: chord.alt,
                    shift: chord.shift,
                    key,
                    action,
                })
            })
            .collect();
        Bindings {
            bindings,
            custom,
            // Only a pause that the settings would believe now: not one far ahead.
            paused_until: shortcuts.paused_until.filter(|_| shortcuts.paused(now())),
            stamp: None,
            looked: None,
        }
    }

    /// The keys of the user's own shortcut that `KeyAction::Custom` names, as written.
    pub fn custom_keys(&self, place: u32) -> Option<&str> {
        self.custom.get(place as usize).map(String::as_str)
    }

    /// Whether the shortcuts are off at `time` (seconds since 1970).
    fn paused(&self, time: u64) -> bool {
        self.paused_until.is_some_and(|until| time < until)
    }

    /// The shortcuts as they are stored.
    pub fn load() -> Bindings {
        let stamp = Shortcuts::stamp();
        Bindings {
            stamp,
            looked: Some(Instant::now()),
            ..Bindings::of(&Shortcuts::stored())
        }
    }

    /// Reads the shortcuts again if their file changed since it was last looked at.
    pub fn refresh(&mut self) {
        if self.looked.is_some_and(|looked| looked.elapsed() < LOOK) {
            return;
        }
        let stamp = Shortcuts::stamp();
        if stamp != self.stamp {
            *self = Bindings::load();
        }
        self.looked = Some(Instant::now());
    }

    /// What a key press does, if it is a shortcut.
    ///
    /// `raw` is the symbol of the key without modifiers applied (the Latin letter on it,
    /// on a layout without Latin letters): Shift then does not turn `/` into `?`, and
    /// letters match in any layout. `typed` is the symbol the press gives with the
    /// modifiers that are held. A shortcut whose key is typed with Shift on this layout
    /// (`/` is Shift+7 on a German keyboard) is matched by what was typed: there Shift
    /// is part of reaching the key, not of the shortcut.
    pub fn action(&self, modifiers: &ModifiersState, raw: Keysym, typed: Keysym) -> Option<KeyAction> {
        if self.paused(now()) {
            return None;
        }
        let raw = lower(raw);
        let held = |binding: &Binding| {
            binding.logo == modifiers.logo && binding.ctrl == modifiers.ctrl && binding.alt == modifiers.alt
        };
        let by_key = self
            .bindings
            .iter()
            .find(|binding| binding.key == raw && binding.shift == modifiers.shift && held(binding));
        let by_typed = || {
            self.bindings.iter().find(|binding| {
                modifiers.shift && typed != raw && binding.key == typed && !binding.shift && held(binding)
            })
        };
        by_key.or_else(by_typed).map(|binding| binding.action)
    }
}

/// The lower-case form of a letter's symbol; other symbols as they are.
fn lower(symbol: Keysym) -> Keysym {
    let raw = symbol.raw();
    if (Keysym::A.raw()..=Keysym::Z.raw()).contains(&raw) {
        Keysym::from(raw + (Keysym::a.raw() - Keysym::A.raw()))
    } else {
        symbol
    }
}

/// The keyboard's own settings as the compositor last applied them.
#[derive(Debug, Clone, Default)]
pub struct KeyboardSettings {
    applied: Option<Keyboard>,
    stamp: Option<SystemTime>,
    looked: Option<Instant>,
}

impl KeyboardSettings {
    /// The settings that were applied last (for the test interface).
    pub fn applied(&self) -> Option<&Keyboard> {
        self.applied.as_ref()
    }

    /// The settings to apply now, if they are not the ones that were applied: at the
    /// start, and after their file changed. Looks at the file at most ten times a second.
    ///
    /// With them, whether the layouts are other ones than were applied: only then is the
    /// keyboard given a new keymap, which puts it back on its first layout. A change of
    /// the repeat alone leaves the layout the user switched to.
    pub fn changed(&mut self) -> Option<(Keyboard, bool)> {
        if self.looked.is_some_and(|looked| looked.elapsed() < LOOK) {
            return None;
        }
        self.looked = Some(Instant::now());
        let stamp = Keyboard::stamp();
        if self.applied.is_some() && stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        self.take(Keyboard::load())
    }

    /// Takes settings as the ones that are applied from now on. `None` when they are
    /// the ones that were.
    fn take(&mut self, stored: Keyboard) -> Option<(Keyboard, bool)> {
        if self.applied.as_ref() == Some(&stored) {
            return None;
        }
        let other_layouts = self
            .applied
            .as_ref()
            .is_none_or(|applied| applied.xkb_layouts() != stored.xkb_layouts());
        self.applied = Some(stored.clone());
        Some((stored, other_layouts))
    }

    /// The settings as they are stored now, marked as applied: for the start, before
    /// any key is pressed.
    pub fn initial(&mut self) -> Keyboard {
        let stored = Keyboard::load();
        self.stamp = Keyboard::stamp();
        self.looked = Some(Instant::now());
        self.applied = Some(stored.clone());
        stored
    }
}

#[cfg(test)]
mod tests {
    use amity_config::shortcuts::Chord;

    use super::*;

    fn modifiers(logo: bool, ctrl: bool, alt: bool, shift: bool) -> ModifiersState {
        ModifiersState {
            logo,
            ctrl,
            alt,
            shift,
            ..ModifiersState::default()
        }
    }

    /// A press of a key that gives the same symbol with and without the modifiers held.
    fn press(bindings: &Bindings, held: ModifiersState, key: Keysym) -> Option<KeyAction> {
        bindings.action(&held, key, key)
    }

    #[test]
    fn the_shortcuts_have_their_own_keys_until_the_user_gives_them_others() {
        let bindings = Bindings::default();
        let logo = modifiers(true, false, false, false);
        let ctrl_alt = modifiers(false, true, true, false);
        assert_eq!(
            press(&bindings, logo, Keysym::space),
            Some(KeyAction::ToggleLauncher)
        );
        assert_eq!(
            press(&bindings, logo, Keysym::slash),
            Some(KeyAction::ShortcutSheet)
        );
        assert_eq!(press(&bindings, logo, Keysym::i), Some(KeyAction::OpenSettings));
        // A letter matches whatever its case: the raw symbol of the key is asked.
        assert_eq!(press(&bindings, logo, Keysym::I), Some(KeyAction::OpenSettings));
        assert_eq!(
            press(&bindings, ctrl_alt, Keysym::t),
            Some(KeyAction::OpenTerminal)
        );
        assert_eq!(
            press(&bindings, ctrl_alt, Keysym::Delete),
            Some(KeyAction::PowerDialog)
        );
        assert_eq!(
            press(&bindings, logo, Keysym::Left),
            Some(KeyAction::Snap(Tiling::Left))
        );
        // Other modifiers held: another shortcut, or none.
        assert_eq!(
            press(&bindings, modifiers(true, false, false, true), Keysym::space),
            Some(KeyAction::NextLayout)
        );
        assert_eq!(
            press(&bindings, modifiers(true, true, false, false), Keysym::space),
            None
        );
        assert_eq!(
            press(&bindings, modifiers(false, false, false, false), Keysym::space),
            None
        );
        // Super+L locks the session (design screenshot 05).
        assert_eq!(press(&bindings, logo, Keysym::l), Some(KeyAction::Lock));
        // What the system does not do yet has no keys: Super+Period goes to the application.
        assert_eq!(press(&bindings, logo, Keysym::period), None);
        // The switcher is not matched here.
        assert_eq!(
            press(&bindings, modifiers(false, false, true, false), Keysym::Tab),
            None
        );
    }

    #[test]
    fn a_key_that_needs_shift_on_this_layout_is_matched_by_what_it_types() {
        let bindings = Bindings::default();
        let logo_shift = modifiers(true, false, false, true);
        // A German keyboard: "/" is Shift+7. Super+Shift+7 is Super+/ there.
        assert_eq!(
            bindings.action(&logo_shift, Keysym::_7, Keysym::slash),
            Some(KeyAction::ShortcutSheet)
        );
        // On a US keyboard Super+Shift+/ types "?", and is not Super+/.
        assert_eq!(
            bindings.action(&logo_shift, Keysym::slash, Keysym::question),
            None
        );
        // A shortcut that has Shift in it is matched by its key, not by what Shift makes
        // of the key.
        let mut shortcuts = Shortcuts::default();
        shortcuts.set(Action::ShortcutSheet, Chord::parse("super+shift+slash").unwrap());
        let changed = Bindings::of(&shortcuts);
        assert_eq!(
            changed.action(&logo_shift, Keysym::slash, Keysym::question),
            Some(KeyAction::ShortcutSheet)
        );
        assert_eq!(changed.action(&logo_shift, Keysym::_7, Keysym::slash), None);
    }

    #[test]
    fn changed_keys_and_the_users_own_shortcuts_are_matched() {
        let mut shortcuts = Shortcuts::default();
        // Super+A is the control centre's: Ask Amity is given keys nothing else has.
        shortcuts.set(Action::AskAmity, Chord::parse("super+g").unwrap());
        shortcuts.set(Action::ShortcutSheet, Chord::parse("ctrl+shift+slash").unwrap());
        shortcuts.custom.push(amity_config::shortcuts::CustomShortcut {
            name: "Notes".into(),
            command: "notes".into(),
            keys: Chord::parse("super+shift+n"),
        });
        // Keys without a modifier, and a key that does not exist, bind nothing.
        shortcuts.custom.push(amity_config::shortcuts::CustomShortcut {
            name: "Bare".into(),
            command: "true".into(),
            keys: Chord::parse("F9"),
        });
        let bindings = Bindings::of(&shortcuts);
        let logo = modifiers(true, false, false, false);
        assert_eq!(press(&bindings, logo, Keysym::g), Some(KeyAction::ToggleLauncher));
        assert_eq!(press(&bindings, logo, Keysym::space), None);
        assert_eq!(press(&bindings, logo, Keysym::a), Some(KeyAction::ControlCenter));
        // With Shift held the key is still asked by its own symbol, whatever it types.
        assert_eq!(
            bindings.action(
                &modifiers(false, true, false, true),
                Keysym::slash,
                Keysym::question
            ),
            Some(KeyAction::ShortcutSheet)
        );
        assert_eq!(
            bindings.action(&modifiers(true, false, false, true), Keysym::n, Keysym::N),
            Some(KeyAction::Custom(0))
        );
        assert_eq!(
            press(&bindings, modifiers(false, false, false, false), Keysym::F9),
            None
        );
        // The shell is told the keys of the user's shortcut, as the settings write them.
        assert_eq!(bindings.custom_keys(0), Some("super+shift+n"));
        assert_eq!(bindings.custom_keys(1), None);

        // A shortcut of the user's that comes after one that binds nothing is still
        // named by its own keys.
        let mut shortcuts = Shortcuts::default();
        for (command, keys) in [
            ("", "super+shift+a"),
            ("first", "F9"),
            ("second", "super+shift+b"),
        ] {
            shortcuts.custom.push(amity_config::shortcuts::CustomShortcut {
                name: command.into(),
                command: command.into(),
                keys: Chord::parse(keys),
            });
        }
        let bindings = Bindings::of(&shortcuts);
        let pressed = bindings.action(&modifiers(true, false, false, true), Keysym::b, Keysym::B);
        assert_eq!(pressed, Some(KeyAction::Custom(0)));
        assert_eq!(bindings.custom_keys(0), Some("super+shift+b"));
        assert_eq!(
            bindings.action(&modifiers(true, false, false, true), Keysym::a, Keysym::A),
            None
        );
    }

    #[test]
    fn a_change_of_the_repeat_alone_keeps_the_layout() {
        let mut settings = KeyboardSettings::default();
        // The first time everything is applied.
        let german = Keyboard {
            layout: "de".into(),
            ..Keyboard::default()
        };
        assert_eq!(settings.take(german.clone()), Some((german.clone(), true)));
        assert_eq!(settings.take(german.clone()), None);
        // Another repeat is applied without a new keymap, which would put the keyboard
        // back on its first layout.
        let faster = Keyboard {
            repeat_rate: 40,
            ..german
        };
        assert_eq!(settings.take(faster.clone()), Some((faster.clone(), false)));
        // Another layout is one.
        let french = Keyboard {
            layout: "fr".into(),
            ..faster
        };
        assert_eq!(settings.take(french.clone()), Some((french, true)));
    }

    #[test]
    fn the_shortcuts_are_off_while_settings_waits_for_keys() {
        let logo = modifiers(true, false, false, false);
        let mut shortcuts = Shortcuts::default();
        shortcuts.pause(now(), 20);
        let paused = Bindings::of(&shortcuts);
        assert_eq!(press(&paused, logo, Keysym::space), None);
        // The pause ends by itself: the same bindings, asked later.
        assert!(paused.paused(now()) && !paused.paused(now() + 21));
        // A pause that is over, or far ahead, is none.
        shortcuts.paused_until = Some(now().saturating_sub(1));
        assert_eq!(
            press(&Bindings::of(&shortcuts), logo, Keysym::space),
            Some(KeyAction::ToggleLauncher)
        );
        shortcuts.paused_until = Some(now() + 3_600);
        assert_eq!(
            press(&Bindings::of(&shortcuts), logo, Keysym::space),
            Some(KeyAction::ToggleLauncher)
        );
    }

    #[test]
    fn keys_are_found_by_their_names() {
        assert_eq!(keysym("space"), Some(Keysym::space));
        assert_eq!(keysym("Left"), Some(Keysym::Left));
        assert_eq!(keysym("slash"), Some(Keysym::slash));
        assert_eq!(keysym("F2"), Some(Keysym::F2));
        assert_eq!(keysym("q"), Some(Keysym::q));
        assert_eq!(keysym("Return"), Some(Keysym::Return));
        assert_eq!(keysym("no such key"), None);
        // Every key a shortcut can be written with is a key xkb knows.
        for action in Action::ALL {
            let chord = Chord::parse(action.default_keys()).unwrap();
            assert!(keysym(&chord.key).is_some(), "{}", chord.key);
        }
    }
}
