//! The system code behind Settings > Sound (design screenshot 32): what the sound server
//! (PipeWire, with WirePlumber) has, read from `pw-dump`, changed with `wpctl`, and how
//! loud the default output and input are, measured from a recording stream (`pw-record`).

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use serde_json::Value;

/// A device: an output (a sink) or an input (a source).
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// PipeWire's number for it, which `wpctl` takes.
    pub id: u32,
    /// Its node name, which the defaults name.
    pub name: String,
    /// What it is called for people ("Built-in Audio Analog Stereo").
    pub description: String,
    /// From 0 to 1, as `wpctl` says it (the cube root of the amplitude).
    pub volume: f32,
    pub muted: bool,
}

/// An application that is playing sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: u32,
    /// The application's name as it gives it.
    pub application: String,
    /// The name of its icon in the icon theme, when it gives one.
    pub icon: Option<String>,
    /// Its program, which can find its icon when it gives none.
    pub binary: Option<String>,
    pub volume: f32,
    pub muted: bool,
}

/// What the sound server has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub streams: Vec<Stream>,
    /// The node names of the default output and input.
    pub default_output: Option<String>,
    pub default_input: Option<String>,
}

impl Sound {
    pub fn output(&self) -> Option<&Device> {
        default_of(&self.outputs, self.default_output.as_deref())
    }

    pub fn input(&self) -> Option<&Device> {
        default_of(&self.inputs, self.default_input.as_deref())
    }
}

/// The default device, or the first when none is named.
fn default_of<'a>(devices: &'a [Device], name: Option<&str>) -> Option<&'a Device> {
    name.and_then(|name| devices.iter().find(|device| device.name == name))
        .or_else(|| devices.first())
}

/// The volume and mute of a node's `Props`, as `wpctl` says them.
fn volume_of(info: &Value) -> (f32, bool) {
    let props = info
        .pointer("/params/Props")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|props| props.get("channelVolumes").is_some()));
    let Some(props) = props else {
        return (1.0, false);
    };
    let channels: Vec<f64> = props
        .get("channelVolumes")
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let linear = if channels.is_empty() {
        1.0
    } else {
        channels.iter().sum::<f64>() / channels.len() as f64
    };
    let muted = props.get("mute").and_then(Value::as_bool).unwrap_or(false);
    // WirePlumber shows and takes volumes on a cubic scale.
    ((linear.max(0.0).cbrt() as f32).clamp(0.0, 1.5), muted)
}

fn text(props: &Value, key: &str) -> Option<String> {
    props
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// The sound server's state from `pw-dump`'s output.
pub fn parse(dump: &str) -> Result<Sound, String> {
    let objects: Vec<Value> = serde_json::from_str(dump)
        .map_err(|error| format!("the sound server's description cannot be read: {error}"))?;
    let mut sound = Sound::default();
    for object in &objects {
        let kind = object.get("type").and_then(Value::as_str).unwrap_or_default();
        let id = object.get("id").and_then(Value::as_u64).unwrap_or_default() as u32;
        if kind == "PipeWire:Interface:Metadata" {
            if object.pointer("/props/metadata.name").and_then(Value::as_str) != Some("default") {
                continue;
            }
            for entry in object
                .get("metadata")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let key = entry.get("key").and_then(Value::as_str).unwrap_or_default();
                let name = entry
                    .pointer("/value/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                match key {
                    "default.audio.sink" => sound.default_output = name,
                    "default.audio.source" => sound.default_input = name,
                    _ => {}
                }
            }
            continue;
        }
        let Some(info) = object.get("info") else {
            continue;
        };
        if kind != "PipeWire:Interface:Node" {
            continue;
        }
        let props = info.get("props").cloned().unwrap_or(Value::Null);
        let class = text(&props, "media.class").unwrap_or_default();
        let (volume, muted) = volume_of(info);
        match class.as_str() {
            "Audio/Sink" | "Audio/Source" => {
                let name = text(&props, "node.name").unwrap_or_default();
                let device = Device {
                    id,
                    description: text(&props, "node.description")
                        .or_else(|| text(&props, "node.nick"))
                        .unwrap_or_else(|| name.clone()),
                    name,
                    volume,
                    muted,
                };
                if class == "Audio/Sink" {
                    sound.outputs.push(device);
                } else {
                    sound.inputs.push(device);
                }
            }
            "Stream/Output/Audio" => sound.streams.push(Stream {
                id,
                application: text(&props, "application.name")
                    .or_else(|| text(&props, "node.name"))
                    .unwrap_or_else(|| "An application".to_owned()),
                icon: text(&props, "application.icon-name"),
                binary: text(&props, "application.process.binary"),
                volume,
                muted,
            }),
            _ => {}
        }
    }
    Ok(sound)
}

