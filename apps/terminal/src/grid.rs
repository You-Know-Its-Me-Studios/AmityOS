//! Drawing a pane's terminal (design screenshot 17): its cells in JetBrains Mono on the
//! Terminal's colours, the cursor and the selection; and the pointer: the wheel scrolls
//! back, a press gives the pane the keyboard, a drag selects.

use alacritty_terminal::{
    index::{Column, Line, Point as GridPoint, Side},
    term::{cell::Flags, color::Colors, TermMode},
    vte::ansi::{Color as AnsiColor, CursorShape, NamedColor, Rgb},
};
use iced::{
    mouse,
    widget::canvas::{self, Cache, Event, Geometry, Path, Program, Text},
    Color, Point, Rectangle, Renderer, Size, Theme,
};

use crate::pane::{Pane, CELL_HEIGHT, CELL_WIDTH, FONT_SIZE};

/// What the pointer did on a pane, for the window to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// The wheel: lines back (positive) or forward.
    Scroll(i32),
    /// A press began a selection at a cell (column, row) and side of it.
    SelectFrom(usize, usize, Side),
    /// The selection reached a cell.
    SelectTo(usize, usize, Side),
    /// The button was let go.
    SelectDone,
}

/// How far the text stands in from the pane's edges (the Terminal's).
pub const PAD_X: f32 = 18.5;
pub const PAD_Y: f32 = 17.0;

/// Where a pane's cells stand: how far in from its edges, and how tall a row is (the
/// cells are CELL_WIDTH wide).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub pad_x: f32,
    pub pad_y: f32,
    pub cell_height: f32,
}

impl Metrics {
    /// The Terminal's (screenshot 17).
    pub const TERMINAL: Metrics = Metrics {
        pad_x: PAD_X,
        pad_y: PAD_Y,
        cell_height: CELL_HEIGHT,
    };
}

/// The Terminal's colours, measured on screenshot 17: the 16 of the terminal's palette,
/// the text and the ground.
pub const BACKGROUND: Color = Color::from_rgb8(0x09, 0x08, 0x1A);
pub const FOREGROUND: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
const PALETTE: [u32; 16] = [
    0x1E1B3A, 0xFCA5A5, 0x86EFAC, 0xFCD34D, 0x93C5FD, 0xA78BFA, 0x67E8F9, 0xE4E1F7, // normal
    0x6B6890, 0xFECACA, 0xBBF7D0, 0xFDE68A, 0xBFDBFE, 0xDDD6FE, 0xA5F3FC, 0xF4F2FF, // bright
];

fn hex(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

fn rgb(value: Rgb) -> Color {
    Color::from_rgb8(value.r, value.g, value.b)
}

/// One of the 256 colours: the palette, the 6 by 6 by 6 cube, the greys.
fn indexed(index: u8, colors: &Colors) -> Color {
    if let Some(set) = colors[index as usize] {
        return rgb(set);
    }
    match index {
        0..=15 => hex(PALETTE[index as usize]),
        16..=231 => {
            let index = index - 16;
            let level = |value: u8| if value == 0 { 0 } else { value * 40 + 55 };
            Color::from_rgb8(level(index / 36), level((index / 6) % 6), level(index % 6))
        }
        _ => {
            let grey = 8 + (index - 232) * 10;
            Color::from_rgb8(grey, grey, grey)
        }
    }
}

/// A cell's colour; bold text takes the bright colour of the first eight.
fn color(color: AnsiColor, colors: &Colors, bold: bool, foreground: bool) -> Color {
    match color {
        AnsiColor::Spec(value) => rgb(value),
        AnsiColor::Indexed(index) => indexed(if bold && index < 8 { index } else { index }, colors),
        AnsiColor::Named(named) => {
            let index = named as usize;
            if index < 16 {
                indexed(index as u8, colors)
            } else {
                match named {
                    NamedColor::Background => colors[NamedColor::Background].map(rgb).unwrap_or(BACKGROUND),
                    NamedColor::Cursor => FOREGROUND,
                    NamedColor::DimForeground => Color {
                        a: 0.66,
                        ..FOREGROUND
                    },
                    _ if foreground => colors[NamedColor::Foreground].map(rgb).unwrap_or(FOREGROUND),
                    _ => BACKGROUND,
                }
            }
        }
    }
}

/// The grid of a pane, as the window draws it. Rows above `lift.0` are drawn `lift.1`
/// higher: Amity's card stands between the output and the prompt. What the pointer does
/// is sent as `on_pointer(pane, what)`.
pub struct Grid<'a, Message> {
    pub pane: &'a Pane,
    pub cache: &'a Cache,
    pub focused: bool,
    pub lift: Option<(usize, f32)>,
    pub on_pointer: fn(u64, Pointer) -> Message,
    pub metrics: Metrics,
}

