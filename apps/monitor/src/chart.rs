//! The cards' charts (design screenshot 12): the last minute of a value as a line, with
//! the area under it filled.

use iced::{
    mouse,
    widget::canvas::{self, Geometry, Path, Program, Stroke},
    Color, Point, Rectangle, Renderer, Theme,
};

/// How many samples a chart shows: a minute.
pub const SAMPLES: usize = 60;

pub struct Chart<'a> {
    pub values: &'a [f32],
    /// The value at the top of the chart.
    pub top: f32,
    pub line: Color,
    pub fill: Option<Color>,
}

impl<Message> Program<Message> for Chart<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (width, height) = (bounds.width, bounds.height);
        let step = width / (SAMPLES - 1) as f32;
        let top = if self.top > 0.0 { self.top } else { 1.0 };
        // The newest sample stands at the right edge.
        let start = SAMPLES.saturating_sub(self.values.len());
        let points: Vec<Point> = self
            .values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let y = height - (value / top).clamp(0.0, 1.0) * (height - 2.0) - 1.0;
                Point::new((start + index) as f32 * step, y)
            })
            .collect();
        if points.len() >= 2 {
            if let Some(fill) = self.fill {
                let area = Path::new(|path| {
                    path.move_to(Point::new(points[0].x, height));
                    for point in &points {
                        path.line_to(*point);
                    }
                    path.line_to(Point::new(points[points.len() - 1].x, height));
                    path.close();
                });
                frame.fill(&area, fill);
            }
            let line = Path::new(|path| {
                path.move_to(points[0]);
                for point in &points[1..] {
                    path.line_to(*point);
                }
            });
            frame.stroke(&line, Stroke::default().with_color(self.line).with_width(2.0));
        } else {
            // Nothing measured yet: a faint line at the bottom.
            let line = Path::line(Point::new(0.0, height - 1.0), Point::new(width, height - 1.0));
            frame.stroke(
                &line,
                Stroke::default()
                    .with_color(Color { a: 0.35, ..self.line })
                    .with_width(1.0),
            );
        }
        vec![frame.into_geometry()]
    }
}