/// Runs a program with a time limit; what it printed, or what went wrong.
fn run(program: &str, arguments: &[&str]) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => format!("{program} is not installed"),
            _ => format!("{program} could not be started: {error}"),
        })?;
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(stdout) = stdout.as_mut() {
            let _ = stdout.take(16 * 1024 * 1024).read_to_string(&mut out);
        }
        out
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} did not answer"));
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    if status.success() {
        Ok(out)
    } else {
        let mut error = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut error);
        }
        let error = error.trim();
        Err(if error.is_empty() {
            format!("{program} failed")
        } else {
            error.lines().next().unwrap_or_default().to_owned()
        })
    }
}

/// What the sound server has now.
pub fn read() -> Result<Sound, String> {
    parse(&run("pw-dump", &[])?)
}

/// Makes a device the default output or input.
pub fn set_default(id: u32) -> Result<(), String> {
    run("wpctl", &["set-default", &id.to_string()]).map(|_| ())
}

/// Sets a device's or an application's volume, from 0 to 1; a muted one is unmuted.
pub fn set_volume(id: u32, fraction: f32) -> Result<(), String> {
    let id = id.to_string();
    run("wpctl", &["set-mute", &id, "0"])?;
    run(
        "wpctl",
        &["set-volume", &id, &format!("{:.2}", fraction.clamp(0.0, 1.0))],
    )
    .map(|_| ())
}

/// How many of a meter's ten segments are lit for a peak from 0 to 1: one for every
/// 6 dB above -60 dB.
pub fn segments(peak: f32) -> usize {
    if peak <= 0.0 {
        return 0;
    }
    let decibels = 20.0 * peak.log10();
    (((decibels + 60.0) / 6.0).ceil().max(0.0) as usize).min(10)
}

/// A meter: the loudest sample of the last tenth of a second of a device, from 0 to 1,
/// read from a recording stream of it while the page is shown. The stream records
/// nothing anywhere.
pub struct Meter {
    child: Child,
    peak: Arc<AtomicU32>,
}

impl Meter {
    /// Starts measuring the device named `name`: an output is measured through what it
    /// plays (its monitor).
    pub fn start(name: &str, output: bool) -> Result<Meter, String> {
        let mut command = Command::new("pw-record");
        command.args([
            "--target",
            name,
            "--rate",
            "8000",
            "--channels",
            "1",
            "--format",
            "s16",
        ]);
        if output {
            command.args(["-P", "{ stream.capture.sink = true }"]);
        }
        // The stream is named so that it does not appear among the applications.
        command.args([
            "-P",
            "{ node.name = amity-settings-meter media.role = Monitor }",
            "-",
        ]);
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("pw-record could not be started: {error}"))?;
        let peak = Arc::new(AtomicU32::new(0));
        let mut stdout = child.stdout.take().ok_or("pw-record gave no output")?;
        let shared = peak.clone();
        std::thread::Builder::new()
            .name("sound-meter".into())
            .spawn(move || {
                // 800 samples are a tenth of a second at 8000 a second.
                let mut buffer = [0u8; 1600];
                loop {
                    let mut filled = 0;
                    while filled < buffer.len() {
                        match stdout.read(&mut buffer[filled..]) {
                            Ok(0) | Err(_) => return,
                            Ok(read) => filled += read,
                        }
                    }
                    let loudest = buffer
                        .chunks_exact(2)
                        .map(|sample| i16::from_le_bytes([sample[0], sample[1]]).unsigned_abs())
                        .max()
                        .unwrap_or(0);
                    shared.store((loudest as f32 / 32768.0).to_bits(), Ordering::Relaxed);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Meter { child, peak })
    }

    /// The loudest sample of the last tenth of a second, from 0 to 1.
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl std::fmt::Debug for Meter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meter").field("peak", &self.peak()).finish()
    }
}

/// An alert sound of the installed sound theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertSound {
    /// Its name in the theme ("bell"), which the settings keep.
    pub name: String,
    pub file: PathBuf,
}

impl AlertSound {
    /// "Dialog warning"
    pub fn title(&self) -> String {
        let words = self.name.replace(['-', '_'], " ");
        let mut characters = words.chars();
        match characters.next() {
            Some(first) => first.to_uppercase().chain(characters).collect(),
            None => String::new(),
        }
    }
}

impl std::fmt::Display for AlertSound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.title())
    }
}

