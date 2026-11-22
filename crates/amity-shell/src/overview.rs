//! The workspace overview (design screenshot 10): where its parts stand. The workspaces
//! stand in a row at the top, each a card with its windows drawn small; the visible
//! workspace's windows stand below in rows, each window scaled by the same amount so that
//! larger windows stay larger, with its title above it. The compositor draws the windows'
//! pictures into the rectangles worked out here; the shell draws everything around them.

use amity_ipc::{Thumbnail, WindowInfo};
use iced::{Point, Rectangle, Size};

/// A workspace's card, measured on screenshot 10.
pub const CARD: Size = Size::new(200.0, 114.0);
pub const CARD_GAP: f32 = 16.0;
/// The card that makes a new workspace.
pub const NEW_CARD: Size = Size::new(112.0, 112.0);
pub const STRIP_TOP: f32 = 28.0;
/// The windows drawn small inside a card stand this far inside it.
pub const CARD_INSET: f32 = 8.0;
/// The space for the visible workspace's windows: from the top of the first row, to this
/// far above the bottom of the screen, and this far from the sides.
pub const WINDOWS_TOP: f32 = 258.0;
pub const WINDOWS_BOTTOM: f32 = 88.0;
pub const WINDOWS_SIDE: f32 = 120.0;
/// Between two windows in a row, and from the bottom of one row to the top of the next
/// (the title above a window stands in it).
pub const COLUMN_GAP: f32 = 32.0;
pub const ROW_GAP: f32 = 90.0;
/// Windows are never drawn larger than half their size.
pub const LARGEST_SCALE: f32 = 0.5;
/// Most rows of windows tried.
const MOST_ROWS: usize = 4;

/// A workspace's card in the overview.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub space: u64,
    pub title: String,
    pub visible: bool,
    pub bounds: Rectangle,
    /// Its windows drawn small: each window's id and where it stands in the card.
    pub windows: Vec<(u64, Rectangle)>,
}

/// A window of the visible workspace in the overview.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub id: u64,
    pub title: String,
    /// Where its picture stands.
    pub bounds: Rectangle,
}

/// The overview while it is open: the window chosen in it and where its parts stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub selected: Option<u64>,
    pub layout: Layout,
    /// The thumbnails last sent to the compositor.
    pub sent: Vec<Thumbnail>,
}

/// Where the overview's parts stand on its screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub cards: Vec<Card>,
    pub new_card: Rectangle,
    pub windows: Vec<Shown>,
}

impl Layout {
    /// What the compositor draws: the windows below, then those in the cards.
    pub fn thumbnails(&self) -> Vec<Thumbnail> {
        let rounded = |id: u64, bounds: &Rectangle| Thumbnail {
            id,
            x: bounds.x.round() as i32,
            y: bounds.y.round() as i32,
            width: bounds.width.round().max(1.0) as i32,
            height: bounds.height.round().max(1.0) as i32,
        };
        self.windows
            .iter()
            .map(|shown| rounded(shown.id, &shown.bounds))
            .chain(
                self.cards
                    .iter()
                    .flat_map(|card| card.windows.iter().map(|(id, bounds)| rounded(*id, bounds))),
            )
            .collect()
    }
}

/// Where a window is, as its place says: `None` before it is placed.
fn place(window: &WindowInfo) -> Option<Rectangle> {
    let [x, y, width, height] = window.place?;
    (width > 0 && height > 0).then(|| {
        Rectangle::new(
            Point::new(x as f32, y as f32),
            Size::new(width as f32, height as f32),
        )
    })
}

/// Splits `widths` into `rows` consecutive rows so that the widest row is as narrow as it
/// can be; returns where each row begins.
fn split(widths: &[f32], rows: usize) -> Vec<usize> {
    let count = widths.len();
    let rows = rows.clamp(1, count.max(1));
    // widest[r][i]: the narrowest widest row when the first i windows are in r rows.
    let mut widest = vec![vec![f32::INFINITY; count + 1]; rows + 1];
    let mut from = vec![vec![0usize; count + 1]; rows + 1];
    widest[0][0] = 0.0;
    for r in 1..=rows {
        for i in 1..=count {
            let mut width = 0.0;
            for j in (0..i).rev() {
                width += widths[j] + if j + 1 < i { COLUMN_GAP } else { 0.0 };
                let candidate = widest[r - 1][j].max(width);
                if candidate < widest[r][i] {
                    widest[r][i] = candidate;
                    from[r][i] = j;
                }
            }
        }
    }
    let mut starts = Vec::with_capacity(rows);
    let mut end = count;
    for r in (1..=rows).rev() {
        let start = from[r][end];
        starts.push(start);
        end = start;
    }
    starts.reverse();
    starts
}

