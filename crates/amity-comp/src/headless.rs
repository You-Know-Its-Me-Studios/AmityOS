//! Headless backend: the compositor renders into an off-screen buffer of a fixed size.
//!
//! No display server, GPU or input device is needed (Mesa's surfaceless EGL platform).
//! It exists to measure the interface: with the debug socket enabled,
//! `GET /capture?PATH` writes the next settled frame to `PATH` as a binary PPM image.
//! The design verification captures every screen this way at the size and scale of its
//! reference (`AMITY_COMP_HEADLESS_SIZE=2880x1800`, `AMITY_COMP_HEADLESS_SCALE=2`).
//!
//! Clients use shared-memory buffers here; there is no DMA-BUF global.

use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{native::EGLSurfacelessDisplay, EGLContext, EGLDisplay},
        renderer::{
            damage::OutputDamageTracker,
            gles::{GlesRenderer, GlesTexture},
            Bind, ExportMem, ImportMemWl, Offscreen,
        },
    },
    input::keyboard::LedState,
    output::{Mode, Output, PhysicalProperties, Scale as OutputScale, Subpixel},
    reexports::{
        calloop::EventLoop,
        wayland_protocols::wp::presentation_time::server::wp_presentation_feedback,
        wayland_server::{protocol::wl_surface, Display},
    },
    utils::{Physical, Rectangle, Size, Transform},
    wayland::presentation::Refresh,
};
use tracing::{error, info, warn};

use crate::{
    effects::Effects,
    render::{render_output_gles, CustomRenderElements},
    state::{take_presentation_feedback, AmityState, Backend},
};

pub const OUTPUT_NAME: &str = "headless";
pub const SIZE_ENV: &str = "AMITY_COMP_HEADLESS_SIZE";
pub const SCALE_ENV: &str = "AMITY_COMP_HEADLESS_SCALE";
/// Positions for the windows that open, in order: `X,Y;X,Y`. A capture needs a window
/// where its reference has it.
pub const PLACE_ENV: &str = "AMITY_COMP_HEADLESS_PLACE";
/// Displays beside the one that is drawn, for the checks of Settings > Displays:
/// `NAME:WxH@HZ,WxH@HZ[:built-in];...`, the first mode the preferred one. They are not
/// drawn.
pub const DISPLAYS_ENV: &str = "AMITY_COMP_HEADLESS_DISPLAYS";

/// A frame counts as settled when nothing was redrawn for this long.
const SETTLE: Duration = Duration::from_millis(400);
/// A capture is written at the latest this long after it was asked for.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(8);
const FRAME: Duration = Duration::from_millis(16);

pub struct HeadlessData {
    renderer: GlesRenderer,
    target: GlesTexture,
    size: Size<i32, Physical>,
    damage_tracker: OutputDamageTracker,
    effects: Effects,
    full_redraw: u8,
    /// What night light asked for (nothing is drawn warmer: the frames are measured).
    pub warmth: Option<(f64, f64, f64)>,
}

impl Backend for HeadlessData {
    const CAN_CAPTURE: bool = true;
    const TAKES_TEST_INPUT: bool = true;

    fn seat_name(&self) -> String {
        String::from("headless")
    }
    fn reset_buffers(&mut self, _output: &Output) {
        self.full_redraw = 2;
    }
    fn early_import(&mut self, _surface: &wl_surface::WlSurface) {}
    fn update_led_state(&mut self, _led_state: LedState) {}
    fn use_mode(&mut self, output: &Output, mode: Mode) -> bool {
        // The drawn display keeps its size; the others take any mode they offer.
        if output.name() == OUTPUT_NAME {
            mode.size == self.size
        } else {
            output.modes().contains(&mode)
        }
    }
    fn set_warmth(&mut self, factors: Option<(f64, f64, f64)>) -> bool {
        self.warmth = factors;
        true
    }
}

