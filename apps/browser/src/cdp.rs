//! The engine of the Browser (design screenshot 18): a Chromium-based browser installed on
//! the system (Chromium, Google Chrome, or Chrome's headless shell), started without a
//! window and driven through its DevTools protocol on a local WebSocket. The page comes
//! back as a stream of frames (`Page.startScreencast`); input, navigation, the console,
//! the network, the document and the performance metrics go through the same protocol.
//!
//! The WebSocket client is this module's own (RFC 6455, client side, no TLS: the engine
//! listens on the loopback address only).

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};

use std::os::unix::process::CommandExt;

use serde_json::{json, Value};

/// The engines looked for, in order (`AMITY_BROWSER_ENGINE` names another).
const ENGINES: [&str; 6] = [
    "chromium",
    "chromium-browser",
    "google-chrome-stable",
    "google-chrome",
    "chrome",
    "chrome-headless-shell",
];

/// The engine's program.
pub fn find_engine() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("AMITY_BROWSER_ENGINE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(named);
    }
    let paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let extra = [
        PathBuf::from("/opt/google/chrome"),
        PathBuf::from("/usr/lib/chromium"),
    ];
    ENGINES.iter().find_map(|name| {
        paths
            .iter()
            .chain(extra.iter())
            .map(|folder| folder.join(name))
            .find(|path| path.is_file())
    })
}

/// Ends the engine's process group when this process ends, however it ends: a thread
/// that holds a pipe whose other end only this process has, and a guard process that
/// waits for the pipe to close.
fn watch_parent(engine: u32) {
    let guard = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "read -r _; kill -TERM -{engine} 2>/dev/null; sleep 2; kill -KILL -{engine} 2>/dev/null"
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut guard) = guard {
        // The pipe's writing end stays open in this process until it ends.
        if let Some(stdin) = guard.stdin.take() {
            std::mem::forget(stdin);
        }
        std::thread::spawn(move || {
            let _ = guard.wait();
        });
    }
}

// ---------------------------------------------------------------- base64 and WebSocket

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(BASE64[(n >> 18) as usize & 63] as char);
        out.push(BASE64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            BASE64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

/// A random-enough mask or key: the clock and a counter (the engine is on the loopback
/// address; masking is the protocol's, not a secret).
fn noise(counter: &AtomicU64) -> [u8; 4] {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos() as u64);
    let n = time ^ counter.fetch_add(0x9E37_79B9, Ordering::Relaxed).rotate_left(17);
    ((n ^ (n >> 32)) as u32).to_le_bytes()
}

/// One side of a WebSocket: the writer (frames from the client are masked).
pub struct Writer {
    stream: TcpStream,
    counter: AtomicU64,
}

impl Writer {
    pub fn send_text(&mut self, text: &str) -> std::io::Result<()> {
        self.frame(0x1, text.as_bytes())
    }