/// The ways of putting `widths.len()` windows into `rows` consecutive rows, as where each
/// row begins: all of them for a few windows, the one with the narrowest widest row for
/// many.
fn splits(widths: &[f32], rows: usize) -> Vec<Vec<usize>> {
    const ALL_UP_TO: usize = 24;
    let count = widths.len();
    if count > ALL_UP_TO {
        return vec![split(widths, rows)];
    }
    fn more(count: usize, rows: usize, starts: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
        if starts.len() == rows {
            found.push(starts.clone());
            return;
        }
        let last = *starts.last().unwrap_or(&0);
        let left = rows - starts.len();
        for start in last + 1..=count - left {
            starts.push(start);
            more(count, rows, starts, found);
            starts.pop();
        }
    }
    let mut found = Vec::new();
    more(count, rows.clamp(1, count.max(1)), &mut vec![0], &mut found);
    found
}

/// How much windows of `widths` by `heights`, in rows beginning at `starts`, can be
/// scaled to fit `area`, at most [`LARGEST_SCALE`].
fn scale_of(widths: &[f32], heights: &[f32], starts: &[usize], area: Size) -> f32 {
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain([widths.len()]).collect();
    let mut scale = LARGEST_SCALE;
    let mut tallest_sum = 0.0;
    for (start, end) in starts.iter().zip(&ends) {
        let width: f32 = widths[*start..*end].iter().sum();
        let gaps = COLUMN_GAP * (end - start - 1) as f32;
        scale = scale.min((area.width - gaps).max(1.0) / width);
        tallest_sum += heights[*start..*end].iter().copied().fold(0.0, f32::max);
    }
    let gaps = ROW_GAP * (starts.len() - 1) as f32;
    scale.min((area.height - gaps).max(1.0) / tallest_sum)
}

/// Where the overview's parts stand on a screen of `screen`, whose taskbar takes
/// `reserved` at the bottom: the listed workspaces (`spaces`, id and title, in order),
/// the visible one, and the windows (all workspaces').
pub fn layout(
    screen: Size,
    reserved: f32,
    spaces: &[(u64, String)],
    visible: u64,
    windows: &[WindowInfo],
) -> Layout {
    // --- the workspaces' cards, centred in a row with the card for a new one
    let strip = spaces.len() as f32 * (CARD.width + CARD_GAP) + NEW_CARD.width;
    let mut x = ((screen.width - strip) / 2.0).round();
    let work = Size::new(screen.width.max(1.0), (screen.height - reserved).max(1.0));
    let mut cards = Vec::with_capacity(spaces.len());
    for (id, title) in spaces {
        let bounds = Rectangle::new(Point::new(x, STRIP_TOP), CARD);
        let inner = Rectangle::new(
            Point::new(bounds.x + CARD_INSET, bounds.y + CARD_INSET),
            Size::new(bounds.width - 2.0 * CARD_INSET, bounds.height - 2.0 * CARD_INSET),
        );
        let small = windows
            .iter()
            .filter(|window| window.space == *id && !window.minimized)
            .filter_map(|window| {
                let place = place(window)?;
                let left = (place.x / work.width).clamp(0.0, 1.0);
                let top = (place.y / work.height).clamp(0.0, 1.0);
                let right = ((place.x + place.width) / work.width).clamp(0.0, 1.0);
                let bottom = ((place.y + place.height) / work.height).clamp(0.0, 1.0);
                (right > left && bottom > top).then(|| {
                    (
                        window.id,
                        Rectangle::new(
                            Point::new(inner.x + left * inner.width, inner.y + top * inner.height),
                            Size::new((right - left) * inner.width, (bottom - top) * inner.height),
                        ),
                    )
                })
            })
            .collect();
        cards.push(Card {
            space: *id,
            title: title.clone(),
            visible: *id == visible,
            bounds,
            windows: small,
        });
        x += CARD.width + CARD_GAP;
    }
    let new_card = Rectangle::new(Point::new(x, STRIP_TOP), NEW_CARD);

    // --- the visible workspace's windows, in rows
    let shown: Vec<(&WindowInfo, Rectangle)> = windows
        .iter()
        .filter(|window| window.space == visible)
        .filter_map(|window| Some((window, place(window)?)))
        .collect();
    let area = Rectangle::new(
        Point::new(WINDOWS_SIDE, WINDOWS_TOP),
        Size::new(
            (screen.width - 2.0 * WINDOWS_SIDE).max(1.0),
            (screen.height - WINDOWS_BOTTOM - WINDOWS_TOP).max(1.0),
        ),
    );
    let mut placed = Vec::with_capacity(shown.len());
    if !shown.is_empty() {
        let widths: Vec<f32> = shown.iter().map(|(_, place)| place.width).collect();
        let heights: Vec<f32> = shown.iter().map(|(_, place)| place.height).collect();
        // The rows that let the windows be largest; fewer rows when it is even.
        let mut best: Option<(f32, Vec<usize>)> = None;
        for rows in 1..=MOST_ROWS.min(shown.len()) {
            for starts in splits(&widths, rows) {
                let scale = scale_of(&widths, &heights, &starts, area.size());
                if best.as_ref().is_none_or(|(most, _)| scale > *most + 1e-4) {
                    best = Some((scale, starts));
                }
            }
        }
        let (scale, starts) = best.unwrap_or((LARGEST_SCALE, vec![0]));
        let ends: Vec<usize> = starts.iter().skip(1).copied().chain([shown.len()]).collect();
        let rows: Vec<&[(&WindowInfo, Rectangle)]> = starts
            .iter()
            .zip(&ends)
            .map(|(start, end)| &shown[*start..*end])
            .collect();
        let height: f32 = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|(_, place)| place.height * scale)
                    .fold(0.0, f32::max)
            })
            .sum::<f32>()
            + ROW_GAP * (rows.len() - 1) as f32;
        let mut y = (area.y + (area.height - height) / 2.0).max(area.y).round();
        for row in rows {
            let width: f32 = row.iter().map(|(_, place)| place.width * scale).sum::<f32>()
                + COLUMN_GAP * (row.len() - 1) as f32;
            let mut x = ((screen.width - width) / 2.0).round();
            let mut tallest: f32 = 0.0;
            for (window, place) in row {
                let size = Size::new((place.width * scale).round(), (place.height * scale).round());
                placed.push(Shown {
                    id: window.id,
                    title: window.title.clone(),
                    bounds: Rectangle::new(Point::new(x, y), size),
                });
                x += size.width + COLUMN_GAP;
                tallest = tallest.max(size.height);
            }
            y += tallest + ROW_GAP;
        }
    }
    Layout {
        cards,
        new_card,
        windows: placed,
    }
}

