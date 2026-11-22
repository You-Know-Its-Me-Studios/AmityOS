//! A pane of the Terminal: a shell on a pseudo-terminal, the terminal's state
//! (alacritty_terminal), the thread that reads what the shell writes, and what the
//! shell's integration says (a command started, ended with a status, the folder changed).

use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    os::fd::AsRawFd,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use alacritty_terminal::{
    event::{Event as TermEvent, EventListener, OnResize, WindowSize},
    sync::FairMutex,
    term::{test::TermSize, Config, Term},
    tty,
    vte::ansi::Processor,
};
use iced::futures::channel::mpsc;

use crate::integration;

/// The size of a cell, measured on screenshot 17: JetBrains Mono 13 on 21 px rows.
pub const CELL_WIDTH: f32 = 7.8;
pub const CELL_HEIGHT: f32 = 21.0;
pub const FONT_SIZE: f32 = 13.0;

/// What a pane's thread tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The shell wrote something: the pane is drawn again.
    Output,
    Title(String),
    /// A command started (the shell's integration).
    Started,
    /// A command ended with its status.
    Finished {
        command: String,
        code: i32,
    },
    /// The shell's folder.
    Folder(PathBuf),
    Bell,
    /// The shell ended.
    Exited,
}

type Channel = (
    mpsc::UnboundedSender<(u64, Event)>,
    Mutex<Option<mpsc::UnboundedReceiver<(u64, Event)>>>,
);

/// Every pane's thread sends to one channel, which the window listens to.
fn channel() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, receiver) = mpsc::unbounded();
        (sender, Mutex::new(Some(receiver)))
    })
}

/// The events of all panes, for the window's subscription (taken once).
pub fn events() -> impl iced::futures::Stream<Item = (u64, Event)> {
    use iced::futures::StreamExt;
    let receiver = channel().0.clone();
    let taken = channel().1.lock().ok().and_then(|mut receiver| receiver.take());
    drop(receiver);
    match taken {
        Some(receiver) => receiver.boxed(),
        None => iced::futures::stream::pending().boxed(),
    }
}

/// What the terminal's state machine tells: answers to the programs' questions go back to
/// the shell, titles and bells to the window.
#[derive(Clone)]
pub struct Listener {
    id: u64,
    writer: Arc<Mutex<File>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::PtyWrite(text) => write_all(&self.writer, text.as_bytes()),
            TermEvent::Title(title) => {
                let _ = channel().0.unbounded_send((self.id, Event::Title(title)));
            }
            TermEvent::Bell => {
                let _ = channel().0.unbounded_send((self.id, Event::Bell));
            }
            _ => {}
        }
    }
}

