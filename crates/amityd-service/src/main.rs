//! `amityd`, the Amity runtime of a session (decision 0006): one process that talks to
//! Amity Cloud (today its stand-in) for every program of the session. It serves:
//!
//! - the local socket `$XDG_RUNTIME_DIR/amityd.sock` (`amityd::wire`, one JSON object a
//!   line, version 1), which programs and the VS Code extension use;
//! - the D-Bus API `org.amityos.Amity1` at `/org/amityos/Amity1` on the session bus:
//!   `Status() -> s`, `Ask(s) -> s`, `Explain(s) -> s`, whose strings are the socket's
//!   JSON (a request; a target such as `{"task":3}`; the answer).
//!
//! Every request is written to the activity log as before. It runs as a user service
//! (`amityd.service`); without a session bus it serves the socket alone.

use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
};

fn main() {
    // This process is the daemon: its own requests go to the provider itself.
    std::env::set_var(amityd::wire::DIRECT_ENV, "1");
    let Some(path) = amityd::wire::socket_path() else {
        eprintln!("amityd: XDG_RUNTIME_DIR is not set");
        std::process::exit(1);
    };
    let listener = match listen(&path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("amityd: {} cannot be served: {error}", path.display());
            std::process::exit(1);
        }
    };
    std::thread::spawn(serve_dbus);
    eprintln!("amityd: serving {}", path.display());
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || answer(stream));
    }
}

/// The socket, readable and writable by the user only. A socket left by a daemon that
/// ended is replaced; one a running daemon answers on is not.
fn listen(path: &Path) -> std::io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                "another amityd answers on it",
            ));
        }
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Answers a caller's lines until it hangs up (at most 64 KiB a line).
fn answer(stream: UnixStream) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match (&mut reader).take(65_536).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let provider = amityd::direct_provider();
        let op = serde_json::from_str::<serde_json::Value>(line.trim())
            .ok()
            .and_then(|value| value["op"].as_str().map(str::to_owned))
            .unwrap_or_default();
        eprintln!("amityd: socket: {op}");
        let mut reply = amityd::wire::answer_line(line.trim(), provider.as_ref());
        reply.push('\n');
        if writer.write_all(reply.as_bytes()).is_err() {
            return;
        }
    }
}

struct Amity;

#[zbus::interface(name = "org.amityos.Amity1")]
impl Amity {
    /// The link to Amity Cloud, as the socket's `status`.
    async fn status(&self) -> String {
        blocking(r#"{"v":1,"op":"status"}"#.to_owned()).await
    }

    /// A request (`amityd::Request` as JSON); the answer as the socket's.
    async fn ask(&self, request: String) -> String {
        let line = match serde_json::from_str::<serde_json::Value>(&request) {
            Ok(request) => serde_json::json!({"v": 1, "op": "ask", "request": request}).to_string(),
            Err(_) => String::new(),
        };
        blocking(line).await
    }

    /// Something to explain (`{"unit":…}`, `{"task":…}`, `{"process":…}` or `{"text":…}`).
    async fn explain(&self, target: String) -> String {
        let line = match serde_json::from_str::<serde_json::Value>(&target) {
            Ok(target) => serde_json::json!({"v": 1, "op": "explain", "target": target}).to_string(),
            Err(_) => String::new(),
        };
        blocking(line).await
    }
}

/// Answers a line off the bus's thread: asking can take a while.
async fn blocking(line: String) -> String {
    tokio::task::spawn_blocking(move || amityd::wire::answer_line(&line, amityd::direct_provider().as_ref()))
        .await
        .unwrap_or_default()
}

fn serve_dbus() {
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("amityd: no D-Bus API: {error}");
            return;
        }
    };
    runtime.block_on(async {
        let connection = zbus::connection::Builder::session()
            .and_then(|builder| builder.name("org.amityos.Amity1"))
            .and_then(|builder| builder.serve_at("/org/amityos/Amity1", Amity));
        match connection {
            Ok(builder) => match builder.build().await {
                Ok(_connection) => {
                    eprintln!("amityd: serving org.amityos.Amity1 on the session bus");
                    std::future::pending::<()>().await;
                }
                Err(error) => eprintln!("amityd: no D-Bus API (the session bus refused): {error}"),
            },
            Err(error) => eprintln!("amityd: no D-Bus API: {error}"),
        }
    });
}
