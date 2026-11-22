//! What the System Monitor shows, read from the system once a second: the processors'
//! use, memory, the network interfaces, and the processes with their use of processor,
//! memory and network, and who started them (design screenshot 12).

use std::{collections::HashMap, path::Path, time::Instant};

use crate::sockets;

/// Who started a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartedBy {
    You,
    /// Another user, or the session's own programs (the compositor, the shell, Amity's
    /// service).
    System,
    /// One of Amity's tasks, in a workspace: the task runner gives its processes
    /// `AMITY_TASK=<workspace>`, which their children keep.
    Amity(String),
}

/// A process as the table shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// The program's file name ("bash").
    pub program: String,
    /// The command line, as typed.
    pub command: String,
    /// The share of all processors, in percent.
    pub cpu: f32,
    /// Resident memory, in bytes.
    pub memory: u64,
    /// Bytes a second over its TCP connections, when they could be counted.
    pub network: Option<f64>,
    pub started_by: StartedBy,
    /// Whether it is the first of an Amity task (its parent is not one of the task's).
    pub task_root: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    pub name: String,
    pub received: f64,
    pub sent: f64,
    pub received_total: u64,
    pub sent_total: u64,
}

/// One second of the system.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    /// Processor use of all processors, in percent.
    pub cpu: f32,
    pub cores: usize,
    pub gigahertz: Option<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    /// Bytes a second, received and sent, over all interfaces but loopback.
    pub network: f64,
    pub interfaces: Vec<Interface>,
    pub processes: Vec<Process>,
}

/// The counters of the last sample, for the rates of the next.
#[derive(Default)]
pub struct Sampler {
    root: std::path::PathBuf,
    cpu: Option<(u64, u64)>,
    ticks: HashMap<u32, u64>,
    interfaces: HashMap<String, (u64, u64)>,
    sockets: HashMap<u32, u64>,
    last: Option<Instant>,
    /// Whether the processes were sampled before (a process not seen then is new).
    last_seen: bool,
}

/// Clock ticks a second of the processes' times.
fn ticks_per_second() -> f64 {
    // SAFETY: sysconf has no preconditions.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if ticks > 0 {
        ticks as f64
    } else {
        100.0
    }
}

impl Sampler {
    pub fn new() -> Sampler {
        Sampler::at(std::path::PathBuf::from("/proc"))
    }