/// Writes all of `bytes` to the pseudo-terminal, which does not block: it waits until the
/// shell can take more.
fn write_all(writer: &Mutex<File>, mut bytes: &[u8]) {
    let Ok(mut file) = writer.lock() else {
        return;
    };
    while !bytes.is_empty() {
        match file.write(bytes) {
            Ok(0) => return,
            Ok(written) => bytes = &bytes[written..],
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                let mut poll = libc::pollfd {
                    fd: file.as_raw_fd(),
                    events: libc::POLLOUT,
                    revents: 0,
                };
                // SAFETY: one valid pollfd for a file this function holds.
                unsafe { libc::poll(&mut poll, 1, 1000) };
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// A shell in a pane.
pub struct Pane {
    pub id: u64,
    pub term: Arc<FairMutex<Term<Listener>>>,
    writer: Arc<Mutex<File>>,
    pty: tty::Pty,
    alive: Arc<AtomicBool>,
    /// Whether an Output event waits to be handled (the thread sends one at a time).
    pub pending: Arc<AtomicBool>,
    pub columns: usize,
    pub lines: usize,
    /// The shell's name ("bash"), its folder, and the title programs gave.
    pub shell: String,
    pub folder: Option<PathBuf>,
    pub title: String,
    /// Whether the shell's integration has spoken (Amity watches for errors then).
    pub integrated: bool,
    pub running: bool,
}

impl Pane {
    /// Starts the user's shell in `folder`, `columns` by `lines`.
    pub fn spawn(id: u64, folder: Option<PathBuf>, columns: usize, lines: usize) -> std::io::Result<Pane> {
        let program = std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .unwrap_or_else(|| "/bin/bash".to_owned());
        let shell = std::path::Path::new(&program)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| program.clone());
        let mut env = HashMap::new();
        env.insert("TERM".to_owned(), "xterm-256color".to_owned());
        env.insert("COLORTERM".to_owned(), "truecolor".to_owned());
        env.insert("TERM_PROGRAM".to_owned(), "AmityTerminal".to_owned());
        let (arguments, extra) = integration::prepare(&shell);
        env.extend(extra);
        let options = tty::Options {
            shell: Some(tty::Shell::new(program, arguments)),
            working_directory: folder.clone().filter(|folder| folder.is_dir()),
            drain_on_exit: false,
            env,
        };
        let size = window_size(columns, lines);
        let pty = tty::new(&options, size, id)?;
        let writer = Arc::new(Mutex::new(pty.file().try_clone()?));
        let mut reader = pty.file().try_clone()?;
        let listener = Listener {
            id,
            writer: writer.clone(),
        };
        let term = Arc::new(FairMutex::new(Term::new(
            Config::default(),
            &TermSize::new(columns, lines),
            listener,
        )));
        let alive = Arc::new(AtomicBool::new(true));
        let pending = Arc::new(AtomicBool::new(false));
        {
            let (term, alive, pending) = (term.clone(), alive.clone(), pending.clone());
            std::thread::Builder::new()
                .name(format!("pane-{id}"))
                .spawn(move || {
                    let mut processor: Processor = Processor::new();
                    let mut scanner = Scanner::default();
                    let mut buffer = vec![0u8; 65536];
                    let send = |event: Event| {
                        let _ = channel().0.unbounded_send((id, event));
                    };
                    while alive.load(Ordering::Relaxed) {
                        let mut poll = libc::pollfd {
                            fd: reader.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        };
                        // SAFETY: one valid pollfd for a file this thread holds.
                        let ready = unsafe { libc::poll(&mut poll, 1, 250) };
                        if ready <= 0 {
                            continue;
                        }
                        match reader.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(read) => {
                                let bytes = &buffer[..read];
                                {
                                    let mut term = term.lock();
                                    processor.advance(&mut *term, bytes);
                                }
                                for event in scanner.feed(bytes) {
                                    send(event);
                                }
                                if !pending.swap(true, Ordering::AcqRel) {
                                    send(Event::Output);
                                }
                            }
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                                ) => {}
                            // The shell ended: the other side of the terminal is gone.
                            Err(_) => break,
                        }
                    }
                    if alive.load(Ordering::Relaxed) {
                        send(Event::Exited);
                    }
                })?;
        }
        Ok(Pane {
            id,
            term,
            writer,
            pty,
            alive,
            pending,
            columns,
            lines,
            shell,
            folder,
            title: String::new(),
            integrated: false,
            running: false,
        })
    }

    /// Sends keys or pasted text to the shell.
    pub fn write(&self, bytes: &[u8]) {
        write_all(&self.writer, bytes);
    }

    /// Gives the terminal a new size.
    pub fn resize(&mut self, columns: usize, lines: usize) {
        let (columns, lines) = (columns.max(2), lines.max(1));
        if (columns, lines) == (self.columns, self.lines) {
            return;
        }
        self.columns = columns;
        self.lines = lines;
        self.term.lock().resize(TermSize::new(columns, lines));
        self.pty.on_resize(window_size(columns, lines));
    }

    /// The text of the screen, a line a row, without trailing spaces.
    pub fn screen_text(&self) -> Vec<String> {
        let term = self.term.lock();
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let mut rows = vec![String::new(); self.lines];
        for cell in content.display_iter {
            let row = (cell.point.line.0 + offset) as usize;
            if let Some(line) = rows.get_mut(row) {
                if !cell
                    .flags
                    .contains(alacritty_terminal::term::cell::Flags::WIDE_CHAR_SPACER)
                {
                    line.push(cell.c);
                }
            }
        }
        rows.iter().map(|line| line.trim_end().to_owned()).collect()
    }

    /// The shell's process id.
    pub fn shell_pid(&self) -> u32 {
        self.pty.child().id()
    }

    /// The row of the cursor on the screen.
    pub fn cursor_row(&self) -> Option<usize> {
        let term = self.term.lock();
        let content = term.renderable_content();
        let row = content.cursor.point.line.0 + content.display_offset as i32;
        (0..self.lines as i32).contains(&row).then_some(row as usize)
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // The thread stops; the pseudo-terminal's own drop hangs up on the shell.
        self.alive.store(false, Ordering::Relaxed);
    }
}

