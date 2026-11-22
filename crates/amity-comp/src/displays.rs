//! Settings > Displays (design screenshot 30) in the compositor: each display's mode,
//! scale and place as the settings have them, the primary display (the one the shell's
//! surfaces that name no display go to: the taskbar and its dialogs), night light, and a
//! report of the displays for Settings (`amity_config::displays`).
//!
//! The settings are looked at once a second (`displays_tick`) and applied when they
//! changed; the report is written when what it says changed.

use std::time::{Instant, SystemTime};

use amity_config::{
    displays::{self, Displays, Mode, Report, Reported},
    Settings as _,
};
use smithay::{
    desktop::{layer_map_for_output, LayerSurface},
    output::{Mode as OutputMode, Output, Scale},
    utils::{Logical, Point},
};
use tracing::{info, warn};

use crate::state::{AmityState, Backend};

/// What the compositor knows of a display beyond its current state: set by the backend
/// when it is connected.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Maker, model and serial number, or the connector's name: what the settings use.
    pub id: String,
    pub make: String,
    pub model: String,
    pub built_in: bool,
    pub modes: Vec<Mode>,
    pub preferred: Option<Mode>,
}

/// A layer surface that asked for a display of its own (the shell's backgrounds): it
/// stays there when the primary display changes.
pub struct NamedOutput;

/// What was applied and written, and when the settings were looked at.
#[derive(Debug, Default)]
pub struct DisplayKeeper {
    stamp: Option<SystemTime>,
    applied: Option<Displays>,
    identify: Option<SystemTime>,
    night: Option<bool>,
    night_possible: bool,
    written: Option<Report>,
    primary: Option<String>,
    looked: Option<Instant>,
    /// The displays the settings were applied to, by name: a display that comes or goes
    /// has them applied again.
    outputs: Vec<String>,
    /// When night light's hours were last looked at: every half minute, and whenever the
    /// settings change.
    night_looked: Option<Instant>,
}

pub fn mode_of(mode: OutputMode) -> Mode {
    Mode {
        width: mode.size.w.max(0) as u32,
        height: mode.size.h.max(0) as u32,
        refresh: mode.refresh.max(0) as u32,
    }
}

pub fn output_mode(mode: Mode) -> OutputMode {
    OutputMode {
        size: (mode.width as i32, mode.height as i32).into(),
        refresh: mode.refresh as i32,
    }
}

/// Whether a connector is the computer's own screen.
pub fn built_in(connector: &str) -> bool {
    ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|kind| connector.starts_with(kind))
}

/// The id of a display: maker, model and serial number when it says them, else its
/// connector's name.
pub fn display_id(connector: &str, make: &str, model: &str, serial: Option<&str>) -> String {
    let known = |part: &str| !part.is_empty() && part != "Unknown";
    if known(make) || known(model) {
        let mut id = format!("{make} {model}");
        if let Some(serial) = serial.filter(|serial| !serial.trim().is_empty()) {
            id.push(' ');
            id.push_str(serial.trim());
        }
        id
    } else {
        connector.to_owned()
    }
}

/// The facts of an output (set by its backend), or what its state says.
pub fn facts_of(output: &Output) -> Facts {
    if let Some(facts) = output.user_data().get::<Facts>() {
        return facts.clone();
    }
    let modes: Vec<Mode> = output.modes().into_iter().map(mode_of).collect();
    Facts {
        id: output.name(),
        make: output.physical_properties().make,
        model: output.physical_properties().model,
        built_in: built_in(&output.name()),
        preferred: output.preferred_mode().map(mode_of),
        modes,
    }
}

/// Where displays stand: those with a place keep it, the others follow at the right of
/// the rightmost, top-aligned; the whole is moved so that its top left corner is 0,0.
pub fn arrange(sizes: &[(Option<(i32, i32)>, (i32, i32))]) -> Vec<(i32, i32)> {
    let mut places: Vec<Option<(i32, i32)>> = sizes.iter().map(|(place, _)| *place).collect();
    // Two that would overlap: the later one loses its place.
    for at in 0..places.len() {
        if let Some((x, y)) = places[at] {
            let (w, h) = sizes[at].1;
            let overlaps = (0..at).any(|before| {
                places[before].is_some_and(|(bx, by)| {
                    let (bw, bh) = sizes[before].1;
                    x < bx + bw && bx < x + w && y < by + bh && by < y + h
                })
            });
            if overlaps {
                places[at] = None;
            }
        }
    }
    let mut right = places
        .iter()
        .zip(sizes)
        .filter_map(|(place, (_, (w, _)))| place.map(|(x, _)| x + w))
        .max()
        .unwrap_or(0);
    let top = places
        .iter()
        .filter_map(|place| place.map(|(_, y)| y))
        .min()
        .unwrap_or(0);
    let mut out = Vec::with_capacity(places.len());
    for (place, (_, (w, _))) in places.iter().zip(sizes) {
        match place {
            Some(place) => out.push(*place),
            None => {
                out.push((right, top));
                right += w;
            }
        }
    }
    let (min_x, min_y) = (
        out.iter().map(|(x, _)| *x).min().unwrap_or(0),
        out.iter().map(|(_, y)| *y).min().unwrap_or(0),
    );
    out.iter().map(|(x, y)| (x - min_x, y - min_y)).collect()
}

