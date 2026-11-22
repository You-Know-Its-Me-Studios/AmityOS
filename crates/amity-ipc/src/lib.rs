//! Message types for the private channels between AmityOS components.
//!
//! # Shell channel (version 2)
//!
//! `amity-comp` starts `amity-shell` and hands it one end of a connected Unix
//! socket pair; the file descriptor number is in the [`SHELL_FD_ENV`]
//! environment variable. There is no listening socket, so no other process can
//! reach the channel. Each message is one line of JSON terminated by `\n`.
//!
//! Both sides send `Hello` first. A message type the receiver does not know
//! decodes as `Unknown` and is ignored, so either side can be newer.

use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Version of the shell channel protocol described in this crate. Version 4 added the
/// messages for the shortcut sheet, Settings, a terminal and the user's own shortcuts.
pub const SHELL_PROTOCOL_VERSION: u32 = 9;

/// Most glass rectangles one shell surface may declare.
pub const MAX_GLASS_REGIONS: usize = 16;

/// Environment variable holding the shell channel's file descriptor number.
pub const SHELL_FD_ENV: &str = "AMITY_SHELL_FD";

/// Longest accepted message line. Longer input is treated as a protocol error.
pub const MAX_LINE_BYTES: usize = 1 << 20;

/// Longest window title or application id in a message, in bytes of UTF-8.
/// Both come from applications, so the sender bounds them ([`bounded_text`]).
pub const MAX_TEXT_BYTES: usize = 127;

/// Most windows listed in one `Windows` message; the most recently used ones
/// are kept. Together with [`MAX_TEXT_BYTES`] this keeps every message well
/// under [`MAX_LINE_BYTES`], whatever applications do.
pub const MAX_WINDOWS: usize = 256;

/// Makes application-supplied text safe to show and bounded in size: control
/// characters become spaces and the text is cut at [`MAX_TEXT_BYTES`] on a
/// character boundary.
pub fn bounded_text(text: &str) -> String {
    let mut bounded = String::with_capacity(text.len().min(MAX_TEXT_BYTES));
    for character in text.chars() {
        let character = if character.is_control() { ' ' } else { character };
        if bounded.len() + character.len_utf8() > MAX_TEXT_BYTES {
            break;
        }
        bounded.push(character);
    }
    bounded
}

/// One managed top-level window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Stable for the life of the window; never reused within a session.
    pub id: u64,
    /// At most [`MAX_TEXT_BYTES`] bytes, without control characters.
    pub title: String,
    /// Application identity: the Wayland `app_id` or the X11 window class.
    /// At most [`MAX_TEXT_BYTES`] bytes, without control characters.
    pub app_id: String,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// Name of the output the window is on, when it is on one.
    pub output: Option<String>,
    /// The Space the window's application runs in (decision 0011); 1 is Personal.
    #[serde(default = "personal_space")]
    pub space: u64,
    /// Where it is, title bar included, in logical pixels of the whole desktop: where it
    /// would be shown when it is minimized or its Space is not shown. `None` before it is
    /// placed.
    #[serde(default)]
    pub place: Option<[i32; 4]>,
}

/// One window drawn small by the compositor while the shell shows the workspace overview:
/// the window's picture is fitted into the rectangle, in logical pixels of the overview's
/// surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thumbnail {
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The layouts a window can be snapped into (design screenshot 10): each a list of zones,
/// as fractions of the work area (x, y, width, height).
pub mod snap {
    const THIRD: f32 = 1.0 / 3.0;
    const TWO_THIRDS: f32 = 2.0 / 3.0;

