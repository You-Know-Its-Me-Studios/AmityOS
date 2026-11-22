//! Settings > Displays (design screenshot 30): what the user chose for each display and
//! for night light ([`Displays`], kept in `displays.json`), and what the compositor says
//! of the displays it drives ([`Report`], written to the session's runtime folder for
//! Settings to read).
//!
//! The compositor reads [`Displays`] again within a second of a change and applies it: a
//! display's mode, scale and place, which one is the primary (the taskbar's, where new
//! windows open), and night light, which warms the displays' colours from sunset to
//! sunrise at the place of the computer's time zone, or always.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::Settings;

/// A display mode: its size in pixels and how often it is drawn, in millihertz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// 60000 for 60 Hz.
    pub refresh: u32,
}

impl Mode {
    /// "3840 × 2160"
    pub fn size_words(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    /// "144 Hz", "59.94 Hz"
    pub fn refresh_words(&self) -> String {
        let hertz = self.refresh as f64 / 1000.0;
        if (hertz - hertz.round()).abs() < 0.05 {
            format!("{} Hz", hertz.round())
        } else {
            format!("{hertz:.2} Hz")
        }
    }
}

/// What the user chose for one display.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    /// The display, as [`Reported::id`] names it.
    pub id: String,
    pub mode: Option<Mode>,
    /// 1.0 for 100 %.
    pub scale: Option<f64>,
    /// Its top left corner in the layout of all displays, in logical pixels.
    pub position: Option<(i32, i32)>,
    /// The taskbar's display, where new windows open.
    pub primary: bool,
}

/// When night light warms the colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Schedule {
    /// From sunset to sunrise at the place of the computer's time zone (21:00 to 07:00
    /// where that place is not known).
    #[default]
    Sunset,
    Always,
}

impl Schedule {
    pub const ALL: [Schedule; 2] = [Schedule::Sunset, Schedule::Always];
}

impl std::fmt::Display for Schedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Schedule::Sunset => "Schedule",
            Schedule::Always => "Always on",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NightLight {
    pub on: bool,
    pub schedule: Schedule,
    /// How warm, in kelvin.
    pub temperature: u32,
}

impl Default for NightLight {
    fn default() -> Self {
        NightLight {
            on: false,
            schedule: Schedule::Sunset,
            temperature: 4000,
        }
    }
}

/// Settings > Displays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Displays {
    pub displays: Vec<Chosen>,
    pub night_light: NightLight,
}

impl Settings for Displays {
    const NAME: &'static str = "displays";
}

impl Displays {
    /// The scales offered.
    pub const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];

    pub fn chosen(&self, id: &str) -> Option<&Chosen> {
        self.displays.iter().find(|chosen| chosen.id == id)
    }

    /// What is chosen for `id`, made when there is nothing yet.
    pub fn chosen_mut(&mut self, id: &str) -> &mut Chosen {
        if let Some(at) = self.displays.iter().position(|chosen| chosen.id == id) {
            return &mut self.displays[at];
        }
        self.displays.push(Chosen {
            id: id.to_owned(),
            ..Chosen::default()
        });
        self.displays.last_mut().expect("just pushed")
    }

    /// Makes `id` the primary display, and no other.
    pub fn set_primary(&mut self, id: &str) {
        self.chosen_mut(id);
        for chosen in &mut self.displays {
            chosen.primary = chosen.id == id;
        }
    }
}

/// A display as the compositor drives it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reported {
    /// Its maker, model and serial number as the display says them, or its connector's
    /// name when it says nothing: what [`Chosen::id`] names.
    pub id: String,
    /// The connector's name ("eDP-1", "HDMI-A-1"), which layer surfaces name.
    pub connector: String,
    pub make: String,
    pub model: String,
    /// The computer's own screen (eDP, LVDS, DSI), not one plugged in.
    pub built_in: bool,
    /// The modes it offers, the preferred one marked.
    pub modes: Vec<Mode>,
    pub preferred: Option<Mode>,
    pub current: Option<Mode>,
    pub scale: f64,
    /// Its top left corner in logical pixels.
    pub position: (i32, i32),
    pub primary: bool,
}

impl Reported {
    /// "Built-in", "External"
    pub fn kind(&self) -> &'static str {
        if self.built_in {
            "Built-in"
        } else {
            "External"
        }
    }

    /// Its size in logical pixels.
    pub fn logical(&self) -> (i32, i32) {
        let mode = self.current.unwrap_or(Mode {
            width: 0,
            height: 0,
            refresh: 0,
        });
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (
            (mode.width as f64 / scale).round() as i32,
            (mode.height as f64 / scale).round() as i32,
        )
    }
}