    fn frame(&mut self, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
        let mut header = vec![0x80 | opcode];
        match payload.len() {
            n if n < 126 => header.push(0x80 | n as u8),
            n if n < 65_536 => {
                header.push(0x80 | 126);
                header.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                header.push(0x80 | 127);
                header.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        let mask = noise(&self.counter);
        header.extend_from_slice(&mask);
        let mut body = payload.to_vec();
        for (index, byte) in body.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
        header.extend_from_slice(&body);
        self.stream.write_all(&header)
    }
}

/// Reads whole text messages; answers pings; ends at a close or an error.
pub fn read_message(reader: &mut impl Read, writer: &Mutex<Writer>) -> Option<String> {
    let mut message = Vec::new();
    loop {
        let mut head = [0u8; 2];
        reader.read_exact(&mut head).ok()?;
        let fin = head[0] & 0x80 != 0;
        let opcode = head[0] & 0x0F;
        let mut length = u64::from(head[1] & 0x7F);
        if length == 126 {
            let mut more = [0u8; 2];
            reader.read_exact(&mut more).ok()?;
            length = u64::from(u16::from_be_bytes(more));
        } else if length == 127 {
            let mut more = [0u8; 8];
            reader.read_exact(&mut more).ok()?;
            length = u64::from_be_bytes(more);
        }
        let masked = head[1] & 0x80 != 0;
        let mut mask = [0u8; 4];
        if masked {
            reader.read_exact(&mut mask).ok()?;
        }
        if length > 64 * 1024 * 1024 {
            return None;
        }
        let mut payload = vec![0u8; length as usize];
        reader.read_exact(&mut payload).ok()?;
        if masked {
            for (index, byte) in payload.iter_mut().enumerate() {
                *byte ^= mask[index % 4];
            }
        }
        match opcode {
            0x8 => return None,
            0x9 => {
                if let Ok(mut writer) = writer.lock() {
                    let _ = writer.frame(0xA, &payload);
                }
            }
            0xA => {}
            0x0..=0x2 => {
                message.extend_from_slice(&payload);
                if fin {
                    return String::from_utf8(message).ok();
                }
            }
            _ => {}
        }
    }
}

/// Connects to `ws://host:port/path`: the upgrade, then the stream for both sides.
pub fn connect(address: &str) -> std::io::Result<(TcpStream, Writer)> {
    let rest = address
        .strip_prefix("ws://")
        .ok_or_else(|| std::io::Error::other("not a ws:// address"))?;
    let (host, path) = rest
        .split_once('/')
        .map_or((rest, "/".to_owned()), |(host, path)| (host, format!("/{path}")));
    let mut stream = TcpStream::connect(host)?;
    stream.set_nodelay(true)?;
    let counter = AtomicU64::new(1);
    let mut key = Vec::new();
    for _ in 0..4 {
        key.extend_from_slice(&noise(&counter));
    }
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
        base64_encode(&key)
    );
    stream.write_all(request.as_bytes())?;
    // The answer's head, byte by byte so that nothing of the first frame is read with it.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
        if head.len() > 8192 {
            return Err(std::io::Error::other("the engine's answer is too long"));
        }
    }
    let head = String::from_utf8_lossy(&head);
    if !head.starts_with("HTTP/1.1 101") {
        return Err(std::io::Error::other(format!(
            "the engine refused the WebSocket: {}",
            head.lines().next().unwrap_or("")
        )));
    }
    let writer = Writer {
        stream: stream.try_clone()?,
        counter,
    };
    Ok((stream, writer))
}

// ---------------------------------------------------------------- the protocol

/// What the engine tells the window.
#[derive(Clone, Debug)]
pub enum Event {
    /// A frame of the page, as JPEG bytes, with the page's size in its own pixels.
    Frame {
        tab: String,
        jpeg: Vec<u8>,
    },
    /// A tab's title or address changed, or it finished loading.
    Navigated {
        tab: String,
        url: String,
    },
    Title {
        tab: String,
        title: String,
    },
    Loading {
        tab: String,
        loading: bool,
    },
    /// The console: its level ("log", "warning", "error", "info"), text and source.
    Console {
        tab: String,
        level: String,
        text: String,
        source: Option<String>,
    },
    /// A request, its answer, or its failure.
    Request {
        tab: String,
        id: String,
        method: String,
        url: String,
        kind: String,
    },
    Response {
        tab: String,
        id: String,
        status: u16,
        mime: String,
    },
    Finished {
        tab: String,
        id: String,
        bytes: u64,
    },
    Failed {
        tab: String,
        id: String,
        reason: String,
    },
    /// The engine ended.
    Gone(String),
}