    /// A sampler of another `/proc` (the tests').
    pub fn at(root: std::path::PathBuf) -> Sampler {
        Sampler {
            root,
            ..Sampler::default()
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let seconds = self.last.map_or(1.0, |last| (now - last).as_secs_f64()).max(0.05);
        self.last = Some(now);
        let mut snapshot = Snapshot::default();

        // Processors: the first line of /proc/stat, all of them.
        let stat = std::fs::read_to_string(self.root.join("stat")).unwrap_or_default();
        if let Some((busy, total)) = cpu_times(&stat) {
            if let Some((last_busy, last_total)) = self.cpu {
                let total_delta = total.saturating_sub(last_total);
                if total_delta > 0 {
                    snapshot.cpu = (busy.saturating_sub(last_busy) as f32 / total_delta as f32 * 100.0)
                        .clamp(0.0, 100.0);
                }
            }
            self.cpu = Some((busy, total));
        }
        let cpuinfo = std::fs::read_to_string(self.root.join("cpuinfo")).unwrap_or_default();
        let (cores, gigahertz) = cores_and_speed(&cpuinfo);
        snapshot.cores = cores.max(1);
        snapshot.gigahertz = gigahertz;

        let meminfo = std::fs::read_to_string(self.root.join("meminfo")).unwrap_or_default();
        let (total, available) = memory(&meminfo);
        snapshot.memory_total = total;
        snapshot.memory_used = total.saturating_sub(available);

        // Interfaces.
        let dev = std::fs::read_to_string(self.root.join("net/dev")).unwrap_or_default();
        let mut seen = HashMap::new();
        for (name, received, sent) in interfaces(&dev) {
            let (received_rate, sent_rate) = match self.interfaces.get(&name) {
                Some((last_received, last_sent)) => (
                    received.saturating_sub(*last_received) as f64 / seconds,
                    sent.saturating_sub(*last_sent) as f64 / seconds,
                ),
                None => (0.0, 0.0),
            };
            if name != "lo" {
                snapshot.network += received_rate + sent_rate;
            }
            snapshot.interfaces.push(Interface {
                name: name.clone(),
                received: received_rate,
                sent: sent_rate,
                received_total: received,
                sent_total: sent,
            });
            seen.insert(name, (received, sent));
        }
        self.interfaces = seen;

        // Processes.
        let me = unsafe { libc::getuid() };
        let ticks_per_second = ticks_per_second();
        let uptime: f64 = std::fs::read_to_string(self.root.join("uptime"))
            .ok()
            .and_then(|text| text.split_whitespace().next()?.parse().ok())
            .unwrap_or(0.0);
        let socket_bytes = sockets::bytes_by_inode();
        let mut ticks = HashMap::new();
        let mut network_bytes = HashMap::new();
        let mut processes = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return snapshot;
        };
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            let folder = entry.path();
            let Some(process) = read_process(&folder, pid) else {
                continue;
            };
            let (program, parent, used, rss_pages, uid, kernel, started) = process;
            if kernel {
                continue;
            }
            ticks.insert(pid, used);
            // A process that started since the last sample: its time over its age.
            let (since, over) = match self.ticks.get(&pid) {
                Some(last) => (used.saturating_sub(*last), seconds),
                None if self.last_seen => {
                    let age = uptime - started as f64 / ticks_per_second;
                    (used, age.clamp(0.05, seconds))
                }
                None => (0, seconds),
            };
            let cpu = (since as f64 / ticks_per_second / over / snapshot.cores as f64 * 100.0) as f32;
            let command = std::fs::read(folder.join("cmdline"))
                .ok()
                .map(|bytes| command_line(&bytes))
                .filter(|command| !command.is_empty())
                .unwrap_or_else(|| program.clone());
            let mine = uid == me;
            let task = if mine { task_of(&folder) } else { None };
            let started_by = match task {
                Some(workspace) => StartedBy::Amity(workspace),
                None if !mine || session_program(&program) => StartedBy::System,
                None => StartedBy::You,
            };
            let network = if mine && !socket_bytes.is_empty() {
                let bytes = sockets::bytes_of(&folder, &socket_bytes);
                network_bytes.insert(pid, bytes);
                Some(match self.sockets.get(&pid) {
                    Some(last) => bytes.saturating_sub(*last) as f64 / seconds,
                    None => 0.0,
                })
            } else {
                None
            };
            processes.push(Process {
                pid,
                parent,
                program,
                command,
                cpu: cpu.clamp(0.0, 100.0),
                memory: rss_pages * page_size(),
                network,
                started_by,
                task_root: false,
            });
        }
        // The first process of each Amity task: its parent is not of the same task.
        let tasks: HashMap<u32, StartedBy> = processes
            .iter()
            .map(|process| (process.pid, process.started_by.clone()))
            .collect();
        for process in &mut processes {
            if let StartedBy::Amity(_) = &process.started_by {
                process.task_root = tasks.get(&process.parent) != Some(&process.started_by);
            }
        }
        self.ticks = ticks;
        self.sockets = network_bytes;
        self.last_seen = true;
        snapshot.processes = processes;
        snapshot
    }
}

fn page_size() -> u64 {
    // SAFETY: sysconf has no preconditions.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if size > 0 {
        size as u64
    } else {
        4096
    }
}

/// Busy and all time of the processors, from /proc/stat's "cpu" line.
pub fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let line = stat.lines().find(|line| line.starts_with("cpu "))?;
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|value| value.parse().ok())
        .collect();
    if values.len() < 4 {
        return None;
    }
    let total: u64 = values.iter().take(8).sum();
    // Idle and waiting for input or output are not busy.
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    Some((total.saturating_sub(idle), total))
}

/// The number of processors and their mean speed, from /proc/cpuinfo.
pub fn cores_and_speed(cpuinfo: &str) -> (usize, Option<f32>) {
    let cores = cpuinfo
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count();
    let speeds: Vec<f32> = cpuinfo
        .lines()
        .filter(|line| line.starts_with("cpu MHz"))
        .filter_map(|line| line.split(':').nth(1)?.trim().parse().ok())
        .collect();
    let speed = (!speeds.is_empty()).then(|| speeds.iter().sum::<f32>() / speeds.len() as f32 / 1000.0);
    (cores, speed.filter(|speed| *speed > 0.0))
}

