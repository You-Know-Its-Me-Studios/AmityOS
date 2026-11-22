//! Development-only introspection for tests and debugging.
//!
//! When `AMITY_COMP_DEBUG_SOCKET` is set, the compositor answers
//! `GET /state` on a Unix socket in the user's runtime directory with a JSON
//! description of its windows, outputs and focus:
//!
//! ```text
//! curl --unix-socket "$XDG_RUNTIME_DIR/amity-comp-debug.sock" http://localhost/state
//! ```
//!
//! `GET /capture?PATH` asks the headless backend to write the next settled frame to
//! `PATH` as a binary PPM image; other backends answer 501.
//!
//! `GET /key?...`, `/type?...`, `/pointer?X,Y` and `/click?X,Y` give the headless
//! backend, which has no input devices, keys and pointer input for tests (see
//! `test_input`); other backends answer 501.
//!
//! The variable is set only in the development image. The socket is readable
//! by its owner only and, in a session with real devices, offers no actions: it cannot
//! type or press there. A request is answered on the
//! compositor's own thread, which it can hold up for a few tens of
//! milliseconds: another reason this is not for release images. When the
//! variable names a path, put it in a directory only the user can enter.

use std::{
    io::{self, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    time::Duration,
};

use amity_ipc::{SwitcherState, WindowInfo};
use serde::Serialize;
use smithay::{
    desktop::space::SpaceElement,
    reexports::calloop::{generic::Generic, Interest, Mode, PostAction},
};
use tracing::{info, warn};

use crate::{
    focus::KeyboardFocusTarget,
    layout::Tiling,
    state::{AmityState, Backend},
};

pub const DEBUG_SOCKET_ENV: &str = "AMITY_COMP_DEBUG_SOCKET";
const DEBUG_SOCKET_NAME: &str = "amity-comp-debug.sock";

#[derive(Serialize)]
struct DebugWindow {
    #[serde(flatten)]
    info: WindowInfo,
    tiling: String,
    /// Outer rectangle (title bar included) in global coordinates; absent while minimized.
    geometry: Option<[i32; 4]>,
    server_side_decoration: bool,
    x11: bool,
    /// True once the window has attached a buffer: it has drawn something.
    has_content: bool,
}

#[derive(Serialize)]
struct DebugOutput {
    name: String,
    geometry: [i32; 4],
    work_area: [i32; 4],
    scale: f64,
    /// Id of the fullscreen window that covers this output right now, hiding
    /// the taskbar and the other windows.
    covered_by: Option<u64>,
    /// Namespaces of the shell surfaces on this output that have drawn something.
    layers: Vec<String>,
    /// The pixel formats of those surfaces' buffers, in the same order.
    layer_formats: Vec<String>,
}

#[derive(Serialize)]
struct DebugState {
    /// Managed windows, most recently used first.
    windows: Vec<DebugWindow>,
    active_window: Option<u64>,
    keyboard_focus: String,
    outputs: Vec<DebugOutput>,
    switcher: Option<SwitcherState>,
    /// The keyboard as the settings were last applied to it.
    keyboard: Option<DebugKeyboard>,
    shell_running: bool,
    wayland_display: Option<String>,
    x11_display: Option<u32>,
    /// The Space whose windows are shown.
    visible_space: u64,
    /// The windows drawn small in the workspace overview, and where.
    overview: Vec<amity_ipc::Thumbnail>,
    /// Whether the session is locked.
    locked: bool,
}

/// The keyboard's settings as the compositor applied them: the xkb layouts in their
/// order, the repeats per second and the delay before the first, in milliseconds.
#[derive(Serialize)]
struct DebugKeyboard {
    layouts: String,
    repeat_rate: u32,
    repeat_delay: u32,
}

/// True when the surface has a buffer attached.
fn has_buffer(surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface) -> bool {
    smithay::backend::renderer::utils::with_renderer_surface_state(surface, |state| state.buffer().is_some())
        .unwrap_or(false)
}

/// The pixel format of the buffer a surface shows: "Argb8888". Glass and shadows need a
/// format with eight bits of opacity (see `formats`).
fn buffer_format(
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
) -> Option<String> {
    let buffer = smithay::backend::renderer::utils::with_renderer_surface_state(surface, |state| {
        state.buffer().cloned()
    })
    .flatten()?;
    if let Ok(dmabuf) = smithay::wayland::dmabuf::get_dmabuf(&buffer) {
        use smithay::backend::allocator::Buffer as _;
        return Some(format!("{:?}", dmabuf.format().code));
    }
    smithay::wayland::shm::with_buffer_contents(&buffer, |_, _, data| format!("{:?}", data.format)).ok()
}

fn socket_path() -> Option<PathBuf> {
    let configured = std::env::var_os(DEBUG_SOCKET_ENV)?;
    let configured = PathBuf::from(configured);
    if configured.is_absolute() {
        return Some(configured);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join(DEBUG_SOCKET_NAME))
}

impl<BackendData: Backend + 'static> AmityState<BackendData> {
    /// Starts the debug endpoint when the environment asks for it.
    pub fn init_debug_socket(&mut self) {
        let Some(path) = socket_path() else {
            return;
        };
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path).and_then(|listener| {
            listener.set_nonblocking(true)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            Ok(listener)
        }) {
            Ok(listener) => listener,
            Err(err) => {
                warn!(path = %path.display(), %err, "could not open the debug socket");
                return;
            }
        };
        let inserted = self.handle.insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, data| {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if let Err(err) = data.debug_respond(stream) {
                                warn!(%err, "debug request failed");
                            }
                        }
                        Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                        Err(err) => {
                            warn!(%err, "debug socket failed");
                            break;
                        }
                    }
                }
                Ok(PostAction::Continue)
            },
        );
        match inserted {
            Ok(_) => info!(path = %path.display(), "debug socket enabled"),
            Err(err) => warn!(%err, "could not register the debug socket"),
        }
    }

    /// Answers one request. This blocks the compositor for the duration of a
    /// local read and write, which is acceptable for a development tool.
    fn debug_respond(&mut self, mut stream: UnixStream) -> io::Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_millis(50)))?;
        stream.set_write_timeout(Some(Duration::from_millis(50)))?;
        let mut request = [0u8; 8192];
        let read = stream.read(&mut request)?;
        // A request line that did not fit is not acted on in part.
        let whole = request[..read].contains(&b'\n');
        let request = String::from_utf8_lossy(&request[..read]);
        let mut words = request.split_whitespace();
        let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let (status, body) = match (method, target) {
            _ if !whole => (
                "414 URI Too Long",
                "{\"error\":\"the request is too long\"}".to_string(),
            ),
            ("GET", target) if target.starts_with("/capture?") => {
                let path = PathBuf::from(&target["/capture?".len()..]);
                if !BackendData::CAN_CAPTURE {
                    (
                        "501 Not Implemented",
                        "{\"error\":\"this backend cannot capture\"}".to_string(),
                    )
                } else if !path.is_absolute() {
                    (
                        "400 Bad Request",
                        "{\"error\":\"the path must be absolute\"}".to_string(),
                    )
                } else {
                    self.capture_request = Some(path);
                    ("202 Accepted", "{\"queued\":true}".to_string())
                }
            }
            ("GET", "/state") => (
                "200 OK",
                serde_json::to_string(&self.debug_state()).unwrap_or_else(|_| "{}".into()),
            ),
            ("GET", target)
                if ["/key?", "/type?", "/pointer?", "/click?", "/press?", "/release?"]
                    .iter()
                    .any(|request| target.starts_with(request)) =>
            {
                self.debug_input(target)
            }
            _ => ("404 Not Found", "{\"error\":\"unknown request\"}".to_string()),
        };
        write!(
            stream,
            "HTTP/1.0 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        stream.flush()
    }

    /// Input for tests (see `test_input`): only on a backend without input devices.
    fn debug_input(&mut self, target: &str) -> (&'static str, String) {
        use crate::test_input::{chord, decode, place};

        let bad = |what: &str| ("400 Bad Request", format!("{{\"error\":\"{what}\"}}"));
        if !BackendData::TAKES_TEST_INPUT {
            return (
                "501 Not Implemented",
                "{\"error\":\"this backend takes input from its devices only\"}".to_string(),
            );
        }
        let (request, argument) = target.split_once('?').unwrap_or((target, ""));
        let argument = decode(argument);
        match request {
            "/key" => match chord(&argument) {
                Some(codes) => self.test_press(&codes),
                None => return bad("unknown key"),
            },
            "/type" => {
                let missing = self.test_type(&argument);
                if !missing.is_empty() {
                    return bad("no key for some of the characters");
                }
            }
            "/press" | "/release" => match argument.as_str() {
                "left" | "right" => self.test_button(argument == "right", request == "/press"),
                _ => return bad("a button is left or right"),
            },
            "/pointer" | "/click" => {
                let Some((x, y, word)) = place(&argument) else {
                    return bad("a place is X,Y");
                };
                if request == "/pointer" {
                    self.test_pointer(x, y);
                } else {
                    self.test_click(x, y, word == Some("right"));
                }
            }
            _ => return ("404 Not Found", "{\"error\":\"unknown request\"}".to_string()),
        }
        ("200 OK", "{\"done\":true}".to_string())
    }

    fn debug_state(&self) -> DebugState {
        let rectangle = |r: smithay::utils::Rectangle<i32, smithay::utils::Logical>| {
            [r.loc.x, r.loc.y, r.size.w, r.size.h]
        };
        let (infos, active_window) = self.window_list();
        let windows = infos
            .into_iter()
            .filter_map(|info| {
                let window = self.window_by_id(info.id)?;
                Some(DebugWindow {
                    tiling: match window.tiling() {
                        Tiling::Floating => "floating".to_owned(),
                        Tiling::Maximized => "maximized".to_owned(),
                        Tiling::Left => "left".to_owned(),
                        Tiling::Right => "right".to_owned(),
                        Tiling::Zone { layout, zone } => format!("zone {layout} {zone}"),
                    },
                    geometry: self.space.element_location(&window).map(|location| {
                        let size = window.geometry().size;
                        [location.x, location.y, size.w, size.h]
                    }),
                    server_side_decoration: window.header_height() > 0,
                    has_content: window.wl_surface().is_some_and(|surface| has_buffer(&surface)),
                    #[cfg(feature = "xwayland")]
                    x11: window.is_x11(),
                    #[cfg(not(feature = "xwayland"))]
                    x11: false,
                    info,
                })
            })
            .collect();
        let keyboard_focus = match self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus())
        {
            Some(KeyboardFocusTarget::Window(window)) => self
                .wm
                .windows()
                .find(|candidate| candidate.0 == window)
                .and_then(|candidate| candidate.id())
                .map(|id| format!("window:{id}"))
                .unwrap_or_else(|| "window:unmanaged".into()),
            Some(KeyboardFocusTarget::LayerSurface(layer)) => format!("layer:{}", layer.namespace()),
            Some(KeyboardFocusTarget::Popup(_)) => "popup".into(),
            None => "none".into(),
        };
        // The shell surfaces of an output that have drawn something, and the formats of
        // their buffers. The map of an output's layers is behind a lock that cannot be
        // taken twice: it is taken once here and let go before anything else is asked.
        let drawn_layers = |output: &smithay::output::Output| {
            let map = smithay::desktop::layer_map_for_output(output);
            let (names, formats): (Vec<String>, Vec<String>) = map
                .layers()
                .filter(|layer| has_buffer(layer.wl_surface()))
                .map(|layer| {
                    (
                        layer.namespace().to_string(),
                        buffer_format(layer.wl_surface()).unwrap_or_else(|| "unknown".into()),
                    )
                })
                .unzip();
            (names, formats)
        };
        let outputs = self
            .space
            .outputs()
            .map(|output| (output, drawn_layers(output)))
            .map(|(output, (layers, layer_formats))| DebugOutput {
                name: output.name(),
                geometry: rectangle(self.space.output_geometry(output).unwrap_or_default()),
                work_area: rectangle(self.work_area(output)),
                scale: output.current_scale().fractional_scale(),
                covered_by: output
                    .user_data()
                    .get::<crate::shell::FullscreenSurface>()
                    .and_then(|slot| slot.covering())
                    .and_then(|window| window.id()),
                layers,
                layer_formats,
            })
            .collect();
        DebugState {
            windows,
            active_window,
            keyboard_focus,
            outputs,
            switcher: self.wm.switcher().cloned(),
            visible_space: self.visible_space,
            overview: self.overview.clone(),
            locked: self.locked,
            keyboard: self.keyboard_settings.applied().map(|keyboard| {
                let (repeat_rate, repeat_delay) = keyboard.repeat();
                DebugKeyboard {
                    layouts: keyboard.xkb_layouts().0,
                    repeat_rate,
                    repeat_delay,
                }
            }),
            shell_running: self.shell.is_running(),
            wayland_display: self.socket_name.clone(),
            #[cfg(feature = "xwayland")]
            x11_display: self.xdisplay,
            #[cfg(not(feature = "xwayland"))]
            x11_display: None,
        }
    }
}