/// A display that is not drawn: its name, modes (the first preferred) and whether it is
/// the computer's own.
#[derive(Debug, PartialEq)]
pub struct ExtraDisplay {
    pub name: String,
    pub modes: Vec<Mode>,
    pub built_in: bool,
}

/// Parses `NAME:WxH@HZ,WxH@HZ[:built-in];...`; malformed parts are skipped.
pub fn parse_displays(text: &str) -> Vec<ExtraDisplay> {
    text.split(';')
        .filter_map(|part| {
            let mut fields = part.trim().split(':');
            let name = fields.next()?.trim().to_owned();
            let modes: Vec<Mode> = fields
                .next()?
                .split(',')
                .filter_map(|mode| {
                    let (size, hertz) = mode.trim().split_once('@')?;
                    let (w, h) = parse_size(size)?;
                    let hertz: f64 = hertz.trim().parse().ok()?;
                    Some(Mode {
                        size: (w, h).into(),
                        refresh: (hertz * 1000.0).round() as i32,
                    })
                })
                .collect();
            let built_in = fields.next().is_some_and(|kind| kind.trim() == "built-in");
            (!name.is_empty() && !modes.is_empty()).then_some(ExtraDisplay {
                name,
                modes,
                built_in,
            })
        })
        .collect()
}

/// Parses `WIDTHxHEIGHT` in physical pixels.
pub fn parse_size(text: &str) -> Option<(i32, i32)> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let (w, h) = (w.parse::<i32>().ok()?, h.parse::<i32>().ok()?);
    ((320..=16384).contains(&w) && (200..=16384).contains(&h)).then_some((w, h))
}

