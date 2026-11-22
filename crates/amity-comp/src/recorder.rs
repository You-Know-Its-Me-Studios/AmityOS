//! Screen recording (design screenshot 26): the frames of an output, cut to a region, are
//! handed to `ffmpeg` (a separate program; it encodes H.264 into an MP4 file) at a steady
//! 30 frames a second. The compositor reads a frame back after drawing when one is due; a
//! thread of its own writes the latest frame at every tick, so that a still screen still
//! makes a video of the right length and drawing never waits for the encoder.

use std::{
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Frames a second.
pub const RATE: u32 = 30;
const TICK: Duration = Duration::from_micros(1_000_000 / RATE as u64);

/// A recording in progress.
pub struct Recorder {
    pub output: String,
    pub path: PathBuf,
    /// The part of the output's frame recorded, in its pixels: x, y, width, height (even).
    pub part: (u32, u32, u32, u32),
    frames: SyncSender<Vec<u8>>,
    stop: Arc<AtomicBool>,
    writer: Option<JoinHandle<Result<(), String>>>,
    next: Instant,
}

impl std::fmt::Debug for Recorder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Recorder")
            .field("output", &self.output)
            .field("path", &self.path)
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

impl Recorder {
    /// Starts `ffmpeg` for frames of `part` of `output`, written to `path`.
    pub fn start(output: String, path: PathBuf, part: (u32, u32, u32, u32)) -> Result<Recorder, String> {
        let (_, _, width, height) = part;
        if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
            return Err("the region is too small to record".to_owned());
        }
        let mut child = Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
            ])
            .arg("-video_size")
            .arg(format!("{width}x{height}"))
            .arg("-framerate")
            .arg(RATE.to_string())
            .args(["-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23"])
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => "ffmpeg is not installed".to_owned(),
                _ => format!("ffmpeg could not be started: {error}"),
            })?;
        let (frames, receiver) = mpsc::sync_channel::<Vec<u8>>(2);
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let stop = stop.clone();
            let size = (width * height * 3) as usize;
            std::thread::Builder::new()
                .name("amity-recorder".to_owned())
                .spawn(move || write_frames(&mut child, receiver, &stop, size))
                .map_err(|error| error.to_string())?
        };
        Ok(Recorder {
            output,
            path,
            part,
            frames,
            stop,
            writer: Some(writer),
            next: Instant::now(),
        })
    }

    /// Whether a frame should be read back now.
    pub fn due(&self) -> bool {
        Instant::now() >= self.next
    }

    /// Hands over a frame of the whole output (`width` pixels wide, RGBA); the recorded
    /// part is cut from it. When the writer is behind, the frame is left out.
    pub fn frame(&mut self, rgba: &[u8], width: u32) {
        self.next = Instant::now() + TICK;
        let (x, y, part_width, part_height) = self.part;
        let mut out = Vec::with_capacity((part_width * part_height * 3) as usize);
        for row in y..y + part_height {
            let start = ((row * width + x) * 4) as usize;
            let end = start + (part_width * 4) as usize;
            let Some(line) = rgba.get(start..end) else {
                return;
            };
            for pixel in line.chunks_exact(4) {
                out.extend_from_slice(&pixel[..3]);
            }
        }
        let _ = self.frames.try_send(out);
    }

    /// Ends the recording: the encoder is given its last frames and closes the file.
    pub fn finish(mut self) -> Result<PathBuf, String> {
        self.stop.store(true, Ordering::SeqCst);
        let result = match self.writer.take().map(JoinHandle::join) {
            Some(Ok(result)) => result,
            Some(Err(_)) => Err("the recorder stopped unexpectedly".to_owned()),
            None => Ok(()),
        };
        result.map(|()| self.path.clone())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The writer's thread: the latest frame at every tick until told to stop, then the
/// encoder's end.
fn write_frames(
    child: &mut Child,
    frames: Receiver<Vec<u8>>,
    stop: &AtomicBool,
    size: usize,
) -> Result<(), String> {
    let mut stdin = child.stdin.take().ok_or("ffmpeg has no input")?;
    // Black until the first frame arrives.
    let mut latest = vec![0u8; size];
    let mut next = Instant::now();
    let mut failed = None;
    while !stop.load(Ordering::SeqCst) {
        loop {
            match frames.try_recv() {
                Ok(frame) if frame.len() == size => latest = frame,
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    stop.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }
        // One frame for every tick that has passed, so that the video lasts as long as the
        // recording did even when writing fell behind (at most a second at once).
        let now = Instant::now();
        let mut due = 1;
        while next + TICK * due <= now && due < RATE {
            due += 1;
        }
        for _ in 0..due {
            if let Err(error) = stdin.write_all(&latest) {
                failed = Some(format!("ffmpeg stopped taking frames: {error}"));
                break;
            }
        }
        if failed.is_some() {
            break;
        }
        next += TICK * due;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > Duration::from_secs(1) {
            // More than a second behind: the rest is let go.
            next = now;
        }
    }
    drop(stdin);
    let output = child.wait_with_output_stderr();
    match (failed, output) {
        (Some(error), _) => Err(error),
        (None, Ok((status, _))) if status.success() => Ok(()),
        (None, Ok((_, errors))) => Err(format!("ffmpeg failed: {}", errors.trim())),
        (None, Err(error)) => Err(error),
    }
}

/// Waiting for a child whose standard error is piped, and reading what it said.
trait WaitWithError {
    fn wait_with_output_stderr(&mut self) -> Result<(std::process::ExitStatus, String), String>;
}

impl WaitWithError for Child {
    fn wait_with_output_stderr(&mut self) -> Result<(std::process::ExitStatus, String), String> {
        let mut errors = String::new();
        if let Some(mut stderr) = self.stderr.take() {
            use std::io::Read;
            let _ = stderr.read_to_string(&mut errors);
        }
        self.wait()
            .map(|status| (status, errors))
            .map_err(|error| error.to_string())
    }
}