/// A running engine and its tabs.
pub struct Engine {
    child: Child,
    writer: Arc<Mutex<Writer>>,
    next: AtomicU64,
    /// Answers waited for, by the message's id.
    waiting: Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>,
    /// The protocol session of each tab (a target), by the target's id.
    pub sessions: Arc<Mutex<HashMap<String, String>>>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Engine {
    /// Starts the engine with its own profile folder, and the thread that reads what it
    /// says; events go to `events`.
    pub fn start(
        program: &Path,
        profile: &Path,
        events: impl Fn(Event) -> bool + Send + 'static,
    ) -> Result<Engine, String> {
        std::fs::create_dir_all(profile).map_err(|error| format!("{}: {error}", profile.display()))?;
        let mut child = Command::new(program)
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--remote-debugging-address=127.0.0.1",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--hide-scrollbars",
                "--mute-audio",
                "--window-size=1316,470",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{} could not be started: {error}", program.display()))?;
        watch_parent(child.id());
        // "DevTools listening on ws://127.0.0.1:PORT/devtools/browser/ID"
        let stderr = child.stderr.take().ok_or("the engine has no error output")?;
        let (found, address) = mpsc::channel();
        std::thread::spawn(move || {
            let mut sent = false;
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !sent {
                    if let Some(at) = line.find("ws://") {
                        let _ = found.send(line[at..].trim().to_owned());
                        sent = true;
                    }
                }
            }
        });
        let address = address
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| "the engine did not say where it listens".to_owned())?;
        let (mut stream, writer) = connect(&address).map_err(|error| error.to_string())?;
        let writer = Arc::new(Mutex::new(writer));
        let waiting: Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>> = Arc::new(Mutex::new(HashMap::new()));
        let sessions: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
        {
            let (writer, waiting, sessions) = (writer.clone(), waiting.clone(), sessions.clone());
            std::thread::spawn(move || {
                while let Some(text) = read_message(&mut stream, &writer) {
                    let Ok(message) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    if let Some(id) = message["id"].as_u64() {
                        if let Some(sender) = waiting.lock().ok().and_then(|mut waiting| waiting.remove(&id))
                        {
                            let _ = sender.send(message);
                        }
                        continue;
                    }
                    let tab = message["sessionId"]
                        .as_str()
                        .and_then(|session| {
                            sessions
                                .lock()
                                .ok()?
                                .iter()
                                .find(|(_, s)| s.as_str() == session)
                                .map(|(tab, _)| tab.clone())
                        })
                        .unwrap_or_default();
                    if let Some(event) = event_of(&tab, &message) {
                        if !events(event) {
                            return;
                        }
                    }
                    if message["method"] == "Page.screencastFrame" {
                        // Each frame is acknowledged, or no more come.
                        let ack = json!({"id": 0, "method": "Page.screencastFrameAck", "params": {"sessionId": message["params"]["sessionId"]}, "sessionId": message["sessionId"]});
                        if let Ok(mut writer) = writer.lock() {
                            let _ = writer.send_text(&ack.to_string());
                        }
                    }
                }
                events(Event::Gone("the engine closed its connection".to_owned()));
            });
        }
        Ok(Engine {
            child,
            writer,
            next: AtomicU64::new(1),
            waiting,
            sessions,
        })
    }

    /// Sends a command (to a tab's session, or to the browser) and waits for its answer.
    pub fn call(&self, tab: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({"id": id, "method": method, "params": params});
        if let Some(tab) = tab {
            let session = self
                .sessions
                .lock()
                .map_err(|_| "poisoned")?
                .get(tab)
                .cloned()
                .ok_or_else(|| format!("no tab {tab}"))?;
            message["sessionId"] = Value::String(session);
        }
        let (sender, receiver) = mpsc::channel();
        self.waiting.lock().map_err(|_| "poisoned")?.insert(id, sender);
        self.writer
            .lock()
            .map_err(|_| "poisoned")?
            .send_text(&message.to_string())
            .map_err(|error| error.to_string())?;
        let answer = receiver
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| format!("{method}: no answer"))?;
        if let Some(error) = answer.get("error") {
            return Err(format!(
                "{method}: {}",
                error["message"].as_str().unwrap_or("refused")
            ));
        }
        Ok(answer["result"].clone())
    }

    /// Sends a command without waiting (input events, many a second).
    pub fn send(&self, tab: &str, method: &str, params: Value) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let Some(session) = self
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(tab).cloned())
        else {
            return;
        };
        let message = json!({"id": id, "method": method, "params": params, "sessionId": session});
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.send_text(&message.to_string());
        }
    }

    /// Opens a tab on `url`, attaches to it and turns on what the window shows.
    pub fn open_tab(&self, url: &str, width: u32, height: u32) -> Result<String, String> {
        let target = self.call(
            None,
            "Target.createTarget",
            json!({"url": "about:blank", "width": width, "height": height}),
        )?;
        let tab = target["targetId"].as_str().ok_or("no target")?.to_owned();
        let attached = self.call(
            None,
            "Target.attachToTarget",
            json!({"targetId": tab, "flatten": true}),
        )?;
        let session = attached["sessionId"].as_str().ok_or("no session")?.to_owned();
        self.sessions
            .lock()
            .map_err(|_| "poisoned")?
            .insert(tab.clone(), session);
        for domain in [
            "Page.enable",
            "Runtime.enable",
            "Log.enable",
            "Network.enable",
            "DOM.enable",
            "Performance.enable",
        ] {
            self.call(Some(&tab), domain, json!({}))?;
        }
        self.resize(&tab, width, height)?;
        self.call(Some(&tab), "Page.startScreencast", json!({"format": "jpeg", "quality": 85, "maxWidth": width, "maxHeight": height, "everyNthFrame": 1}))?;
        if url != "about:blank" {
            self.call(Some(&tab), "Page.navigate", json!({"url": url}))?;
        }
        Ok(tab)
    }

    pub fn resize(&self, tab: &str, width: u32, height: u32) -> Result<(), String> {
        self.call(
            Some(tab),
            "Emulation.setDeviceMetricsOverride",
            json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
        )
        .map(|_| ())
    }

    pub fn close_tab(&self, tab: &str) {
        let _ = self.call(None, "Target.closeTarget", json!({"targetId": tab}));
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(tab);
        }
    }
}