    pub const LAYOUTS: [&[(f32, f32, f32, f32)]; 6] = [
        // Halves.
        &[(0.0, 0.0, 0.5, 1.0), (0.5, 0.0, 0.5, 1.0)],
        // Two thirds and a third.
        &[(0.0, 0.0, TWO_THIRDS, 1.0), (TWO_THIRDS, 0.0, THIRD, 1.0)],
        // Thirds.
        &[
            (0.0, 0.0, THIRD, 1.0),
            (THIRD, 0.0, THIRD, 1.0),
            (TWO_THIRDS, 0.0, THIRD, 1.0),
        ],
        // A half, and two quarters beside it.
        &[(0.0, 0.0, 0.5, 1.0), (0.5, 0.0, 0.5, 0.5), (0.5, 0.5, 0.5, 0.5)],
        // Quarters.
        &[
            (0.0, 0.0, 0.5, 0.5),
            (0.5, 0.0, 0.5, 0.5),
            (0.0, 0.5, 0.5, 0.5),
            (0.5, 0.5, 0.5, 0.5),
        ],
        // Two thirds and a third above, the whole width below.
        &[
            (0.0, 0.0, TWO_THIRDS, TWO_THIRDS),
            (TWO_THIRDS, 0.0, THIRD, TWO_THIRDS),
            (0.0, TWO_THIRDS, 1.0, THIRD),
        ],
    ];

    /// The zone of a layout, if there is one.
    pub fn zone(layout: u8, zone: u8) -> Option<(f32, f32, f32, f32)> {
        LAYOUTS.get(usize::from(layout))?.get(usize::from(zone)).copied()
    }
}

fn personal_space() -> u64 {
    1
}

/// State of the most-recently-used window switcher (Alt+Tab).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitcherState {
    /// Window ids in most-recently-used order, as captured when it opened.
    pub candidates: Vec<u64>,
    /// Index into `candidates`.
    pub selected: usize,
}

/// Messages from the compositor to the shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CompositorMessage {
    Hello {
        protocol: u32,
    },
    /// The complete window list in most-recently-used order. Sent after
    /// `Hello` and whenever anything in it changes.
    Windows {
        windows: Vec<WindowInfo>,
        focused: Option<u64>,
    },
    /// The switcher opened, moved (`Some`) or closed (`None`).
    Switcher {
        state: Option<SwitcherState>,
    },
    /// The launcher shortcut was pressed.
    ToggleLauncher,
    /// The overview's shortcut was pressed: it opens, or closes when it is open.
    Overview,
    /// The screenshot's shortcut was pressed.
    Screenshot,
    /// The session is locked (the lock shortcut, or the shell asked): only the lock screen
    /// is drawn and gets input until the shell unlocks it. Sent again to a shell that
    /// starts while the session is locked.
    Locked,
    /// What a `Capture` asked for: the frame written to `path` (a binary PPM picture of
    /// `width` by `height` pixels), or why it was not.
    Captured {
        path: String,
        width: u32,
        height: u32,
        error: Option<String>,
    },
    /// A recording ended: the video in `path`, or why there is none.
    Recorded {
        path: String,
        error: Option<String>,
    },
    /// The shortcut for the next (1) or previous (-1) workspace was pressed.
    StepWorkspace {
        step: i32,
    },
    /// The snap layouts' shortcut was pressed while window `id` has the keyboard; `place`
    /// is where it is (logical pixels of its output).
    SnapLayouts {
        id: u64,
        place: [i32; 4],
    },
    /// Close transient shell surfaces such as the launcher.
    Dismiss,
    /// The power key or its shortcut was pressed: show the power dialog.
    Power,
    /// The shortcut of the shortcut sheet was pressed: show the sheet, or close it.
    ShortcutSheet,
    /// The shortcut for Settings was pressed: start Settings.
    OpenSettings,
    /// The shortcut of the control centre was pressed: show it, or close it.
    ControlCenter,
    /// Settings > Displays asked to show each display's number on it: the displays by
    /// their connector's name, with their numbers.
    IdentifyDisplays {
        displays: Vec<(String, u32)>,
    },
    /// The shortcut for a terminal was pressed: start one.
    OpenTerminal,
    /// One of the user's own shortcuts was pressed: run its command. `keys` are the keys
    /// as the settings write them (`super+shift+n`): the shell finds the shortcut that
    /// has them in the settings as they are when it reads them, not by a place in a list
    /// that may have changed since.
    RunShortcut {
        keys: String,
    },
    #[serde(other)]
    Unknown,
}

