//! The capture tool (design screenshot 26): what it captures and how a region is chosen and
//! changed, how captures are named, and how the compositor's frame is cut to the region and
//! saved. The compositor draws the frame (`ShellMessage::Capture`) and records the screen
//! (`ShellMessage::Record`); the shell cuts, saves, copies and shows what it took.

use std::path::{Path, PathBuf};

use iced::{Point, Rectangle, Size};

/// What a capture takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Region,
    Window,
    FullScreen,
}

/// What a press in the tool is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    /// A new region from this corner.
    New(Point),
    /// The region, held this far from its top left corner.
    Move(Point),
    /// One of the region's corners: 0 top left, 1 top right, 2 bottom right, 3 bottom left.
    Corner(usize),
}

/// The smallest region, in logical pixels.
pub const SMALLEST: f32 = 8.0;
/// How far from a corner a press takes the corner.
const CORNER_REACH: f32 = 12.0;

/// The region the tool starts with: the screen without a margin around it, and above the
/// tool bar.
pub fn first_region(screen: Size) -> Rectangle {
    let (left, top, bottom) = (130.0_f32, 120.0_f32, 140.0_f32);
    Rectangle::new(
        Point::new(left.min(screen.width / 4.0), top.min(screen.height / 4.0)),
        Size::new(
            (screen.width - 2.0 * left.min(screen.width / 4.0)).max(SMALLEST),
            (screen.height - top.min(screen.height / 4.0) - bottom.min(screen.height / 4.0)).max(SMALLEST),
        ),
    )
}

/// The rectangle between two points, kept on the screen.
pub fn between(a: Point, b: Point, screen: Size) -> Rectangle {
    let clamp = |point: Point| {
        Point::new(
            point.x.clamp(0.0, screen.width),
            point.y.clamp(0.0, screen.height),
        )
    };
    let (a, b) = (clamp(a), clamp(b));
    Rectangle::new(
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Size::new((a.x - b.x).abs(), (a.y - b.y).abs()),
    )
}

/// What a press at `point` starts: a corner of the region, moving it, or a new one.
pub fn press(region: Rectangle, point: Point) -> Drag {
    let corners = corners(region);
    if let Some(at) = corners.iter().position(|corner| {
        (corner.x - point.x).abs() <= CORNER_REACH && (corner.y - point.y).abs() <= CORNER_REACH
    }) {
        return Drag::Corner(at);
    }
    if region.contains(point) {
        Drag::Move(Point::new(point.x - region.x, point.y - region.y))
    } else {
        Drag::New(point)
    }
}

/// The region's corners: top left, top right, bottom right, bottom left.
pub fn corners(region: Rectangle) -> [Point; 4] {
    [
        Point::new(region.x, region.y),
        Point::new(region.x + region.width, region.y),
        Point::new(region.x + region.width, region.y + region.height),
        Point::new(region.x, region.y + region.height),
    ]
}

/// The region after the pointer moved to `point` while `drag` holds it.
pub fn dragged(region: Rectangle, drag: Drag, point: Point, screen: Size) -> Rectangle {
    match drag {
        Drag::New(from) => between(from, point, screen),
        Drag::Move(held) => Rectangle::new(
            Point::new(
                (point.x - held.x).clamp(0.0, (screen.width - region.width).max(0.0)),
                (point.y - held.y).clamp(0.0, (screen.height - region.height).max(0.0)),
            ),
            region.size(),
        ),
        Drag::Corner(at) => {
            // The opposite corner stays.
            let opposite = corners(region)[(at + 2) % 4];
            between(opposite, point, screen)
        }
    }
}

/// Whether a region is large enough to capture.
pub fn usable(region: Rectangle) -> bool {
    region.width >= SMALLEST && region.height >= SMALLEST
}

/// The region in the frame's pixels: a frame of `frame` pixels shows a screen of `screen`.
/// Kept inside the frame, at least one pixel; even sizes for a recording (`even`).
pub fn in_pixels(region: Rectangle, screen: Size, frame: (u32, u32), even: bool) -> (u32, u32, u32, u32) {
    let scale_x = frame.0 as f32 / screen.width.max(1.0);
    let scale_y = frame.1 as f32 / screen.height.max(1.0);
    let x = (region.x * scale_x)
        .round()
        .clamp(0.0, frame.0.saturating_sub(1) as f32) as u32;
    let y = (region.y * scale_y)
        .round()
        .clamp(0.0, frame.1.saturating_sub(1) as f32) as u32;
    let mut width = ((region.width * scale_x).round() as u32).clamp(1, frame.0 - x);
    let mut height = ((region.height * scale_y).round() as u32).clamp(1, frame.1 - y);
    if even {
        width = (width & !1).max(2).min(frame.0 - x);
        height = (height & !1).max(2).min(frame.1 - y);
    }
    (x, y, width, height)
}