/// Whether night light warms the colours at `now` (seconds since 1970), with `local`
/// giving a time's local hour and minute as minutes after midnight.
pub fn night_now(
    settings: &displays::NightLight,
    now: i64,
    location: Option<(f64, f64)>,
    local_minutes: impl Fn(i64) -> i64,
) -> bool {
    if !settings.on {
        return false;
    }
    match settings.schedule {
        displays::Schedule::Always => true,
        displays::Schedule::Sunset => {
            let sun = location.and_then(|(latitude, longitude)| {
                // The sun's day nearest to now at that place.
                let noon = now - now.rem_euclid(86400) + 43200 - (longitude / 15.0 * 3600.0) as i64;
                displays::sun_times(noon, latitude, longitude)
            });
            let minutes = local_minutes(now);
            let (rise, set) = match sun {
                Some((rise, set)) => (local_minutes(rise), local_minutes(set)),
                // Without a place, from 21:00 to 07:00.
                None => (7 * 60, 21 * 60),
            };
            minutes >= set || minutes < rise
        }
    }
}

impl<B: Backend> AmityState<B> {
    /// Looks at the settings and the request to identify the displays, applies what
    /// changed, and writes the report. Called once a second.
    pub fn displays_tick(&mut self) {
        let stamp = Displays::stamp();
        let outputs: Vec<String> = self.space.outputs().map(Output::name).collect();
        let changed = self.displays.applied.is_none()
            || stamp != self.displays.stamp
            || outputs != self.displays.outputs;
        if changed {
            self.displays.stamp = stamp;
            self.displays.outputs = outputs;
            let settings = Displays::load();
            // Recorded first: what is applied asks which display is the primary one.
            self.displays.applied = Some(settings.clone());
            self.apply_displays(&settings);
        }
        let night_due = changed
            || self
                .displays
                .night_looked
                .is_none_or(|looked| looked.elapsed().as_secs() >= 30);
        if night_due {
            self.displays.night_looked = Some(Instant::now());
            self.apply_night_light();
        }
        self.identify_if_asked();
        self.write_display_report();
        self.displays.looked = Some(Instant::now());
    }

    /// The primary display: the one the settings name, else the first.
    pub fn primary_output(&self) -> Option<Output> {
        let wanted = self
            .displays
            .applied
            .as_ref()
            .and_then(|settings| settings.displays.iter().find(|chosen| chosen.primary))
            .map(|chosen| chosen.id.clone());
        self.space
            .outputs()
            .find(|output| wanted.as_deref() == Some(facts_of(output).id.as_str()))
            .or_else(|| self.space.outputs().next())
            .cloned()
    }