/// The shadow a glass rectangle casts (design system 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassShadow {
    #[default]
    None,
    /// Toasts and the taskbar.
    Toast,
    /// Popups, menus, dialogs, the launcher.
    Overlay,
}

/// How strongly a glass rectangle blurs what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassBlur {
    /// Panels: the taskbar, toasts, popups. What is behind stays recognisable.
    #[default]
    Panel,
    /// The scrim behind a dialog or the launcher: the desktop becomes soft glows.
    Scrim,
}

/// A rounded rectangle of a shell surface behind which the compositor shows the blurred
/// backdrop. Coordinates are logical pixels of the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlassRegion {
    pub x: i32,
    pub y: i32,
    /// 0 or less: up to the surface's right edge, minus this much.
    pub width: i32,
    /// 0 or less: up to the surface's bottom edge, minus this much.
    pub height: i32,
    pub radius: u16,
    #[serde(default)]
    pub shadow: GlassShadow,
    #[serde(default)]
    pub blur: GlassBlur,
}

impl GlassRegion {
    /// The rectangle on a surface of the given size, or `None` when it is empty.
    pub fn resolve(&self, surface_width: i32, surface_height: i32) -> Option<(i32, i32, i32, i32)> {
        let width = if self.width > 0 {
            self.width
        } else {
            surface_width - self.x + self.width
        };
        let height = if self.height > 0 {
            self.height
        } else {
            surface_height - self.y + self.height
        };
        (width > 0 && height > 0).then_some((self.x, self.y, width, height))
    }
}

/// Messages from the shell to the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShellMessage {
    Hello {
        protocol: u32,
    },
    /// Focus a window: restore it if minimized and raise it.
    Activate {
        id: u64,
    },
    Minimize {
        id: u64,
    },
    /// Show the windows of this Space and hide the others' (they keep running).
    VisibleSpace {
        id: u64,
    },
    /// The workspace overview: these windows are drawn small, above the overview's surface
    /// (`amity-overview`) and below the shell's popups, and no window is drawn where it
    /// is. Empty when the overview closes.
    Overview {
        thumbnails: Vec<Thumbnail>,
    },
    /// Writes the next settled frame of the screen the pointer is on, without the pointer,
    /// to `path` as a binary PPM picture, and answers `Captured`.
    Capture {
        path: String,
    },
    /// Records the screen the pointer is on, or the part `region` of it (logical pixels),
    /// into the video `path`, until `StopRecording`; answers `Recorded`.
    Record {
        path: String,
        region: Option<[i32; 4]>,
    },
    StopRecording,
    /// Locks the session.
    Lock,
    /// Unlocks the session: the shell checked the user's password.
    Unlock,
    /// Puts window `id` into zone `zone` of snap layout `layout` ([`snap::LAYOUTS`]).
    Snap {
        id: u64,
        layout: u8,
        zone: u8,
    },
    /// Ask the application to close a window; it may refuse.
    Close {
        id: u64,
    },
    /// The glass rectangles of the shell surface with this layer-shell namespace. They
    /// replace the ones declared before; an empty list removes them. At most
    /// [`MAX_GLASS_REGIONS`] are used.
    Glass {
        namespace: String,
        regions: Vec<GlassRegion>,
    },
    #[serde(other)]
    Unknown,
}

/// Encodes a message as one line, including the trailing newline.
pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    let mut line = serde_json::to_vec(message).expect("channel messages always serialize");
    line.push(b'\n');
    line
}

/// Decodes one line (without its newline).
pub fn decode<T: DeserializeOwned>(line: &[u8]) -> Result<T, serde_json::Error> {
    serde_json::from_slice(line)
}

/// The peer sent a line longer than [`MAX_LINE_BYTES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTooLong;

impl std::fmt::Display for LineTooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "channel line exceeds {MAX_LINE_BYTES} bytes")
    }
}

impl std::error::Error for LineTooLong {}

