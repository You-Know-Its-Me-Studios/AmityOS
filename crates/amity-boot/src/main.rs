//! `amity-recovery-key`: while the boot splash is shown (design screenshot 13), F2 opens
//! the recovery options. It reads the keyboards' key presses (`/dev/input/event*`, as root,
//! started early by `amity-recovery-key.service`) until the splash is gone, and on F2 says
//! so on the splash and restarts the computer into the boot loader's menu
//! (`systemctl reboot --boot-loader-menu`), which lists the boot entries and the firmware's
//! setup. It never blocks the boot: it reads without waiting and ends with the splash.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// `struct input_event` on 64-bit Linux: a time (16 bytes), type, code, value.
const EVENT: usize = 24;
const EV_KEY: u16 = 1;
const KEY_F2: u16 = 60;
/// The longest the splash is waited on.
const LONGEST: Duration = Duration::from_secs(180);
/// How long the boot loader's menu waits, in seconds.
const MENU_SECONDS: &str = "60";

/// Whether the bytes of input events hold a press of F2.
fn has_f2(bytes: &[u8]) -> bool {
    bytes.chunks_exact(EVENT).any(|event| {
        let kind = u16::from_ne_bytes([event[16], event[17]]);
        let code = u16::from_ne_bytes([event[18], event[19]]);
        let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
        kind == EV_KEY && code == KEY_F2 && value == 1
    })
}

/// The input devices now, opened to be read without waiting.
fn open_devices(open: &mut HashMap<PathBuf, File>) {
    let Ok(entries) = std::fs::read_dir("/dev/input") else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let event = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("event"));
        if !event || open.contains_key(&path) {
            continue;
        }
        if let Ok(file) = std::fs::OpenOptions::new().read(true).open(&path) {
            // SAFETY: setting O_NONBLOCK on a file descriptor this function owns.
            unsafe {
                let flags = libc::fcntl(file.as_raw_fd(), libc::F_GETFL);
                libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
            open.insert(path, file);
        }
    }
}

/// Whether the splash is still shown: Plymouth's daemon keeps its pid there.
fn splash_shown() -> bool {
    Path::new("/run/plymouth/pid").exists()
}

fn main() {
    let started = Instant::now();
    let mut devices = HashMap::new();
    let mut looked = Instant::now() - Duration::from_secs(1);
    while splash_shown() && started.elapsed() < LONGEST {
        // New keyboards appear while the boot goes on.
        if looked.elapsed() >= Duration::from_secs(1) {
            open_devices(&mut devices);
            looked = Instant::now();
        }
        let mut pressed = false;
        let mut gone = Vec::new();
        for (path, file) in devices.iter_mut() {
            let mut bytes = [0u8; EVENT * 32];
            match file.read(&mut bytes) {
                Ok(0) => gone.push(path.clone()),
                Ok(read) => pressed |= has_f2(&bytes[..read - read % EVENT]),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => gone.push(path.clone()),
            }
        }
        for path in gone {
            devices.remove(&path);
        }
        if pressed {
            let _ = std::process::Command::new("plymouth")
                .args(["display-message", "--text=Opening the recovery options…"])
                .status();
            let status = std::process::Command::new("systemctl")
                .args(["reboot", &format!("--boot-loader-menu={MENU_SECONDS}")])
                .status();
            std::process::exit(if status.is_ok_and(|status| status.success()) {
                0
            } else {
                1
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; 16];
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(&code.to_ne_bytes());
        bytes.extend_from_slice(&value.to_ne_bytes());
        bytes
    }

    #[test]
    fn only_a_press_of_f2_counts() {
        assert!(has_f2(&event(EV_KEY, KEY_F2, 1)));
        // Its release, a repeat, another key and another kind of event do not.
        assert!(!has_f2(&event(EV_KEY, KEY_F2, 0)));
        assert!(!has_f2(&event(EV_KEY, KEY_F2, 2)));
        assert!(!has_f2(&event(EV_KEY, 59, 1)));
        assert!(!has_f2(&event(4, KEY_F2, 1)));
        let mut several = event(4, 4, 458811);
        several.extend(event(EV_KEY, KEY_F2, 1));
        several.extend(event(0, 0, 0));
        assert!(has_f2(&several));
    }
}