/// What the compositor says of its displays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub displays: Vec<Reported>,
    /// Whether night light warms the colours now.
    pub night_light_active: bool,
    /// Whether the displays can be warmed (the hardware's colour tables).
    pub night_light_possible: bool,
}

/// The session's runtime folder for AmityOS: `XDG_RUNTIME_DIR/amityos`.
pub fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("amityos"))
}

impl Report {
    pub fn path() -> Option<PathBuf> {
        runtime_dir().map(|dir| dir.join("displays.json"))
    }

    /// The report as the compositor wrote it last; `None` when there is none.
    pub fn read() -> Option<Report> {
        let text = fs::read_to_string(Report::path()?).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Writes the report in one step.
    pub fn write(&self) -> std::io::Result<()> {
        let Some(path) = Report::path() else {
            return Ok(());
        };
        crate::save_to(&path, self)
    }
}

/// Where a request to show each display's number is made: Settings writes it, the
/// compositor sees it within a second.
pub fn identify_path() -> Option<PathBuf> {
    runtime_dir().map(|dir| dir.join("identify-displays"))
}

/// The computer's time zone: what `/etc/localtime` points at, else `/etc/timezone`.
pub fn local_zone() -> Option<String> {
    if let Some(zone) = std::env::var("TZ")
        .ok()
        .map(|tz| tz.trim_start_matches(':').to_owned())
    {
        if zone.contains('/') && !zone.starts_with('/') {
            return Some(zone);
        }
    }
    if let Ok(target) = fs::read_link("/etc/localtime") {
        let text = target.to_string_lossy().into_owned();
        if let Some((_, zone)) = text.split_once("zoneinfo/") {
            return Some(zone.to_owned());
        }
    }
    fs::read_to_string("/etc/timezone")
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|zone| zone.contains('/'))
}

/// `+DDMM` or `+DDMMSS` as degrees.
fn degrees(text: &str, whole: usize) -> Option<f64> {
    let (sign, digits) = text.split_at(1);
    let sign = match sign {
        "+" => 1.0,
        "-" => -1.0,
        _ => return None,
    };
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize, to: usize| digits.get(from..to).and_then(|part| part.parse::<f64>().ok());
    let value = match digits.len() - whole {
        2 => part(0, whole)? + part(whole, whole + 2)? / 60.0,
        4 => part(0, whole)? + part(whole, whole + 2)? / 60.0 + part(whole + 2, whole + 4)? / 3600.0,
        _ => return None,
    };
    Some(sign * value)
}

/// The latitude and longitude of `zone`'s principal place, from the time zone database's
/// table (`zone1970.tab`).
pub fn zone_location(table: &str, zone: &str) -> Option<(f64, f64)> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut columns = line.split('\t');
            let (_, coordinates, name) = (columns.next()?, columns.next()?, columns.next()?);
            if name != zone {
                return None;
            }
            let split = coordinates[1..].find(['+', '-'])? + 1;
            let (latitude, longitude) = coordinates.split_at(split);
            Some((degrees(latitude, 2)?, degrees(longitude, 3)?))
        })
}

/// The place of the computer's time zone.
pub fn local_location() -> Option<(f64, f64)> {
    let zone = local_zone()?;
    ["/usr/share/zoneinfo/zone1970.tab", "/usr/share/zoneinfo/zone.tab"]
        .iter()
        .filter_map(|path| fs::read_to_string(Path::new(path)).ok())
        .find_map(|table| zone_location(&table, &zone))
}