/// The window's event for a protocol event, if it has one.
fn event_of(tab: &str, message: &Value) -> Option<Event> {
    let params = &message["params"];
    let tab = tab.to_owned();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    Some(match message["method"].as_str()? {
        "Page.screencastFrame" => Event::Frame {
            tab,
            jpeg: base64_decode(params["data"].as_str()?)?,
        },
        "Page.frameNavigated" if params["frame"]["parentId"].is_null() => Event::Navigated {
            tab,
            url: text(&params["frame"]["url"]),
        },
        "Page.navigatedWithinDocument" => Event::Navigated {
            tab,
            url: text(&params["url"]),
        },
        "Page.loadEventFired" => Event::Loading { tab, loading: false },
        "Page.frameStartedLoading" => Event::Loading { tab, loading: true },
        "Runtime.consoleAPICalled" => {
            let level = match params["type"].as_str()? {
                "warning" => "warning",
                "error" | "assert" => "error",
                "info" => "info",
                _ => "log",
            };
            let words: Vec<String> = params["args"]
                .as_array()?
                .iter()
                .map(|arg| {
                    arg["value"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| arg["description"].as_str().map(str::to_owned))
                        .unwrap_or_else(|| arg["value"].to_string())
                })
                .collect();
            let frame = &params["stackTrace"]["callFrames"][0];
            let source = frame["url"].as_str().filter(|url| !url.is_empty()).map(|url| {
                format!(
                    "{}:{}",
                    url.rsplit('/').next().unwrap_or(url),
                    frame["lineNumber"].as_u64().unwrap_or(0) + 1
                )
            });
            Event::Console {
                tab,
                level: level.to_owned(),
                text: words.join(" "),
                source,
            }
        }
        "Runtime.exceptionThrown" => {
            let details = &params["exceptionDetails"];
            let words = details["exception"]["description"]
                .as_str()
                .unwrap_or(details["text"].as_str().unwrap_or("Uncaught error"));
            Event::Console {
                tab,
                level: "error".to_owned(),
                text: words.lines().next().unwrap_or("").to_owned(),
                source: details["url"].as_str().map(|url| {
                    format!(
                        "{}:{}",
                        url.rsplit('/').next().unwrap_or(url),
                        details["lineNumber"].as_u64().unwrap_or(0) + 1
                    )
                }),
            }
        }
        "Log.entryAdded" => {
            let entry = &params["entry"];
            let level = match entry["level"].as_str()? {
                "warning" => "warning",
                "error" => "error",
                _ => "info",
            };
            Event::Console {
                tab,
                level: level.to_owned(),
                text: text(&entry["text"]),
                source: entry["url"]
                    .as_str()
                    .filter(|url| !url.is_empty())
                    .map(str::to_owned),
            }
        }
        "Network.requestWillBeSent" => Event::Request {
            tab,
            id: text(&params["requestId"]),
            method: text(&params["request"]["method"]),
            url: text(&params["request"]["url"]),
            kind: text(&params["type"]),
        },
        "Network.responseReceived" => Event::Response {
            tab,
            id: text(&params["requestId"]),
            status: params["response"]["status"].as_u64().unwrap_or(0) as u16,
            mime: text(&params["response"]["mimeType"]),
        },
        "Network.loadingFinished" => Event::Finished {
            tab,
            id: text(&params["requestId"]),
            bytes: params["encodedDataLength"].as_f64().unwrap_or(0.0) as u64,
        },
        "Network.loadingFailed" => Event::Failed {
            tab,
            id: text(&params["requestId"]),
            reason: text(&params["errorText"]),
        },
        "Target.targetInfoChanged" => {
            let info = &params["targetInfo"];
            Event::Title {
                tab: text(&info["targetId"]),
                title: text(&info["title"]),
            }
        }
        "Inspector.detached" | "Target.detachedFromTarget" if !tab.is_empty() => {
            Event::Gone("the tab was closed".to_owned())
        }
        _ => return None,
    })
}

