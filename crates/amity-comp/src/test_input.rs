//! Keys and pointer input for tests, given by name.
//!
//! The headless backend has no keyboard and no pointer. So that what the shell and the
//! applications do on a key or a press can be tested there, the debug socket takes input
//! on that backend (and on no other: a session with real devices offers no way to type
//! into it):
//!
//! - `GET /key?ctrl+alt+Delete` presses and releases a key, with modifiers held.
//! - `GET /type?Hello%20there` types text, as on a US keyboard.
//! - `GET /pointer?640,360` moves the pointer (logical pixels of the whole desktop).
//! - `GET /click?640,360` moves the pointer there and presses the left button;
//!   `/click?640,360,right` the right one.
//! - `GET /press?left` holds a button down where the pointer is, `GET /release?left` lets
//!   it go (a drag is a press, moves and a release).
//!
//! Input goes the way real input goes: through the shortcuts, to the surface that has
//! the keyboard or is under the pointer.

use smithay::{
    backend::input::KeyState, input::keyboard::Keycode, reexports::wayland_server::protocol::wl_pointer,
};

use crate::state::{AmityState, Backend};

/// Linux key codes (`linux/input-event-codes.h`) by the names used in requests.
const KEYS: [(&str, u32); 48] = [
    // The Enter key of the number pad.
    ("KP_Enter", 96),
    ("Escape", 1),
    ("minus", 12),
    ("equal", 13),
    ("BackSpace", 14),
    ("Tab", 15),
    ("bracketleft", 26),
    ("bracketright", 27),
    ("Return", 28),
    ("Enter", 28),
    ("ctrl", 29),
    ("semicolon", 39),
    ("apostrophe", 40),
    ("grave", 41),
    ("shift", 42),
    ("backslash", 43),
    ("comma", 51),
    ("period", 52),
    ("slash", 53),
    ("alt", 56),
    ("space", 57),
    ("F1", 59),
    ("F2", 60),
    ("F3", 61),
    ("F4", 62),
    ("F5", 63),
    ("F6", 64),
    ("F7", 65),
    ("F8", 66),
    ("F9", 67),
    ("F10", 68),
    ("F11", 87),
    ("F12", 88),
    ("Home", 102),
    ("Up", 103),
    ("Page_Up", 104),
    ("Left", 105),
    ("Right", 106),
    ("End", 107),
    ("Down", 108),
    ("Page_Down", 109),
    ("Insert", 110),
    ("Delete", 111),
    ("Power", 116),
    ("super", 125),
    ("logo", 125),
    ("Menu", 127),
    ("Print", 99),
];

/// The rows of a US keyboard: the key codes of the first key of each row, and the
/// characters the keys give plain and with Shift.
const ROWS: [(u32, &str, &str); 4] = [
    (2, "1234567890-=", "!@#$%^&*()_+"),
    (16, "qwertyuiop[]", "QWERTYUIOP{}"),
    (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (44, "zxcvbnm,./", "ZXCVBNM<>?"),
];

const SHIFT: u32 = 42;
const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;

/// The key that gives a character on a US keyboard, and whether Shift is held for it.
pub fn key_for(character: char) -> Option<(u32, bool)> {
    match character {
        ' ' => return Some((57, false)),
        '\\' => return Some((43, false)),
        '|' => return Some((43, true)),
        '\n' => return Some((28, false)),
        '\t' => return Some((15, false)),
        _ => {}
    }
    ROWS.iter().find_map(|(first, plain, shifted)| {
        // The third row is interrupted: after the apostrophe (40) comes grave (41).
        let code = |index: usize| first + index as u32;
        plain
            .chars()
            .position(|c| c == character)
            .map(|index| (code(index), false))
            .or_else(|| {
                shifted
                    .chars()
                    .position(|c| c == character)
                    .map(|index| (code(index), true))
            })
    })
}

/// The key codes of a chord such as `ctrl+alt+Delete` or `super+space`: the modifiers
/// and then the key. A single character names the key that gives it.
pub fn chord(text: &str) -> Option<Vec<u32>> {
    let mut codes = Vec::new();
    for name in text.split('+').filter(|name| !name.is_empty()) {
        let named = KEYS
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, code)| *code);
        let code = named.or_else(|| {
            let mut characters = name.chars();
            match (characters.next(), characters.next()) {
                (Some(only), None) => key_for(only).map(|(code, _)| code),
                _ => None,
            }
        })?;
        codes.push(code);
    }
    // "a+" asks for the plus key itself.
    if text.ends_with('+') && text.len() > 1 || text == "+" {
        codes.push(13);
    }
    (!codes.is_empty()).then_some(codes)
}

/// Undoes the percent-encoding of a request.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
        let escaped = match &bytes[index..] {
            [b'%', high, low, ..] => hex(*high).zip(hex(*low)).map(|(high, low)| high * 16 + low),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte);
                index += 3;
            }
            None => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Two numbers and an optional word: `640,360` or `640,360,right`.