/// Sunrise and sunset (seconds since 1970) of the day around `noon` (seconds since 1970,
/// near that day's noon at the place) at `latitude`, `longitude` (east positive); `None`
/// when the sun does not rise or does not set that day.
pub fn sun_times(noon: i64, latitude: f64, longitude: f64) -> Option<(i64, i64)> {
    let julian = noon as f64 / 86400.0 + 2440587.5;
    let n = (julian - 2451545.0 + 0.0008).round();
    let mean_noon = n - longitude / 360.0;
    let anomaly = (357.5291 + 0.98560028 * mean_noon).rem_euclid(360.0).to_radians();
    let centre = 1.9148 * anomaly.sin() + 0.02 * (2.0 * anomaly).sin() + 0.0003 * (3.0 * anomaly).sin();
    let ecliptic = (anomaly.to_degrees() + centre + 180.0 + 102.9372)
        .rem_euclid(360.0)
        .to_radians();
    let transit = 2451545.0 + mean_noon + 0.0053 * anomaly.sin() - 0.0069 * (2.0 * ecliptic).sin();
    let declination = (ecliptic.sin() * 23.4397f64.to_radians().sin()).asin();
    let latitude = latitude.to_radians();
    let hour = ((-0.833f64).to_radians().sin() - latitude.sin() * declination.sin())
        / (latitude.cos() * declination.cos());
    if !(-1.0..=1.0).contains(&hour) {
        return None;
    }
    let hour = hour.acos().to_degrees() / 360.0;
    let unix = |julian: f64| ((julian - 2440587.5) * 86400.0).round() as i64;
    Some((unix(transit - hour), unix(transit + hour)))
}

/// The red, green and blue factors of light of `kelvin` (1000 to 6500), white at 6500.
pub fn warmth(kelvin: u32) -> (f64, f64, f64) {
    let temperature = kelvin.clamp(1000, 6500) as f64 / 100.0;
    let red = 1.0;
    let green = (99.4708025861 * temperature.ln() - 161.1195681661) / 255.0;
    let blue = if temperature <= 19.0 {
        0.0
    } else {
        (138.5177312231 * (temperature - 10.0).ln() - 305.0447927307) / 255.0
    };
    // At 6500 the formula gives a little less than white: it is made white there.
    let (white_green, white_blue) = (
        (99.4708025861 * 65f64.ln() - 161.1195681661) / 255.0,
        (138.5177312231 * 55f64.ln() - 305.0447927307) / 255.0,
    );
    (
        red,
        (green / white_green).clamp(0.0, 1.0),
        (blue / white_blue).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "# comment\nGB,GG,IM,JE\t+513030-0000731\tEurope/London\nUS\t+404251-0740023\tAmerica/New_York\t\nAU\t-3352+15113\tAustralia/Sydney\n";

    #[test]
    fn a_zones_place_comes_from_the_table() {
        let (latitude, longitude) = zone_location(TABLE, "Europe/London").unwrap();
        assert!((latitude - 51.508).abs() < 0.01 && (longitude + 0.125).abs() < 0.01);
        let (latitude, longitude) = zone_location(TABLE, "America/New_York").unwrap();
        assert!((latitude - 40.714).abs() < 0.01 && (longitude + 74.007).abs() < 0.01);
        let (latitude, longitude) = zone_location(TABLE, "Australia/Sydney").unwrap();
        assert!((latitude + 33.867).abs() < 0.01 && (longitude - 151.217).abs() < 0.01);
        assert!(zone_location(TABLE, "Mars/Olympus").is_none());
    }

    #[test]
    fn the_sun_rises_and_sets_when_it_does() {
        // London, 21 June 2026: about 03:43 and 20:21 UTC.
        let noon = 1_782_043_200; // 2026-06-21 12:00 UTC
        let (rise, set) = sun_times(noon, 51.5, -0.12).unwrap();
        assert!((rise - (noon - 8 * 3600 - 17 * 60)).abs() < 600, "{rise}");
        assert!((set - (noon + 8 * 3600 + 21 * 60)).abs() < 600, "{set}");
        // Far in the north in June, the sun does not set.
        assert!(sun_times(noon, 78.0, 15.0).is_none());
    }

    #[test]
    fn warm_light_has_less_blue() {
        assert_eq!(warmth(6500), (1.0, 1.0, 1.0));
        let (red, green, blue) = warmth(4000);
        assert!(red == 1.0 && green < 1.0 && blue < green);
    }

    #[test]
    fn modes_are_said_as_people_read_them() {
        let mode = Mode {
            width: 3840,
            height: 2160,
            refresh: 144000,
        };
        assert_eq!(
            (mode.size_words(), mode.refresh_words()),
            ("3840 × 2160".to_owned(), "144 Hz".to_owned())
        );
        assert_eq!(
            Mode {
                refresh: 59940,
                ..mode
            }
            .refresh_words(),
            "59.94 Hz"
        );
        let mut displays = Displays::default();
        displays.set_primary("a");
        displays.set_primary("b");
        assert_eq!(displays.displays.iter().filter(|d| d.primary).count(), 1);
        assert!(displays.chosen("b").unwrap().primary);
    }
}