/// Reassembles lines from the byte chunks a socket delivers.
#[derive(Debug, Default)]
pub struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds received bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
    }

    /// Returns the next complete line without its newline, if one has arrived.
    pub fn next_line(&mut self) -> Result<Option<Vec<u8>>, LineTooLong> {
        match self.pending.iter().position(|&byte| byte == b'\n') {
            Some(end) if end > MAX_LINE_BYTES => Err(LineTooLong),
            Some(end) => {
                let mut line: Vec<u8> = self.pending.drain(..=end).collect();
                line.pop();
                Ok(Some(line))
            }
            None if self.pending.len() > MAX_LINE_BYTES => Err(LineTooLong),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_regions_resolve_against_the_surface() {
        let whole = GlassRegion {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            radius: 20,
            shadow: GlassShadow::Toast,
            blur: GlassBlur::Panel,
        };
        assert_eq!(whole.resolve(1408, 64), Some((0, 0, 1408, 64)));
        let inset = GlassRegion {
            x: 10,
            y: 4,
            width: -10,
            height: -4,
            radius: 8,
            shadow: GlassShadow::None,
            blur: GlassBlur::Panel,
        };
        assert_eq!(inset.resolve(100, 50), Some((10, 4, 80, 42)));
        let fixed = GlassRegion {
            x: 0,
            y: 128,
            width: 344,
            height: 72,
            radius: 16,
            shadow: GlassShadow::Toast,
            blur: GlassBlur::Panel,
        };
        assert_eq!(fixed.resolve(344, 200), Some((0, 128, 344, 72)));
        // A rectangle that leaves nothing is no rectangle.
        assert_eq!(inset.resolve(15, 50), None);
    }

    #[test]
    fn glass_messages_round_trip_and_default_to_no_shadow() {
        let message = ShellMessage::Glass {
            namespace: "amity-taskbar".into(),
            regions: vec![GlassRegion {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                radius: 20,
                shadow: GlassShadow::Overlay,
                blur: GlassBlur::Panel,
            }],
        };
        let line = encode(&message);
        assert_eq!(decode::<ShellMessage>(&line[..line.len() - 1]).unwrap(), message);
        let bare =
            br#"{"type":"glass","namespace":"n","regions":[{"x":1,"y":2,"width":3,"height":4,"radius":5}]}"#;
        match decode::<ShellMessage>(bare).unwrap() {
            ShellMessage::Glass { regions, .. } => assert_eq!(regions[0].shadow, GlassShadow::None),
            other => panic!("{other:?}"),
        }
    }

    fn window(id: u64) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: "org.example.App".into(),
            minimized: false,
            maximized: id % 2 == 0,
            fullscreen: false,
            output: Some("Virtual-1".into()),
            space: 1,
            place: None,
        }
    }

    #[test]
    fn messages_round_trip_as_single_lines() {
        let messages = [
            CompositorMessage::Hello {
                protocol: SHELL_PROTOCOL_VERSION,
            },
            CompositorMessage::Windows {
                windows: vec![window(1), window(2)],
                focused: Some(2),
            },
            CompositorMessage::Switcher {
                state: Some(SwitcherState {
                    candidates: vec![2, 1],
                    selected: 1,
                }),
            },
            CompositorMessage::Switcher { state: None },
            CompositorMessage::ToggleLauncher,
            CompositorMessage::Dismiss,
            CompositorMessage::Power,
        ];
        for message in messages {
            let line = encode(&message);
            assert_eq!(line.last(), Some(&b'\n'));
            assert_eq!(line.iter().filter(|&&byte| byte == b'\n').count(), 1);
            let decoded: CompositorMessage = decode(&line[..line.len() - 1]).unwrap();
            assert_eq!(decoded, message);
        }
        for message in [
            ShellMessage::Hello {
                protocol: SHELL_PROTOCOL_VERSION,
            },
            ShellMessage::Activate { id: 7 },
            ShellMessage::Minimize { id: 7 },
            ShellMessage::Close { id: 7 },
        ] {
            let line = encode(&message);
            let decoded: ShellMessage = decode(&line[..line.len() - 1]).unwrap();
            assert_eq!(decoded, message);
        }
    }

    #[test]
    fn a_title_with_a_newline_stays_on_one_line() {
        let mut info = window(3);
        info.title = "first\nsecond \"quoted\"".into();
        let message = CompositorMessage::Windows {
            windows: vec![info],
            focused: None,
        };
        let line = encode(&message);
        assert_eq!(line.iter().filter(|&&byte| byte == b'\n').count(), 1);
        let decoded: CompositorMessage = decode(&line[..line.len() - 1]).unwrap();
        assert_eq!(decoded, message);
    }

    #[test]
    fn application_text_is_bounded_and_printable() {
        assert_eq!(bounded_text("plain title"), "plain title");
        assert_eq!(
            bounded_text("tab\there\nnewline\u{7}bell"),
            "tab here newline bell"
        );
        assert_eq!(bounded_text(&"x".repeat(500)).len(), MAX_TEXT_BYTES);
        // Cut on a character boundary: "é" is two bytes, so 63 of them fit in 127.
        let accented = bounded_text(&"é".repeat(200));
        assert_eq!(accented.chars().count(), 63);
        assert!(accented.len() <= MAX_TEXT_BYTES);
        assert_eq!(bounded_text(""), "");
    }

    #[test]
    fn the_largest_window_list_fits_in_one_line() {
        // Quotes and backslashes double in JSON; they are the worst case after bounding.
        let worst = bounded_text(&"\"".repeat(MAX_TEXT_BYTES));
        let windows: Vec<WindowInfo> = (0..MAX_WINDOWS as u64)
            .map(|id| WindowInfo {
                id: u64::MAX - id,
                title: worst.clone(),
                app_id: worst.clone(),
                minimized: false,
                maximized: false,
                fullscreen: false,
                output: Some(worst.clone()),
                space: 1,
                place: None,
            })
            .collect();
        let line = encode(&CompositorMessage::Windows {
            windows,
            focused: Some(u64::MAX),
        });
        assert!(line.len() < MAX_LINE_BYTES / 2, "{} bytes", line.len());
    }

    #[test]
    fn unknown_message_types_are_tolerated() {
        let decoded: CompositorMessage = decode(br#"{"type":"from_the_future","value":1}"#).unwrap();
        assert_eq!(decoded, CompositorMessage::Unknown);
        let decoded: ShellMessage = decode(br#"{"type":"from_the_future"}"#).unwrap();
        assert_eq!(decoded, ShellMessage::Unknown);
        assert!(decode::<ShellMessage>(b"not json").is_err());
    }

    #[test]
    fn line_buffer_reassembles_split_and_joined_chunks() {
        let first = encode(&ShellMessage::Activate { id: 1 });
        let second = encode(&ShellMessage::Close { id: 2 });
        let mut stream = first.clone();
        stream.extend_from_slice(&second);

        let mut buffer = LineBuffer::new();
        let (head, tail) = stream.split_at(first.len() + 3);
        buffer.push(&head[..5]);
        assert_eq!(buffer.next_line().unwrap(), None);
        buffer.push(&head[5..]);
        let line = buffer.next_line().unwrap().unwrap();
        assert_eq!(
            decode::<ShellMessage>(&line).unwrap(),
            ShellMessage::Activate { id: 1 }
        );
        assert_eq!(buffer.next_line().unwrap(), None);
        buffer.push(tail);
        let line = buffer.next_line().unwrap().unwrap();
        assert_eq!(
            decode::<ShellMessage>(&line).unwrap(),
            ShellMessage::Close { id: 2 }
        );
        assert_eq!(buffer.next_line().unwrap(), None);
    }

    #[test]
    fn line_buffer_rejects_oversized_lines() {
        let mut buffer = LineBuffer::new();
        buffer.push(&vec![b'x'; MAX_LINE_BYTES + 1]);
        assert_eq!(buffer.next_line(), Err(LineTooLong));
    }
}