pub fn place(text: &str) -> Option<(f64, f64, Option<&str>)> {
    let mut parts = text.split(',');
    let x: f64 = parts.next()?.trim().parse().ok()?;
    let y: f64 = parts.next()?.trim().parse().ok()?;
    // "inf" and "nan" are numbers to the parser and places to nobody.
    (x.is_finite() && y.is_finite()).then(|| (x, y, parts.next().map(str::trim)))
}

impl<BackendData: Backend + 'static> AmityState<BackendData> {
    fn test_time(&self) -> u32 {
        self.clock.now().as_millis()
    }

    fn test_key(&mut self, code: u32, state: KeyState) {
        // Key codes of the keyboard protocol are the kernel's plus 8.
        let time = self.test_time();
        let action = self.key_to_action(Keycode::new(code + 8), state, time);
        self.process_key_action(action);
    }

    /// Presses the keys of a chord in order and releases them in reverse.
    pub(crate) fn test_press(&mut self, codes: &[u32]) {
        for code in codes {
            self.test_key(*code, KeyState::Pressed);
        }
        for code in codes.iter().rev() {
            self.test_key(*code, KeyState::Released);
        }
    }

    /// Types text as on a US keyboard: all of it, or none of it when there is no key
    /// for some of its characters, which are returned.
    pub(crate) fn test_type(&mut self, text: &str) -> String {
        let missing: String = text
            .chars()
            .filter(|character| key_for(*character).is_none())
            .collect();
        if !missing.is_empty() {
            return missing;
        }
        for (code, shifted) in text.chars().filter_map(key_for) {
            if shifted {
                self.test_press(&[SHIFT, code]);
            } else {
                self.test_press(&[code]);
            }
        }
        missing
    }

    pub(crate) fn test_pointer(&mut self, x: f64, y: f64) {
        let time = self.test_time();
        self.pointer_move_to((x, y).into(), time);
    }

    /// Holds the left or the right button down (`pressed`), or lets it go.
    pub(crate) fn test_button(&mut self, right: bool, pressed: bool) {
        let button = if right { RIGHT_BUTTON } else { LEFT_BUTTON };
        let state = if pressed {
            wl_pointer::ButtonState::Pressed
        } else {
            wl_pointer::ButtonState::Released
        };
        let time = self.test_time();
        self.pointer_button(button, state, time);
    }

    pub(crate) fn test_click(&mut self, x: f64, y: f64, right: bool) {
        self.test_pointer(x, y);
        let button = if right { RIGHT_BUTTON } else { LEFT_BUTTON };
        let time = self.test_time();
        self.pointer_button(button, wl_pointer::ButtonState::Pressed, time);
        self.pointer_button(button, wl_pointer::ButtonState::Released, time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_map_to_the_keys_of_a_us_keyboard() {
        assert_eq!(key_for('a'), Some((30, false)));
        assert_eq!(key_for('A'), Some((30, true)));
        assert_eq!(key_for('q'), Some((16, false)));
        assert_eq!(key_for('p'), Some((25, false)));
        assert_eq!(key_for('m'), Some((50, false)));
        assert_eq!(key_for('1'), Some((2, false)));
        assert_eq!(key_for('0'), Some((11, false)));
        assert_eq!(key_for('!'), Some((2, true)));
        assert_eq!(key_for('-'), Some((12, false)));
        assert_eq!(key_for('_'), Some((12, true)));
        assert_eq!(key_for(';'), Some((39, false)));
        assert_eq!(key_for('\''), Some((40, false)));
        assert_eq!(key_for('`'), Some((41, false)));
        assert_eq!(key_for('~'), Some((41, true)));
        assert_eq!(key_for('/'), Some((53, false)));
        assert_eq!(key_for('?'), Some((53, true)));
        assert_eq!(key_for('.'), Some((52, false)));
        assert_eq!(key_for(' '), Some((57, false)));
        assert_eq!(key_for('\\'), Some((43, false)));
        assert_eq!(key_for('é'), None);
    }

    #[test]
    fn chords_are_modifiers_and_a_key() {
        assert_eq!(chord("Tab"), Some(vec![15]));
        assert_eq!(chord("ctrl+alt+Delete"), Some(vec![29, 56, 111]));
        assert_eq!(chord("super+space"), Some(vec![125, 57]));
        assert_eq!(chord("ctrl+r"), Some(vec![29, 19]));
        assert_eq!(chord("ctrl+`"), Some(vec![29, 41]));
        assert_eq!(chord("ESCAPE"), Some(vec![1]));
        assert_eq!(chord("ctrl++"), Some(vec![29, 13]));
        assert_eq!(chord("nokey"), None);
        assert_eq!(chord(""), None);
    }

    #[test]
    fn requests_are_decoded() {
        assert_eq!(decode("Hello%20there%21"), "Hello there!");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("a%2Fb%zz"), "a/b%zz");
        assert_eq!(place("640,360"), Some((640.0, 360.0, None)));
        assert_eq!(place(" 10.5 , 20 ,right"), Some((10.5, 20.0, Some("right"))));
        assert_eq!(place("640"), None);
        assert_eq!(place("a,b"), None);
        assert_eq!(place("inf,10"), None);
        assert_eq!(place("10,NaN"), None);
    }
}