/// Whether the pointer is selecting.
#[derive(Default)]
pub struct Drag {
    selecting: bool,
}

fn cell_at(position: Point, metrics: Metrics) -> (usize, usize, Side) {
    let x = (position.x - metrics.pad_x).max(0.0);
    let y = (position.y - metrics.pad_y).max(0.0);
    let column = (x / CELL_WIDTH) as usize;
    let side = if x - column as f32 * CELL_WIDTH < CELL_WIDTH / 2.0 {
        Side::Left
    } else {
        Side::Right
    };
    (column, (y / metrics.cell_height) as usize, side)
}

impl<Message> Program<Message> for Grid<'_, Message> {
    type State = Drag;

    fn update(
        &self,
        state: &mut Drag,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let id = self.pane.id;
        let metrics = self.metrics;
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => (*y * 3.0).round() as i32,
                    mouse::ScrollDelta::Pixels { y, .. } => (*y / metrics.cell_height).round() as i32,
                };
                (lines != 0).then(|| {
                    canvas::Action::publish((self.on_pointer)(id, Pointer::Scroll(lines))).and_capture()
                })
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let position = cursor.position_in(bounds)?;
                state.selecting = true;
                let (column, row, side) = cell_at(position, self.metrics);
                Some(
                    canvas::Action::publish((self.on_pointer)(id, Pointer::SelectFrom(column, row, side)))
                        .and_capture(),
                )
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.selecting => {
                let position = cursor.position_in(bounds).or_else(|| {
                    cursor
                        .position()
                        .map(|point| Point::new(point.x - bounds.x, point.y - bounds.y))
                })?;
                let (column, row, side) = cell_at(position, self.metrics);
                Some(canvas::Action::publish((self.on_pointer)(
                    id,
                    Pointer::SelectTo(column, row, side),
                )))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.selecting => {
                state.selecting = false;
                Some(canvas::Action::publish((self.on_pointer)(
                    id,
                    Pointer::SelectDone,
                )))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Drag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let metrics = self.metrics;
        let geometry = self.cache.draw(renderer, bounds.size(), |frame| {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), BACKGROUND);
            let term = self.pane.term.lock();
            let content = term.renderable_content();
            let offset = content.display_offset as i32;
            let colors = content.colors;
            let selection = content.selection;
            let cursor_point = content.cursor.point;
            let cursor_shape = content.cursor.shape;
            let hidden_cursor = !content.mode.contains(TermMode::SHOW_CURSOR);
            let top = |row: usize| {
                let lifted = self
                    .lift
                    .filter(|(below, _)| row < *below)
                    .map_or(0.0, |(_, by)| by);
                metrics.pad_y + row as f32 * metrics.cell_height - lifted
            };
            // A run of cells with the same look is drawn as one text.
            let mut run = String::new();
            let mut run_start = (0usize, 0usize);
            let mut run_look: Option<(Color, bool, bool, bool)> = None;
            let flush = |frame: &mut canvas::Frame,
                         run: &mut String,
                         start: (usize, usize),
                         look: Option<(Color, bool, bool, bool)>| {
                let Some((ink, bold, italic, strike)) = look else {
                    run.clear();
                    return;
                };
                if run.trim().is_empty() {
                    run.clear();
                    return;
                }
                let mut font = amity_ui::text::font(amity_ui::tokens::typography::CODE);
                if bold {
                    font.weight = iced::font::Weight::Bold;
                }
                if italic {
                    font.style = iced::font::Style::Italic;
                }
                let position = Point::new(metrics.pad_x + start.0 as f32 * CELL_WIDTH, top(start.1));
                frame.fill_text(Text {
                    content: std::mem::take(run),
                    position,
                    color: ink,
                    size: FONT_SIZE.into(),
                    line_height: iced::widget::text::LineHeight::Absolute(metrics.cell_height.into()),
                    font,
                    ..Text::default()
                });
                if strike {
                    let _ = position;
                }
            };
            for cell in content.display_iter {
                let row = (cell.point.line.0 + offset) as usize;
                let column = cell.point.column.0;
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let bold = cell.flags.contains(Flags::BOLD);
                let mut ink = color(cell.fg, colors, bold, true);
                let mut ground = color(cell.bg, colors, false, false);
                if cell.flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut ink, &mut ground);
                }
                if cell.flags.contains(Flags::DIM) {
                    ink.a *= 0.66;
                }
                let point = GridPoint::new(cell.point.line, cell.point.column);
                let selected = selection.is_some_and(|range| range.contains(point));
                if selected {
                    ground = Color {
                        a: 0.35,
                        ..hex(0x8B5CF6)
                    };
                }
                let width = if cell.flags.contains(Flags::WIDE_CHAR) {
                    2.0
                } else {
                    1.0
                };
                if ground != BACKGROUND {
                    frame.fill_rectangle(
                        Point::new(metrics.pad_x + column as f32 * CELL_WIDTH, top(row)),
                        Size::new(CELL_WIDTH * width, metrics.cell_height),
                        ground,
                    );
                }
                let hidden = cell.flags.contains(Flags::HIDDEN);
                let look = Some((
                    ink,
                    bold,
                    cell.flags.contains(Flags::ITALIC),
                    cell.flags.contains(Flags::STRIKEOUT),
                ));
                let follows = run_look == look
                    && run_start.1 == row
                    && run_start.0 + run.chars().count() == column
                    && width == 1.0;
                if !follows {
                    flush(frame, &mut run, run_start, run_look);
                    run_start = (column, row);
                    run_look = look;
                }
                run.push(if hidden { ' ' } else { cell.c });
                if width > 1.0 {
                    // A wide character stands alone.
                    flush(frame, &mut run, run_start, run_look);
                    run_look = None;
                }
                if cell
                    .flags
                    .intersects(Flags::UNDERLINE | Flags::DOUBLE_UNDERLINE | Flags::UNDERCURL)
                {
                    frame.fill_rectangle(
                        Point::new(
                            metrics.pad_x + column as f32 * CELL_WIDTH,
                            top(row) + metrics.cell_height - 4.0,
                        ),
                        Size::new(CELL_WIDTH * width, 1.0),
                        ink,
                    );
                }
                if cell.flags.contains(Flags::STRIKEOUT) {
                    frame.fill_rectangle(
                        Point::new(
                            metrics.pad_x + column as f32 * CELL_WIDTH,
                            top(row) + metrics.cell_height / 2.0,
                        ),
                        Size::new(CELL_WIDTH * width, 1.0),
                        ink,
                    );
                }
            }
            flush(frame, &mut run, run_start, run_look);
            // The cursor: a block when the pane has the keyboard, a frame when not.
            let row = cursor_point.line.0 + offset;
            if !hidden_cursor
                && cursor_shape != CursorShape::Hidden
                && row >= 0
                && (row as usize) < self.pane.lines
            {
                let at = Point::new(
                    metrics.pad_x + cursor_point.column.0 as f32 * CELL_WIDTH,
                    top(row as usize),
                );
                let ink = Color {
                    a: 0.85,
                    ..FOREGROUND
                };
                match (self.focused, cursor_shape) {
                    (true, CursorShape::Beam) => {
                        frame.fill_rectangle(at, Size::new(2.0, metrics.cell_height), ink)
                    }
                    (true, CursorShape::Underline) => frame.fill_rectangle(
                        Point::new(at.x, at.y + metrics.cell_height - 2.0),
                        Size::new(CELL_WIDTH, 2.0),
                        ink,
                    ),
                    (true, _) => frame.fill_rectangle(
                        at,
                        Size::new(CELL_WIDTH, metrics.cell_height),
                        Color {
                            a: 0.55,
                            ..FOREGROUND
                        },
                    ),
                    (false, _) => frame.stroke(
                        &Path::rectangle(
                            Point::new(at.x + 0.5, at.y + 0.5),
                            Size::new(CELL_WIDTH - 1.0, metrics.cell_height - 1.0),
                        ),
                        canvas::Stroke::default()
                            .with_color(Color { a: 0.6, ..FOREGROUND })
                            .with_width(1.0),
                    ),
                }
            }
        });
        vec![geometry]
    }

    fn mouse_interaction(
        &self,
        _state: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The grid point of a cell on the screen, for the selection.
pub fn grid_point(
    column: usize,
    row: usize,
    display_offset: usize,
    columns: usize,
    lines: usize,
) -> GridPoint {
    GridPoint::new(
        Line(row.min(lines.saturating_sub(1)) as i32 - display_offset as i32),
        Column(column.min(columns.saturating_sub(1))),
    )
}