/// Parses `X,Y;X,Y` into positions; malformed parts are skipped.
pub fn parse_places(text: &str) -> Vec<(i32, i32)> {
    text.split(';')
        .filter_map(|part| {
            let (x, y) = part.trim().split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}

/// Parses an output scale between 1 and 4.
pub fn parse_scale(text: &str) -> Option<f64> {
    let scale = text.trim().parse::<f64>().ok()?;
    (1.0..=4.0).contains(&scale).then_some(scale)
}

fn write_ppm(path: &Path, size: Size<i32, Physical>, rgba: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("partial");
    let mut out = BufWriter::new(File::create(&temporary)?);
    write!(out, "P6\n{} {}\n255\n", size.w, size.h)?;
    for pixel in rgba.chunks_exact(4) {
        out.write_all(&pixel[..3])?;
    }
    out.flush()?;
    drop(out);
    std::fs::rename(temporary, path)
}

pub fn run_headless() {
    let (width, height) = std::env::var(SIZE_ENV)
        .ok()
        .and_then(|text| parse_size(&text))
        .unwrap_or((1440, 900));
    let scale = std::env::var(SCALE_ENV)
        .ok()
        .and_then(|text| parse_scale(&text))
        .unwrap_or(1.0);
    let size: Size<i32, Physical> = (width, height).into();

    let mut event_loop = EventLoop::try_new().unwrap();
    let display = Display::new().unwrap();
    let mut display_handle = display.handle();

    let renderer = unsafe { EGLDisplay::new(EGLSurfacelessDisplay) }
        .and_then(|egl| EGLContext::new(&egl))
        .map_err(|err| err.to_string())
        .and_then(|context| unsafe { GlesRenderer::new(context) }.map_err(|err| err.to_string()));
    let mut renderer = match renderer {
        Ok(renderer) => renderer,
        Err(err) => {
            error!("Failed to initialize the headless renderer: {}", err);
            return;
        }
    };
    let target: GlesTexture = match renderer.create_buffer(Fourcc::Abgr8888, (width, height).into()) {
        Ok(target) => target,
        Err(err) => {
            error!(
                "Failed to create the {}x{} off-screen buffer: {}",
                width, height, err
            );
            return;
        }
    };

    let mode = Mode {
        size,
        refresh: 60_000,
    };
    let output = Output::new(
        OUTPUT_NAME.to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "AmityOS".into(),
            model: "Headless".into(),
        },
    );
    let _global = output.create_global::<AmityState<HeadlessData>>(&display.handle());
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        Some(OutputScale::Fractional(scale)),
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    let effects = match Effects::new(&mut renderer) {
        Ok(effects) => effects,
        Err(err) => {
            error!("Failed to compile the effect shaders: {}", err);
            return;
        }
    };
    let data = HeadlessData {
        renderer,
        target,
        size,
        damage_tracker: OutputDamageTracker::from_output(&output),
        effects,
        full_redraw: 2,
        warmth: None,
    };
    let mut state = AmityState::init(display, event_loop.handle(), data, true);
    let shm_formats = crate::formats::shm_formats(state.backend_data.renderer.shm_formats());
    state.shm_state.update_formats(shm_formats);
    state.space.map_output(&output, (0, 0));
    // Displays beside it, which are not drawn, at its right.
    let mut right = (f64::from(width) / scale).round() as i32;
    let mut extra_outputs = Vec::new();
    for extra in std::env::var(DISPLAYS_ENV)
        .ok()
        .map(|text| parse_displays(&text))
        .unwrap_or_default()
    {
        let output = Output::new(
            extra.name.clone(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Unknown".into(),
                model: "Unknown".into(),
            },
        );
        let global = output.create_global::<AmityState<HeadlessData>>(&display_handle);
        for mode in &extra.modes {
            output.add_mode(*mode);
        }
        let preferred = extra.modes[0];
        output.set_preferred(preferred);
        output.change_current_state(
            Some(preferred),
            Some(Transform::Normal),
            Some(OutputScale::Integer(1)),
            Some((right, 0).into()),
        );
        output.user_data().insert_if_missing(|| crate::displays::Facts {
            id: extra.name.clone(),
            make: String::new(),
            model: String::new(),
            built_in: extra.built_in,
            modes: extra
                .modes
                .iter()
                .map(|mode| crate::displays::mode_of(*mode))
                .collect(),
            preferred: Some(crate::displays::mode_of(preferred)),
        });
        state.space.map_output(&output, (right, 0));
        right += preferred.size.w;
        extra_outputs.push((output, global));
    }
    if let Ok(places) = std::env::var(PLACE_ENV) {
        state.wm.placements = parse_places(&places).into_iter().map(Into::into).collect();
    }
    state.session_ready();

    info!(
        width,
        height, scale, "Headless output ready, starting the main loop."
    );

    let mut last_damage = Instant::now();
    let mut capture: Option<(PathBuf, Instant)> = None;

    while state.running.load(Ordering::SeqCst) {
        if let Some(path) = state.capture_request.take() {
            // Redraw everything, so that the capture cannot contain a stale region.
            state.backend_data.full_redraw = 2;
            capture = Some((path, Instant::now()));
        }

        let frame_target = state.clock.now() + FRAME;
        state.pre_repaint(&output, frame_target);

        let thumbnails = state.overview_thumbnails(&output);
        // A screenshot or a recording wants the frame drawn now.
        let wants_frame = state.wants_frame(&output);
        let locked = state.locked;
        let mut read = None;
        let space = &state.space;
        let glass = &state.glass;
        let data = &mut state.backend_data;
        data.full_redraw = data.full_redraw.saturating_sub(1);
        let age = if data.full_redraw > 0 { 0 } else { 1 };
        let forced = data.full_redraw > 0;

        let rendered = match data.renderer.bind(&mut data.target) {
            Ok(mut framebuffer) => {
                match render_output_gles(
                    &output,
                    space,
                    Vec::<CustomRenderElements<GlesRenderer>>::new(),
                    &mut data.renderer,
                    &mut framebuffer,
                    &mut data.damage_tracker,
                    age,
                    &mut data.effects,
                    glass,
                    &thumbnails,
                    locked,
                ) {
                    Ok(result) => {
                        let damaged = result.damage.is_some();
                        let states = result.states;
                        if damaged && !forced {
                            last_damage = Instant::now();
                        }
                        let due = capture.as_ref().is_some_and(|(_, asked)| {
                            !forced && (last_damage.elapsed() >= SETTLE || asked.elapsed() >= CAPTURE_TIMEOUT)
                        });
                        if due {
                            let (path, _) = capture.take().unwrap();
                            let written = data
                                .renderer
                                .copy_framebuffer(
                                    &framebuffer,
                                    Rectangle::from_size((width, height).into()),
                                    Fourcc::Abgr8888,
                                )
                                .and_then(|mapping| {
                                    data.renderer
                                        .map_texture(&mapping)
                                        .map(|pixels| write_ppm(&path, data.size, pixels))
                                });
                            match written {
                                Ok(Ok(())) => info!(path = %path.display(), "frame captured"),
                                Ok(Err(err)) => {
                                    warn!(path = %path.display(), %err, "could not write the capture")
                                }
                                Err(err) => warn!(%err, "could not read the frame back"),
                            }
                        }
                        if wants_frame {
                            read = Some(
                                data.renderer
                                    .copy_framebuffer(
                                        &framebuffer,
                                        Rectangle::from_size((width, height).into()),
                                        Fourcc::Abgr8888,
                                    )
                                    .and_then(|mapping| {
                                        data.renderer.map_texture(&mapping).map(<[u8]>::to_vec)
                                    })
                                    .map(|pixels| (data.size, pixels))
                                    .map_err(|error| error.to_string()),
                            );
                        }
                        Some((damaged, states))
                    }
                    Err(err) => {
                        warn!("Rendering error: {:?}", err);
                        None
                    }
                }
            }
            Err(err) => {
                warn!("Could not bind the off-screen buffer: {}", err);
                None
            }
        };

        if let Some((damaged, states)) = rendered {
            if damaged {
                let mut feedback = take_presentation_feedback(&output, &state.space, &states);
                feedback.presented(
                    frame_target,
                    Refresh::fixed(FRAME),
                    0,
                    wp_presentation_feedback::Kind::Vsync,
                );
            }
            state.post_repaint(&output, frame_target, None, &states);
        }
        if let Some(read) = read {
            state.frame_read(&output, read);
        }

        if event_loop.dispatch(Some(FRAME), &mut state).is_err() {
            state.running.store(false, Ordering::SeqCst);
        } else {
            state.housekeeping();
            state.space.refresh();
            state.popups.cleanup();
            display_handle.flush_clients().unwrap();
        }
    }
    // The session's windows as they were last.
    state.restore_tick();
    state.stop_shell();
}

#[cfg(test)]
mod tests {
    use super::{parse_places, parse_scale, parse_size};

    #[test]
    fn places_are_pairs_separated_by_semicolons() {
        assert_eq!(parse_places("120,40"), [(120, 40)]);
        assert_eq!(parse_places("120,40; 61,28"), [(120, 40), (61, 28)]);
        assert_eq!(parse_places("120;x,1;7,8"), [(7, 8)]);
        assert!(parse_places("").is_empty());
    }

    #[test]
    fn sizes_are_width_by_height_in_range() {
        assert_eq!(parse_size("2880x1800"), Some((2880, 1800)));
        assert_eq!(parse_size(" 1440X900 "), Some((1440, 900)));
        assert_eq!(parse_size("1440"), None);
        assert_eq!(parse_size("0x900"), None);
        assert_eq!(parse_size("99999x900"), None);
    }

    #[test]
    fn scales_are_between_one_and_four() {
        assert_eq!(parse_scale("2"), Some(2.0));
        assert_eq!(parse_scale("1.5"), Some(1.5));
        assert_eq!(parse_scale("0.5"), None);
        assert_eq!(parse_scale("eight"), None);
    }
}