/// The window chosen after `from` when moving by `step` (the windows in their order,
/// around at the ends).
pub fn step(windows: &[Shown], from: Option<u64>, step: i32) -> Option<u64> {
    if windows.is_empty() {
        return None;
    }
    let count = windows.len() as i32;
    let at = from
        .and_then(|id| windows.iter().position(|shown| shown.id == id))
        .map_or(if step >= 0 { -1 } else { 0 }, |at| at as i32);
    let next = (at + step).rem_euclid(count);
    Some(windows[next as usize].id)
}

/// Where the snap layouts open: beside the top right corner of a window at `place`,
/// inside the screen.
pub fn snap_anchor(place: Rectangle, screen: Size, picker: Size) -> Point {
    let x =
        (place.x + place.width - picker.width - 8.0).clamp(8.0, (screen.width - picker.width - 8.0).max(8.0));
    let y = (place.y + 48.0).clamp(8.0, (screen.height - picker.height - 8.0).max(8.0));
    Point::new(x, y)
}

/// Where a picker opened at a point stands: there, unless it would leave the screen.
pub fn snap_at_point(point: Point, screen: Size, picker: Size) -> Point {
    Point::new(
        point.x.min(screen.width - picker.width - 8.0).max(8.0),
        point.y.min(screen.height - picker.height - 8.0).max(8.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, space: u64, place: [i32; 4]) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: "foot".into(),
            minimized: false,
            maximized: false,
            fullscreen: false,
            output: None,
            space,
            place: Some(place),
        }
    }

    fn spaces() -> Vec<(u64, String)> {
        vec![
            (1, "Personal".into()),
            (2, "Web · amity-web".into()),
            (3, "Game · skyline".into()),
        ]
    }

    #[test]
    fn the_cards_stand_as_in_the_reference() {
        let layout = layout(Size::new(1440.0, 900.0), 76.0, &spaces(), 2, &[]);
        let lefts: Vec<f32> = layout.cards.iter().map(|card| card.bounds.x).collect();
        assert_eq!(lefts, [340.0, 556.0, 772.0]);
        assert_eq!(layout.new_card, Rectangle::new(Point::new(988.0, 28.0), NEW_CARD));
        assert!(layout.cards[1].visible && !layout.cards[0].visible);
    }

    #[test]
    fn a_card_draws_its_workspaces_windows_where_they_are() {
        // A maximized window of workspace 3 fills its card's inside.
        let windows = [window(7, 3, [0, 0, 1440, 824])];
        let layout = layout(Size::new(1440.0, 900.0), 76.0, &spaces(), 2, &windows);
        assert_eq!(
            layout.cards[2].windows,
            [(7, Rectangle::new(Point::new(780.0, 36.0), Size::new(184.0, 98.0)))]
        );
        assert!(layout.cards[0].windows.is_empty() && layout.windows.is_empty());
    }

    #[test]
    fn the_reference_windows_stand_in_two_rows_at_half_their_size() {
        // The four windows of screenshot 10 at twice the size they are drawn there.
        let windows = [
            window(1, 2, [40, 40, 1114, 674]),
            window(2, 2, [200, 60, 838, 516]),
            window(3, 2, [300, 300, 516, 236]),
            window(4, 2, [500, 400, 438, 236]),
        ];
        let layout = layout(Size::new(1440.0, 900.0), 76.0, &spaces(), 2, &windows);
        let bounds: Vec<Rectangle> = layout.windows.iter().map(|shown| shown.bounds).collect();
        assert_eq!(bounds[0].size(), Size::new(557.0, 337.0));
        assert_eq!(bounds[1].size(), Size::new(419.0, 258.0));
        // Two rows, each centred; the second 90 below the tallest of the first.
        assert_eq!(bounds[0].y, bounds[1].y);
        assert_eq!(bounds[2].y, bounds[0].y + 337.0 + ROW_GAP);
        let first = bounds[1].x + bounds[1].width - bounds[0].x;
        assert!((bounds[0].x + first / 2.0 - 720.0).abs() <= 1.0);
        assert_eq!(bounds[1].x - (bounds[0].x + bounds[0].width), COLUMN_GAP);
    }

    #[test]
    fn many_windows_are_drawn_smaller_to_fit() {
        let windows: Vec<WindowInfo> = (1..=9).map(|id| window(id, 1, [0, 0, 1200, 800])).collect();
        let layout = layout(Size::new(1440.0, 900.0), 76.0, &spaces(), 1, &windows);
        assert_eq!(layout.windows.len(), 9);
        let bottom = layout
            .windows
            .iter()
            .map(|shown| shown.bounds.y + shown.bounds.height)
            .fold(0.0, f32::max);
        assert!(bottom <= 900.0 - WINDOWS_BOTTOM + 0.5, "{bottom}");
        assert!(layout
            .windows
            .iter()
            .all(|shown| shown.bounds.x >= WINDOWS_SIDE - 0.5));
    }

    #[test]
    fn a_window_not_placed_yet_is_left_out() {
        let mut unplaced = window(5, 1, [0, 0, 0, 0]);
        unplaced.place = None;
        let layout = layout(Size::new(1440.0, 900.0), 76.0, &spaces(), 1, &[unplaced]);
        assert!(layout.windows.is_empty());
        assert!(layout.thumbnails().is_empty());
    }

    #[test]
    fn the_selection_moves_around_the_windows() {
        let shown: Vec<Shown> = (1..=3)
            .map(|id| Shown {
                id,
                title: String::new(),
                bounds: Rectangle::default(),
            })
            .collect();
        assert_eq!(step(&shown, Some(1), 1), Some(2));
        assert_eq!(step(&shown, Some(3), 1), Some(1));
        assert_eq!(step(&shown, Some(1), -1), Some(3));
        assert_eq!(step(&shown, None, 1), Some(1));
        assert_eq!(step(&[], Some(1), 1), None);
    }

    #[test]
    fn the_snap_layouts_stay_on_the_screen() {
        let picker = Size::new(268.0, 213.0);
        let screen = Size::new(1440.0, 900.0);
        assert_eq!(
            snap_at_point(Point::new(1018.0, 304.0), screen, picker),
            Point::new(1018.0, 304.0)
        );
        assert_eq!(
            snap_at_point(Point::new(1400.0, 880.0), screen, picker),
            Point::new(1164.0, 679.0)
        );
        let anchor = snap_anchor(
            Rectangle::new(Point::new(100.0, 100.0), Size::new(800.0, 600.0)),
            screen,
            picker,
        );
        assert_eq!(anchor, Point::new(624.0, 148.0));
    }
}