fn window_size(columns: usize, lines: usize) -> WindowSize {
    WindowSize {
        num_lines: lines.min(u16::MAX as usize) as u16,
        num_cols: columns.min(u16::MAX as usize) as u16,
        cell_width: CELL_WIDTH as u16,
        cell_height: CELL_HEIGHT as u16,
    }
}

/// Finds what the shell's integration writes between what it shows: OSC 133 (a command
/// started; ended, with its status), OSC 633;E (the command's words), OSC 7 (the folder).
#[derive(Default)]
pub struct Scanner {
    /// 0 outside, 1 after ESC, 2 in an OSC, 3 after ESC in an OSC.
    state: u8,
    payload: Vec<u8>,
    command: String,
}

impl Scanner {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for &byte in bytes {
            match (self.state, byte) {
                (0, 0x1b) => self.state = 1,
                (0, _) => {}
                (1, b']') => {
                    self.state = 2;
                    self.payload.clear();
                }
                (1, 0x1b) => {}
                (1, _) => self.state = 0,
                (2, 0x07) => {
                    self.state = 0;
                    self.finish(&mut events);
                }
                (2, 0x1b) => self.state = 3,
                (2, _) => {
                    if self.payload.len() < 4096 {
                        self.payload.push(byte);
                    }
                }
                (3, b'\\') => {
                    self.state = 0;
                    self.finish(&mut events);
                }
                (3, _) => {
                    self.state = 1;
                }
                _ => self.state = 0,
            }
        }
        events
    }

    fn finish(&mut self, events: &mut Vec<Event>) {
        let text = String::from_utf8_lossy(&self.payload).into_owned();
        if text == "133;C" {
            events.push(Event::Started);
        } else if let Some(code) = text.strip_prefix("133;D;") {
            let code = code
                .split(';')
                .next()
                .and_then(|code| code.trim().parse().ok())
                .unwrap_or(0);
            events.push(Event::Finished {
                command: std::mem::take(&mut self.command),
                code,
            });
        } else if text == "133;D" {
            events.push(Event::Finished {
                command: std::mem::take(&mut self.command),
                code: 0,
            });
        } else if let Some(command) = text.strip_prefix("633;E;") {
            self.command = command.chars().take(500).collect();
        } else if let Some(address) = text.strip_prefix("7;file://") {
            // file://HOST/PATH
            if let Some(slash) = address.find('/') {
                events.push(Event::Folder(PathBuf::from(percent_decode(&address[slash..]))));
            }
        }
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[index + 1..index + 3], 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The bytes a key sends to the shell (xterm's), or nothing for a key the window keeps.
pub fn encode_key(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    text: Option<&str>,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    use iced::keyboard::{key::Named, Key};
    let control = modifiers.control();
    let alt = modifiers.alt();
    let shift = modifiers.shift();
    // The modifier number of xterm's sequences: 1 + shift + 2 alt + 4 control.
    let number = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(control);
    let cursor = |letter: char| -> Vec<u8> {
        if number > 1 {
            format!("\x1b[1;{number}{letter}").into_bytes()
        } else if application_cursor {
            format!("\x1bO{letter}").into_bytes()
        } else {
            format!("\x1b[{letter}").into_bytes()
        }
    };
    let tilde = |code: u8| -> Vec<u8> {
        if number > 1 {
            format!("\x1b[{code};{number}~").into_bytes()
        } else {
            format!("\x1b[{code}~").into_bytes()
        }
    };
    let bytes = match key.as_ref() {
        Key::Named(Named::Enter) => vec![if alt { 0x1b } else { 0 }, b'\r']
            .into_iter()
            .filter(|byte| *byte != 0)
            .collect(),
        Key::Named(Named::Backspace) => {
            if control {
                vec![0x08]
            } else if alt {
                vec![0x1b, 0x7f]
            } else {
                vec![0x7f]
            }
        }
        Key::Named(Named::Tab) if shift => b"\x1b[Z".to_vec(),
        Key::Named(Named::Tab) => vec![b'\t'],
        Key::Named(Named::Escape) => vec![0x1b],
        Key::Named(Named::Space) if control => vec![0],
        Key::Named(Named::ArrowUp) => cursor('A'),
        Key::Named(Named::ArrowDown) => cursor('B'),
        Key::Named(Named::ArrowRight) => cursor('C'),
        Key::Named(Named::ArrowLeft) => cursor('D'),
        Key::Named(Named::Home) => cursor('H'),
        Key::Named(Named::End) => cursor('F'),
        Key::Named(Named::Insert) => tilde(2),
        Key::Named(Named::Delete) => tilde(3),
        Key::Named(Named::PageUp) => tilde(5),
        Key::Named(Named::PageDown) => tilde(6),
        Key::Named(Named::F1) => b"\x1bOP".to_vec(),
        Key::Named(Named::F2) => b"\x1bOQ".to_vec(),
        Key::Named(Named::F3) => b"\x1bOR".to_vec(),
        Key::Named(Named::F4) => b"\x1bOS".to_vec(),
        Key::Named(Named::F5) => tilde(15),
        Key::Named(Named::F6) => tilde(17),
        Key::Named(Named::F7) => tilde(18),
        Key::Named(Named::F8) => tilde(19),
        Key::Named(Named::F9) => tilde(20),
        Key::Named(Named::F10) => tilde(21),
        Key::Named(Named::F11) => tilde(23),
        Key::Named(Named::F12) => tilde(24),
        Key::Character(letter) if control && !shift => {
            // Control with a letter: its control code (Ctrl+C is 3).
            let c = letter.chars().next()?.to_ascii_lowercase();
            let code = match c {
                'a'..='z' => c as u8 - b'a' + 1,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '6' => 0x1e,
                '/' | '7' | '-' => 0x1f,
                '2' | '@' => 0,
                '8' => 0x7f,
                _ => return None,
            };
            if alt {
                vec![0x1b, code]
            } else {
                vec![code]
            }
        }
        _ => {
            let text = text.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))?;
            if control {
                return None;
            }
            let mut bytes = Vec::new();
            if alt {
                bytes.push(0x1b);
            }
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
    };
    (!bytes.is_empty()).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{key::Named, Key, Modifiers};

    #[test]
    fn the_integrations_marks_are_found_across_reads() {
        let mut scanner = Scanner::default();
        assert_eq!(scanner.feed(b"$ \x1b]133;C\x07out"), vec![Event::Started]);
        assert_eq!(scanner.feed(b"put\x1b]633;E;cargo bu"), vec![]);
        assert_eq!(
            scanner.feed(b"ild\x07\x1b]133;D;101\x1b\\\x1b]7;file://host/home/a/my%20app\x07"),
            vec![
                Event::Finished {
                    command: "cargo build".into(),
                    code: 101
                },
                Event::Folder(PathBuf::from("/home/a/my app")),
            ]
        );
        // Other sequences pass by.
        assert_eq!(scanner.feed(b"\x1b[31mred\x1b]0;title\x07"), vec![]);
    }

    #[test]
    fn keys_become_xterms_bytes() {
        let none = Modifiers::empty();
        assert_eq!(
            encode_key(&Key::Character("c".into()), Modifiers::CTRL, Some("c"), false),
            Some(vec![3])
        );
        assert_eq!(
            encode_key(&Key::Named(Named::Enter), none, Some("\r"), false),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key(&Key::Named(Named::ArrowUp), none, None, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_key(&Key::Named(Named::ArrowUp), none, None, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(&Key::Named(Named::ArrowLeft), Modifiers::CTRL, None, false),
            Some(b"\x1b[1;5D".to_vec())
        );
        assert_eq!(
            encode_key(&Key::Named(Named::Delete), none, None, false),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode_key(&Key::Character("é".into()), none, Some("é"), false),
            Some("é".as_bytes().to_vec())
        );
        assert_eq!(
            encode_key(&Key::Character("b".into()), Modifiers::ALT, Some("b"), false),
            Some(b"\x1bb".to_vec())
        );
        // Ctrl+Shift+C is the window's (copy).
        assert_eq!(
            encode_key(
                &Key::Character("C".into()),
                Modifiers::CTRL | Modifiers::SHIFT,
                Some("C"),
                false
            ),
            None
        );
    }
}