    /// Applies the settings to the connected displays.
    pub fn apply_displays(&mut self, settings: &Displays) {
        let outputs: Vec<Output> = self.space.outputs().cloned().collect();
        for output in &outputs {
            let facts = facts_of(output);
            let chosen = settings.chosen(&facts.id);
            let current = output.current_mode().map(mode_of);
            let wanted = chosen
                .and_then(|chosen| chosen.mode)
                .filter(|mode| facts.modes.contains(mode))
                .or(facts.preferred)
                .or(current);
            if let Some(wanted) = wanted.filter(|wanted| Some(*wanted) != current) {
                if self.backend_data.use_mode(output, output_mode(wanted)) {
                    output.change_current_state(Some(output_mode(wanted)), None, None, None);
                    info!(output = output.name(), ?wanted, "display mode changed");
                } else {
                    warn!(
                        output = output.name(),
                        ?wanted,
                        "the display mode could not be used"
                    );
                }
            }
            let scale = chosen.and_then(|chosen| chosen.scale).filter(|scale| {
                Displays::SCALES
                    .iter()
                    .any(|offered| (offered - scale).abs() < 0.001)
            });
            if let Some(scale) = scale {
                if (output.current_scale().fractional_scale() - scale).abs() > 0.001 {
                    output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
                }
            }
        }
        // Places, from the sizes the displays have now.
        let sizes: Vec<(Option<(i32, i32)>, (i32, i32))> = outputs
            .iter()
            .map(|output| {
                let facts = facts_of(output);
                let place = settings.chosen(&facts.id).and_then(|chosen| chosen.position);
                let size = output
                    .current_mode()
                    .map(|mode| {
                        let scale = output.current_scale().fractional_scale();
                        (
                            (mode.size.w as f64 / scale).round() as i32,
                            (mode.size.h as f64 / scale).round() as i32,
                        )
                    })
                    .unwrap_or((0, 0));
                (place, size)
            })
            .collect();
        for (output, (x, y)) in outputs.iter().zip(arrange(&sizes)) {
            let location: Point<i32, Logical> = (x, y).into();
            if self.space.output_geometry(output).map(|geometry| geometry.loc) != Some(location) {
                output.change_current_state(None, None, None, Some(location));
                self.space.map_output(output, location);
            }
            layer_map_for_output(output).arrange();
            self.backend_data.reset_buffers(output);
        }
        self.move_shell_surfaces();
        self.bring_windows_into_view();
    }

    /// Puts the shell's surfaces that name no display on the primary one.
    fn move_shell_surfaces(&mut self) {
        let Some(primary) = self.primary_output() else {
            return;
        };
        let name = primary.name();
        if self.displays.primary.as_deref() == Some(name.as_str()) {
            return;
        }
        let first = self.displays.primary.is_none();
        self.displays.primary = Some(name);
        if first && self.space.outputs().next() == Some(&primary) {
            return;
        }
        let others: Vec<Output> = self
            .space
            .outputs()
            .filter(|output| *output != &primary)
            .cloned()
            .collect();
        let mut moving: Vec<LayerSurface> = Vec::new();
        for output in &others {
            let mut map = layer_map_for_output(output);
            let leaving: Vec<LayerSurface> = map
                .layers()
                .filter(|layer| layer.user_data().get::<NamedOutput>().is_none())
                .cloned()
                .collect();
            for layer in &leaving {
                map.unmap_layer(layer);
            }
            map.arrange();
            moving.extend(leaving);
        }
        let mut map = layer_map_for_output(&primary);
        for layer in moving {
            if let Err(error) = map.map_layer(&layer) {
                warn!(
                    ?error,
                    "a shell surface could not be moved to the primary display"
                );
            }
        }
        map.arrange();
    }

    /// Windows that stand on no display any more are put on the primary one.
    fn bring_windows_into_view(&mut self) {
        let Some(primary) = self.primary_output() else {
            return;
        };
        let Some(area) = self.space.output_geometry(&primary) else {
            return;
        };
        let windows: Vec<_> = self.space.elements().cloned().collect();
        for window in windows {
            let Some(geometry) = self.space.element_geometry(&window) else {
                continue;
            };
            let centre = Point::<f64, Logical>::from((
                geometry.loc.x as f64 + geometry.size.w as f64 / 2.0,
                geometry.loc.y as f64 + geometry.size.h as f64 / 2.0,
            ));
            if self.space.output_under(centre).next().is_none() {
                let location = area.loc + Point::from((40, 40));
                self.space.map_element(window, location, false);
            }
        }
    }