/// The sounds of the freedesktop.org sound theme in `folders` (its `stereo` folders),
/// by name, without the ones that are not alerts (logins and the like).
pub fn alert_sounds(folders: &[PathBuf]) -> Vec<AlertSound> {
    const NOT_ALERTS: [&str; 6] = [
        "service-login",
        "service-logout",
        "desktop-login",
        "desktop-logout",
        "camera-shutter",
        "screen-capture",
    ];
    let mut sounds: Vec<AlertSound> = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            let Some(name) = file.file_stem().and_then(|stem| stem.to_str()).map(str::to_owned) else {
                continue;
            };
            let wanted = matches!(
                file.extension().and_then(|ext| ext.to_str()),
                Some("oga" | "ogg" | "wav")
            );
            if wanted
                && !NOT_ALERTS.contains(&name.as_str())
                && !sounds.iter().any(|sound| sound.name == name)
            {
                sounds.push(AlertSound { name, file });
            }
        }
    }
    sounds.sort_by(|a, b| a.name.cmp(&b.name));
    sounds
}

/// The folders of the sound theme: in each of the system's data folders.
pub fn theme_folders() -> Vec<PathBuf> {
    let data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    data.split(':')
        .filter(|dir| Path::new(dir).is_absolute())
        .map(|dir| Path::new(dir).join("sounds/freedesktop/stereo"))
        .collect()
}

/// Plays a sound file once, through the sound server.
pub fn play(file: &Path) -> Result<(), String> {
    Command::new("pw-play")
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("pw-play could not be started: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"[
      {"id": 31, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
       "metadata": [
         {"subject": 0, "key": "default.audio.sink", "type": "Spa:String:JSON", "value": {"name": "speakers"}},
         {"subject": 0, "key": "default.audio.source", "type": "Spa:String:JSON", "value": {"name": "mic"}}
       ]},
      {"id": 40, "type": "PipeWire:Interface:Node", "info": {
         "props": {"media.class": "Audio/Sink", "node.name": "hdmi", "node.description": "HDMI Audio"},
         "params": {"Props": [{"volume": 1.0, "mute": false, "channelVolumes": [1.0, 1.0]}]}}},
      {"id": 41, "type": "PipeWire:Interface:Node", "info": {
         "props": {"media.class": "Audio/Sink", "node.name": "speakers", "node.description": "Speakers"},
         "params": {"Props": [{"mute": true, "channelVolumes": [0.238328, 0.238328]}]}}},
      {"id": 50, "type": "PipeWire:Interface:Node", "info": {
         "props": {"media.class": "Audio/Source", "node.name": "mic", "node.nick": "Microphone"},
         "params": {"Props": [{"mute": false, "channelVolumes": [0.474552]}]}}},
      {"id": 70, "type": "PipeWire:Interface:Node", "info": {
         "props": {"media.class": "Stream/Output/Audio", "application.name": "Music",
                   "application.icon-name": "music", "application.process.binary": "music-player"},
         "params": {"Props": [{"mute": false, "channelVolumes": [0.512, 0.512]}]}}},
      {"id": 80, "type": "PipeWire:Interface:Node", "info": {
         "props": {"media.class": "Stream/Input/Audio", "application.name": "Recorder"}}}
    ]"#;

    #[test]
    fn the_sound_servers_description_is_read() {
        let sound = parse(DUMP).unwrap();
        assert_eq!(sound.outputs.len(), 2);
        let output = sound.output().unwrap();
        assert_eq!(
            (output.id, output.description.as_str(), output.muted),
            (41, "Speakers", true)
        );
        assert!((output.volume - 0.62).abs() < 0.005);
        let input = sound.input().unwrap();
        assert_eq!(input.description, "Microphone");
        assert!((input.volume - 0.78).abs() < 0.005);
        assert_eq!(sound.streams.len(), 1);
        assert_eq!(sound.streams[0].application, "Music");
        assert!((sound.streams[0].volume - 0.8).abs() < 0.005);
        assert!(parse("not json").is_err());
        // Without defaults the first device is taken.
        let none = parse("[]").unwrap();
        assert!(none.output().is_none());
    }

    #[test]
    fn a_meter_lights_one_segment_for_every_six_decibels() {
        assert_eq!(segments(0.0), 0);
        assert_eq!(segments(1.0), 10);
        assert_eq!(segments(0.5), 9);
        assert_eq!(segments(0.1), 7);
        assert_eq!(segments(0.001), 0);
        assert_eq!(segments(0.0011), 1);
    }

    #[test]
    fn alert_sounds_are_the_themes_alerts() {
        let folder = std::env::temp_dir().join(format!("amity-sounds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["bell.oga", "dialog-warning.oga", "desktop-login.oga", "notes.txt"] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        let sounds = alert_sounds(&[folder.clone(), folder.join("missing")]);
        let titles: Vec<String> = sounds.iter().map(AlertSound::title).collect();
        assert_eq!(titles, ["Bell", "Dialog warning"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