/// All and available memory in bytes, from /proc/meminfo.
pub fn memory(meminfo: &str) -> (u64, u64) {
    let field = |name: &str| {
        meminfo
            .lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u64>().ok())
            .map_or(0, |kilobytes| kilobytes * 1024)
    };
    (field("MemTotal:"), field("MemAvailable:"))
}

/// Each interface's received and sent bytes, from /proc/net/dev.
pub fn interfaces(dev: &str) -> Vec<(String, u64, u64)> {
    dev.lines()
        .skip(2)
        .filter_map(|line| {
            let (name, rest) = line.split_once(':')?;
            let values: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|value| value.parse().ok())
                .collect();
            Some((name.trim().to_owned(), *values.first()?, *values.get(8)?))
        })
        .collect()
}

/// A process's name, parent, processor ticks, resident pages, user and whether it is the
/// kernel's, from /proc/PID.
#[allow(clippy::type_complexity)]
fn read_process(folder: &Path, _pid: u32) -> Option<(String, u32, u64, u64, u32, bool, u64)> {
    let stat = std::fs::read_to_string(folder.join("stat")).ok()?;
    let (program, parent, used, flags) = parse_stat(&stat)?;
    let started = start_ticks(&stat).unwrap_or(0);
    // PF_KTHREAD: kernel threads are not shown.
    let kernel = flags & 0x0020_0000 != 0;
    let statm = std::fs::read_to_string(folder.join("statm")).unwrap_or_default();
    let rss = statm
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let status = std::fs::read_to_string(folder.join("status")).unwrap_or_default();
    let uid = status
        .lines()
        .find(|line| line.starts_with("Uid:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    Some((program, parent, used, rss, uid, kernel, started))
}

/// When a process started, in clock ticks since the computer started.
fn start_ticks(stat: &str) -> Option<u64> {
    let close = stat.rfind(')')?;
    stat[close + 1..].split_whitespace().nth(19)?.parse().ok()
}

/// The name, parent, user and system ticks, and flags of /proc/PID/stat. The name is in
/// brackets and may hold spaces and brackets itself.
pub fn parse_stat(stat: &str) -> Option<(String, u32, u64, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat[open + 1..close].to_owned();
    let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    // After the name: state(0) ppid(1) ... flags(6) ... utime(11) stime(12).
    let parent = fields.get(1)?.parse().ok()?;
    let flags = fields.get(6)?.parse().ok()?;
    let user: u64 = fields.get(11)?.parse().ok()?;
    let system: u64 = fields.get(12)?.parse().ok()?;
    Some((name, parent, user + system, flags))
}

/// A command line from /proc/PID/cmdline: its words, the program by its file name.
pub fn command_line(bytes: &[u8]) -> String {
    let mut words = bytes
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty())
        .map(|word| String::from_utf8_lossy(word).into_owned());
    let Some(program) = words.next() else {
        return String::new();
    };
    let program = Path::new(&program)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(program);
    let mut line = program;
    for word in words {
        line.push(' ');
        line.push_str(&word);
        if line.len() > 200 {
            break;
        }
    }
    line
}

/// The workspace of the Amity task a process belongs to: `AMITY_TASK` in its environment.
fn task_of(folder: &Path) -> Option<String> {
    let environ = std::fs::read(folder.join("environ")).ok()?;
    environ
        .split(|byte| *byte == 0)
        .find_map(|entry| entry.strip_prefix(b"AMITY_TASK="))
        .map(|value| {
            String::from_utf8_lossy(value)
                .chars()
                .take(64)
                .collect::<String>()
        })
        .filter(|value| !value.is_empty())
}

/// The session's own programs: shown as the system's, not the user's.
pub fn session_program(program: &str) -> bool {
    matches!(
        program,
        "amity-comp"
            | "amity-shell"
            | "amityd"
            | "amity-spacesd"
            | "amity-tasks"
            | "Xwayland"
            | "dbus-daemon"
            | "systemd"
            | "pipewire"
            | "wireplumber"
    )
}

/// Stops Amity's tasks: their units (`amity-task-*` of the user's systemd) and every
/// process that belongs to one. How many tasks were asked to stop.
pub fn stop_amity_tasks(processes: &[Process]) -> usize {
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "stop", "amity-task-*"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    for process in processes
        .iter()
        .filter(|process| matches!(process.started_by, StartedBy::Amity(_)))
    {
        // SAFETY: a signal to a process of the user's (only theirs carry a task's mark).
        unsafe {
            libc::kill(process.pid as i32, libc::SIGTERM);
        }
    }
    processes.iter().filter(|process| process.task_root).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_files_are_read() {
        assert_eq!(
            cpu_times("cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n"),
            Some((150, 1000))
        );
        assert_eq!(
            cores_and_speed("processor\t: 0\ncpu MHz\t\t: 4200.000\nprocessor\t: 1\ncpu MHz\t\t: 3800.0\n"),
            (2, Some(4.0))
        );
        assert_eq!(
            memory("MemTotal:       32000000 kB\nMemFree: 1 kB\nMemAvailable:   12000000 kB\n"),
            (32_768_000_000, 12_288_000_000)
        );
        let dev = "Inter-|   Receive\n face |bytes\n    lo: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0\n  eth0: 5000 9 0 0 0 0 0 0 7000 8 0 0 0 0 0 0\n";
        assert_eq!(
            interfaces(dev),
            vec![("lo".into(), 100, 100), ("eth0".into(), 5000, 7000)]
        );
        assert_eq!(
            parse_stat("42 (my (odd) app) S 7 42 42 0 -1 4194560 0 0 0 0 120 30 0 0"),
            Some(("my (odd) app".into(), 7, 150, 4194560))
        );
        assert_eq!(command_line(b"/usr/bin/npm\0run\0dev\0"), "npm run dev");
    }

    #[test]
    fn a_fake_proc_is_sampled_twice() {
        let root = std::env::temp_dir().join(format!("amity-monitor-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("net")).unwrap();
        std::fs::create_dir_all(root.join("1234")).unwrap();
        std::fs::write(root.join("stat"), "cpu  100 0 0 900 0 0 0 0\n").unwrap();
        std::fs::write(root.join("cpuinfo"), "processor : 0\nprocessor : 1\n").unwrap();
        std::fs::write(root.join("meminfo"), "MemTotal: 1000 kB\nMemAvailable: 250 kB\n").unwrap();
        std::fs::write(
            root.join("net/dev"),
            "a\nb\n  wlan0: 1000 0 0 0 0 0 0 0 1000 0 0 0 0 0 0 0\n",
        )
        .unwrap();
        // SAFETY: getuid cannot fail.
        let me = unsafe { libc::getuid() };
        std::fs::write(
            root.join("1234/stat"),
            "1234 (npm) S 1 1 1 0 -1 0 0 0 0 0 100 0 0 0",
        )
        .unwrap();
        std::fs::write(root.join("1234/statm"), "100 25 0 0 0 0 0").unwrap();
        std::fs::write(root.join("1234/status"), format!("Name: npm\nUid:\t{me}\t{me}\n")).unwrap();
        std::fs::write(root.join("1234/cmdline"), b"npm\0run\0dev\0").unwrap();
        std::fs::write(root.join("1234/environ"), b"HOME=/h\0AMITY_TASK=garden-api\0").unwrap();
        let mut sampler = Sampler::at(root.clone());
        let first = sampler.sample();
        assert_eq!(
            (first.memory_total, first.memory_used, first.cores),
            (1_024_000, 768_000, 2)
        );
        assert_eq!(first.processes.len(), 1);
        assert_eq!(first.processes[0].command, "npm run dev");
        assert_eq!(
            first.processes[0].started_by,
            StartedBy::Amity("garden-api".into())
        );
        assert!(first.processes[0].task_root);
        std::fs::write(root.join("stat"), "cpu  200 0 0 1000 0 0 0 0\n").unwrap();
        let second = sampler.sample();
        assert!((second.cpu - 50.0).abs() < 0.01);
        let _ = std::fs::remove_dir_all(&root);
    }
}