/// The key code, key and code of a key the window was given, for `Input.dispatchKeyEvent`.
pub fn key_names(named: &str) -> Option<(u32, &'static str, &'static str)> {
    Some(match named {
        "Enter" => (13, "Enter", "Enter"),
        "Backspace" => (8, "Backspace", "Backspace"),
        "Tab" => (9, "Tab", "Tab"),
        "Escape" => (27, "Escape", "Escape"),
        "Delete" => (46, "Delete", "Delete"),
        "ArrowLeft" => (37, "ArrowLeft", "ArrowLeft"),
        "ArrowUp" => (38, "ArrowUp", "ArrowUp"),
        "ArrowRight" => (39, "ArrowRight", "ArrowRight"),
        "ArrowDown" => (40, "ArrowDown", "ArrowDown"),
        "Home" => (36, "Home", "Home"),
        "End" => (35, "End", "End"),
        "PageUp" => (33, "PageUp", "PageUp"),
        "PageDown" => (34, "PageDown", "PageDown"),
        _ => return None,
    })
}

/// Whether an address is a developer's own server: the loopback address, a `.local` or
/// `.test` name, or a private network's address.
pub fn is_dev(url: &str) -> bool {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host = host
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(host, |(host, _)| host);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".test")
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
}

/// What the address field takes: an address, a host with a port, or words to search for.
pub fn address_of(typed: &str) -> String {
    let typed = typed.trim();
    if typed.contains("://") || typed.starts_with("about:") {
        return typed.to_owned();
    }
    let host = typed.split(['/', '?']).next().unwrap_or("");
    let looks_like_host =
        !typed.contains(' ') && (host.contains('.') || host.starts_with("localhost") || host.contains(':'));
    if looks_like_host {
        let scheme = if is_dev(typed) { "http" } else { "https" };
        return format!("{scheme}://{typed}");
    }
    let mut query = String::new();
    for byte in typed.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => query.push(byte as char),
            b' ' => query.push('+'),
            _ => query.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("https://duckduckgo.com/?q={query}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_both_ways() {
        for text in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(
                base64_decode(&base64_encode(text.as_bytes())).unwrap(),
                text.as_bytes()
            );
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert!(base64_decode("not base64!").is_none());
    }

    #[test]
    fn frames_are_read_as_the_protocol_says() {
        // An unmasked text frame from the engine, a ping, then a fragmented message.
        let mut bytes = vec![0x81, 5];
        bytes.extend_from_slice(b"hello");
        bytes.extend_from_slice(&[0x89, 0]);
        bytes.extend_from_slice(&[0x01, 3]);
        bytes.extend_from_slice(b"wor");
        bytes.extend_from_slice(&[0x80, 2]);
        bytes.extend_from_slice(b"ld");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let client = TcpStream::connect(address).unwrap();
        let (server, _) = listener.accept().unwrap();
        let writer = Mutex::new(Writer {
            stream: client,
            counter: AtomicU64::new(1),
        });
        let mut reader = std::io::Cursor::new(bytes);
        assert_eq!(read_message(&mut reader, &writer).as_deref(), Some("hello"));
        assert_eq!(read_message(&mut reader, &writer).as_deref(), Some("world"));
        // The ping was answered with a masked pong.
        let mut pong = [0u8; 6];
        let mut server = server;
        server.read_exact(&mut pong).unwrap();
        assert_eq!((pong[0], pong[1]), (0x8A, 0x80));
    }

    #[test]
    fn addresses_and_dev_servers() {
        assert!(is_dev("http://localhost:3000/"));
        assert!(is_dev("http://127.0.0.1:8080"));
        assert!(is_dev("http://shop.test/cart"));
        assert!(!is_dev("https://example.com"));
        assert_eq!(address_of("localhost:3000"), "http://localhost:3000");
        assert_eq!(address_of("example.com/docs"), "https://example.com/docs");
        assert_eq!(
            address_of("rust ownership"),
            "https://duckduckgo.com/?q=rust+ownership"
        );
        assert_eq!(address_of("about:blank"), "about:blank");
    }

    #[test]
    fn console_and_network_events() {
        let console = json!({"method": "Runtime.consoleAPICalled", "params": {"type": "warning", "args": [{"type": "string", "value": "Image is 1.8 MB"}], "stackTrace": {"callFrames": [{"url": "http://localhost:3000/app.js", "lineNumber": 30}]}}});
        match event_of("t", &console) {
            Some(Event::Console {
                level, text, source, ..
            }) => {
                assert_eq!((level.as_str(), text.as_str()), ("warning", "Image is 1.8 MB"));
                assert_eq!(source.as_deref(), Some("app.js:31"));
            }
            other => panic!("{other:?}"),
        }
        let response = json!({"method": "Network.responseReceived", "params": {"requestId": "7", "response": {"status": 500, "mimeType": "application/json"}}});
        assert!(matches!(
            event_of("t", &response),
            Some(Event::Response { status: 500, .. })
        ));
    }
}