/// A file for a capture taken at `hour`:`minute` in `folder`: `shot-HHMM.png`, with a
/// number after it when that name is taken.
pub fn file_name(folder: &Path, stem: &str, hour: u32, minute: u32, extension: &str) -> PathBuf {
    let first = folder.join(format!("{stem}-{hour:02}{minute:02}.{extension}"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|number| folder.join(format!("{stem}-{hour:02}{minute:02}-{number}.{extension}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

/// A path as the user reads it: `~/` for the home folder.
pub fn shown_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// The words of the timer's two lines: "No" / "timer", "3 s" / "timer".
pub fn timer_words(timer: u8) -> (String, &'static str) {
    if timer == 0 {
        ("No".to_owned(), "timer")
    } else {
        (format!("{timer} s"), "timer")
    }
}

/// Reads a binary PPM picture (what the compositor writes): its size and RGB pixels.
pub fn read_ppm(bytes: &[u8]) -> Option<(u32, u32, &[u8])> {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while bytes.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        if bytes[at] == b'#' {
            while *bytes.get(at)? != b'\n' {
                at += 1;
            }
            continue;
        }
        let start = at;
        while !bytes.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        fields.push(std::str::from_utf8(&bytes[start..at]).ok()?);
    }
    if fields[0] != "P6" || fields[3] != "255" {
        return None;
    }
    let width: u32 = fields[1].parse().ok()?;
    let height: u32 = fields[2].parse().ok()?;
    let pixels = bytes.get(at + 1..)?;
    (pixels.len() >= (width * height * 3) as usize).then_some((
        width,
        height,
        &pixels[..(width * height * 3) as usize],
    ))
}

/// The part `(x, y, width, height)` of an RGB picture `width` wide, as an RGB image.
pub fn cut(pixels: &[u8], frame_width: u32, part: (u32, u32, u32, u32)) -> image::RgbImage {
    let (x, y, width, height) = part;
    let mut out = image::RgbImage::new(width, height);
    for row in 0..height {
        let start = (((y + row) * frame_width + x) * 3) as usize;
        let line = &pixels[start..start + (width * 3) as usize];
        for (column, pixel) in line.chunks_exact(3).enumerate() {
            out.put_pixel(column as u32, row, image::Rgb([pixel[0], pixel[1], pixel[2]]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size::new(1440.0, 900.0);

    #[test]
    fn the_first_region_leaves_room_for_the_tool_bar() {
        assert_eq!(
            first_region(SCREEN),
            Rectangle::new(Point::new(130.0, 120.0), Size::new(1180.0, 640.0))
        );
    }

    #[test]
    fn a_press_takes_a_corner_the_region_or_starts_a_new_one() {
        let region = first_region(SCREEN);
        assert_eq!(press(region, Point::new(133.0, 123.0)), Drag::Corner(0));
        assert_eq!(press(region, Point::new(1307.0, 757.0)), Drag::Corner(2));
        assert_eq!(
            press(region, Point::new(500.0, 500.0)),
            Drag::Move(Point::new(370.0, 380.0))
        );
        assert_eq!(
            press(region, Point::new(40.0, 40.0)),
            Drag::New(Point::new(40.0, 40.0))
        );
    }

    #[test]
    fn dragging_moves_resizes_or_draws_inside_the_screen() {
        let region = first_region(SCREEN);
        // Moved far right: it stops at the edge.
        let moved = dragged(
            region,
            Drag::Move(Point::new(10.0, 10.0)),
            Point::new(2000.0, 130.0),
            SCREEN,
        );
        assert_eq!(moved, Rectangle::new(Point::new(260.0, 120.0), region.size()));
        // The bottom right corner dragged past the top left one: the region turns over.
        let turned = dragged(region, Drag::Corner(2), Point::new(100.0, 100.0), SCREEN);
        assert_eq!(
            turned,
            Rectangle::new(Point::new(100.0, 100.0), Size::new(30.0, 20.0))
        );
        let new = dragged(
            region,
            Drag::New(Point::new(300.0, 300.0)),
            Point::new(200.0, -50.0),
            SCREEN,
        );
        assert_eq!(
            new,
            Rectangle::new(Point::new(200.0, 0.0), Size::new(100.0, 300.0))
        );
        assert!(!usable(Rectangle::new(Point::ORIGIN, Size::new(4.0, 40.0))));
    }

    #[test]
    fn the_region_is_cut_from_the_frame_at_its_scale() {
        let region = first_region(SCREEN);
        assert_eq!(
            in_pixels(region, SCREEN, (2880, 1800), false),
            (260, 240, 2360, 1280)
        );
        // A region at the edge never reaches beyond the frame; a recording's size is even.
        let edge = Rectangle::new(Point::new(1439.0, 0.0), Size::new(50.0, 51.0));
        assert_eq!(in_pixels(edge, SCREEN, (1440, 900), false), (1439, 0, 1, 51));
        let odd = Rectangle::new(Point::new(10.0, 10.0), Size::new(101.0, 51.0));
        assert_eq!(in_pixels(odd, SCREEN, (1440, 900), true), (10, 10, 100, 50));
    }

    #[test]
    fn captures_are_named_by_their_time_and_never_replace_one() {
        let folder = std::env::temp_dir().join(format!("amity-capture-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = file_name(&folder, "shot", 23, 49, "png");
        assert_eq!(first, folder.join("shot-2349.png"));
        std::fs::write(&first, b"").unwrap();
        assert_eq!(
            file_name(&folder, "shot", 23, 49, "png"),
            folder.join("shot-2349-2.png")
        );
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            shown_path(Path::new("/home/a/Pictures/shot.png"), Path::new("/home/a")),
            "~/Pictures/shot.png"
        );
        assert_eq!(timer_words(3), ("3 s".to_owned(), "timer"));
    }

    #[test]
    fn a_frame_is_read_and_cut() {
        let mut bytes = b"P6\n3 2\n255\n".to_vec();
        for value in 0..18u8 {
            bytes.push(value);
        }
        let (width, height, pixels) = read_ppm(&bytes).unwrap();
        assert_eq!((width, height), (3, 2));
        let part = cut(pixels, width, (1, 1, 2, 1));
        assert_eq!(part.dimensions(), (2, 1));
        assert_eq!(part.get_pixel(0, 0).0, [12, 13, 14]);
        assert!(read_ppm(b"P5\n1 1\n255\n\0").is_none());
    }
}