    fn apply_night_light(&mut self) {
        let settings = self
            .displays
            .applied
            .as_ref()
            .map(|settings| settings.night_light.clone())
            .unwrap_or_default();
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|since| since.as_secs() as i64)
            .unwrap_or(0);
        let active = night_now(&settings, now, displays::local_location(), local_minutes);
        if self.displays.night == Some(active) {
            return;
        }
        let warmth = active.then(|| displays::warmth(settings.temperature));
        self.displays.night_possible = self.backend_data.set_warmth(warmth);
        self.displays.night = Some(active);
        info!(active, possible = self.displays.night_possible, "night light");
    }

    /// Shows each display's number when Settings asked for it (its request is new).
    fn identify_if_asked(&mut self) {
        let Some(path) = displays::identify_path() else {
            return;
        };
        let stamp = std::fs::metadata(&path)
            .and_then(|metadata| metadata.modified())
            .ok();
        if stamp.is_none() || stamp == self.displays.identify {
            return;
        }
        let first_look = self.displays.identify.is_none() && self.displays.looked.is_none();
        self.displays.identify = stamp;
        // A request older than ten seconds (from before this compositor started) is old.
        let fresh = stamp
            .and_then(|stamp| SystemTime::now().duration_since(stamp).ok())
            .is_some_and(|age| age.as_secs() < 10);
        if first_look && !fresh {
            return;
        }
        let report = self.display_report();
        let numbered = report
            .displays
            .iter()
            .enumerate()
            .map(|(at, display)| (display.connector.clone(), at as u32 + 1))
            .collect();
        self.shell_send(&amity_ipc::CompositorMessage::IdentifyDisplays { displays: numbered });
    }

    /// The displays as they are, the primary first, then by place.
    pub fn display_report(&self) -> Report {
        let primary = self.primary_output();
        let mut displays: Vec<Reported> = self
            .space
            .outputs()
            .map(|output| {
                let facts = facts_of(output);
                let position = self
                    .space
                    .output_geometry(output)
                    .map(|geometry| (geometry.loc.x, geometry.loc.y))
                    .unwrap_or((0, 0));
                Reported {
                    id: facts.id,
                    connector: output.name(),
                    make: facts.make,
                    model: facts.model,
                    built_in: facts.built_in,
                    modes: facts.modes,
                    preferred: facts.preferred,
                    current: output.current_mode().map(mode_of),
                    scale: output.current_scale().fractional_scale(),
                    position,
                    primary: primary.as_ref() == Some(output),
                }
            })
            .collect();
        displays.sort_by_key(|display| (!display.primary, display.position.0, display.position.1));
        Report {
            displays,
            night_light_active: self.displays.night.unwrap_or(false),
            night_light_possible: self.displays.night_possible,
        }
    }

    fn write_display_report(&mut self) {
        let report = self.display_report();
        if self.displays.written.as_ref() == Some(&report) {
            return;
        }
        if let Err(error) = report.write() {
            warn!(%error, "the report of the displays was not written");
            return;
        }
        self.displays.written = Some(report);
    }

    /// Whether night light warms the colours now, and whether it could (debug state).
    pub fn night_light_state(&self) -> (bool, bool) {
        (self.displays.night.unwrap_or(false), self.displays.night_possible)
    }
}

/// A time's local hour and minute as minutes after midnight.
fn local_minutes(time: i64) -> i64 {
    // SAFETY: localtime_r only writes into the struct it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let seconds = time as libc::time_t;
        if libc::localtime_r(&seconds, &mut tm).is_null() {
            return time.rem_euclid(86400) / 60;
        }
        tm.tm_hour as i64 * 60 + tm.tm_min as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_without_a_place_follow_at_the_right() {
        let sizes = [(None, (1440, 900)), (None, (1280, 800))];
        assert_eq!(arrange(&sizes), [(0, 0), (1440, 0)]);
        // A display placed left of another: the whole moves so that it starts at 0,0.
        let sizes = [(Some((0, 0)), (1440, 900)), (Some((-1280, 47)), (1280, 800))];
        assert_eq!(arrange(&sizes), [(1280, 0), (0, 47)]);
        // Two that would overlap: the second loses its place.
        let sizes = [(Some((0, 0)), (1440, 900)), (Some((100, 100)), (1280, 800))];
        assert_eq!(arrange(&sizes), [(0, 0), (1440, 0)]);
    }

    #[test]
    fn displays_are_named_by_what_they_say() {
        assert_eq!(
            display_id("HDMI-A-1", "Dell", "U2723QE", Some("ABC123")),
            "Dell U2723QE ABC123"
        );
        assert_eq!(display_id("eDP-1", "Unknown", "Unknown", None), "eDP-1");
        assert!(built_in("eDP-1") && !built_in("HDMI-A-1"));
    }

    #[test]
    fn night_light_follows_its_schedule() {
        let mut settings = displays::NightLight::default();
        let minutes = |time: i64| time.rem_euclid(86400) / 60;
        assert!(!night_now(&settings, 0, None, minutes));
        settings.on = true;
        // Without a place: 21:00 to 07:00.
        assert!(night_now(&settings, 22 * 3600, None, minutes));
        assert!(night_now(&settings, 6 * 3600, None, minutes));
        assert!(!night_now(&settings, 12 * 3600, None, minutes));
        settings.schedule = displays::Schedule::Always;
        assert!(night_now(&settings, 12 * 3600, None, minutes));
    }
}
