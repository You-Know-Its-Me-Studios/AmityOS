//! The keyboard shortcuts the compositor acts on, and the keyboard's own settings, as
//! the user has them (`amity_config::shortcuts`, `amity_config::Keyboard`; Settings >
//! Keyboard & shortcuts, design screenshot 33).
//!
//! Both are read from their files when the compositor starts and again when a file
//! changes. Nothing watches the files: they are looked at when a key is pressed, at most
//! once a second, which is when a change first matters.

use std::time::{Duration, Instant, SystemTime};

use amity_config::{
    shortcuts::{Action, Bound, Chord, Shortcuts},
    Keyboard, Settings as _,
};
use smithay::input::keyboard::{Keysym, ModifiersState};

use crate::{input_handler::KeyAction, layout::Tiling};

/// How often the settings' files are looked at.
const LOOK: Duration = Duration::from_secs(1);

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
        Bound::Action(Action::OpenTerminal) => KeyAction::OpenTerminal,
        Bound::Action(Action::PowerDialog) => KeyAction::PowerDialog,
        Bound::Action(Action::SnapLeft) => KeyAction::Snap(Tiling::Left),
        Bound::Action(Action::SnapRight) => KeyAction::Snap(Tiling::Right),
        Bound::Action(Action::Maximize) => KeyAction::ToggleMaximize,
        Bound::Action(Action::Restore) => KeyAction::Restore,
        Bound::Action(Action::CloseWindow) => KeyAction::CloseWindow,
        Bound::Action(_) => return None,
        Bound::Custom(index) => KeyAction::Custom(u32::try_from(*index).ok()?),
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
        let bindings = shortcuts
            .bindings()
            .into_iter()
            .filter_map(|(chord, bound)| {
                let Chord {
                    logo,
                    ctrl,
                    alt,
                    shift,
                    key,
                } = chord;
                // A key alone is typing, not a shortcut of the system.
                if !(logo || ctrl || alt) {
                    return None;
                }
                Some(Binding {
                    logo,
                    ctrl,
                    alt,
                    shift,
                    key: keysym(&key)?,
                    action: key_action(&bound)?,
                })
            })
            .collect();
        Bindings {
            bindings,
            stamp: None,
            looked: None,
        }
    }

    /// The shortcuts as they are stored.
    pub fn load() -> Bindings {
        let stamp = Shortcuts::stamp();
        Bindings {
            stamp,
            looked: Some(Instant::now()),
            ..Bindings::of(&Shortcuts::load())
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
    /// The settings to apply now, if they are not the ones that were applied: at the
    /// start, and after their file changed. Looks at the file at most once a second.
    pub fn changed(&mut self) -> Option<Keyboard> {
        if self.looked.is_some_and(|looked| looked.elapsed() < LOOK) {
            return None;
        }
        self.looked = Some(Instant::now());
        let stamp = Keyboard::stamp();
        if self.applied.is_some() && stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        let stored = Keyboard::load();
        if self.applied.as_ref() == Some(&stored) {
            return None;
        }
        self.applied = Some(stored.clone());
        Some(stored)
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
        // Other modifiers held: not the shortcut.
        assert_eq!(
            press(&bindings, modifiers(true, false, false, true), Keysym::space),
            None
        );
        assert_eq!(
            press(&bindings, modifiers(false, false, false, false), Keysym::space),
            None
        );
        // What the system does not do yet has no keys: Super+L goes to the application.
        assert_eq!(press(&bindings, logo, Keysym::l), None);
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
        shortcuts.set(Action::AskAmity, Chord::parse("super+a").unwrap());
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
        assert_eq!(press(&bindings, logo, Keysym::a), Some(KeyAction::ToggleLauncher));
        assert_eq!(press(&bindings, logo, Keysym::space), None);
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
