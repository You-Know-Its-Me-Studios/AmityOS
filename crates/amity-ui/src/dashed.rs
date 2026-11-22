//! A dashed outline around a box with round corners: the border of a field that is not
//! available (the taskbar's prompt while Amity is offline, design screenshot 15).
//!
//! The toolkit draws no dashed borders. This one is an SVG made for the box's size, with
//! the dashes where the references' browser puts them. Measured on screenshot 15: one
//! pattern runs clockwise around the box from the left end of its top edge, a dash of 3
//! and a gap of 2, both a hair shorter (the unit is 0.9979 px), and a corner counts for
//! the length of its outer arc.

use std::f32::consts::FRAC_PI_2;

use iced::{
    widget::{svg, Svg},
    Color, Length,
};

/// Length of a dash and of a gap, in logical pixels.
const DASH: f32 = 3.0 * 0.9979;
const GAP: f32 = 2.0 * 0.9979;

/// One stretch of the outline: where the pattern stands at its start, and how it is
/// drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    /// The SVG path of the stretch.
    pub path: String,
    /// How far into the pattern the stretch begins, in the stretch's own lengths.
    pub offset: f32,
    /// The pattern as it is drawn along this stretch: dash and gap.
    pub pattern: (f32, f32),
}

/// The eight stretches of the outline of a `width` by `height` box with corners of
/// `corner`: top, top-right corner, right, and so on, clockwise. The line is 1 px wide
/// and runs half a pixel inside the box.
pub fn stretches(width: f32, height: f32, corner: f32) -> Vec<Stretch> {
    // A box too small to have an outline, or of no size that is a number, has none.
    if !(width >= 1.0 && height >= 1.0 && corner.is_finite()) {
        return Vec::new();
    }
    let corner = corner.clamp(0.5, width.min(height) / 2.0);
    let (w, h, c) = (width, height, corner);
    // The line's own radius in a corner, and how much shorter its arc is than the one
    // the pattern is counted along.
    let radius = c - 0.5;
    let shrink = radius / c;
    let arc = |x: f32, y: f32| format!("A{radius} {radius} 0 0 1 {x} {y}");
    let parts: [(String, f32, f32); 8] = [
        (format!("M{c} 0.5H{}", w - c), w - 2.0 * c, 1.0),
        (
            format!("M{} 0.5{}", w - c, arc(w - 0.5, c)),
            FRAC_PI_2 * c,
            shrink,
        ),
        (format!("M{} {c}V{}", w - 0.5, h - c), h - 2.0 * c, 1.0),
        (
            format!("M{} {}{}", w - 0.5, h - c, arc(w - c, h - 0.5)),
            FRAC_PI_2 * c,
            shrink,
        ),
        (format!("M{} {}H{c}", w - c, h - 0.5), w - 2.0 * c, 1.0),
        (
            format!("M{c} {}{}", h - 0.5, arc(0.5, h - c)),
            FRAC_PI_2 * c,
            shrink,
        ),
        (format!("M0.5 {}V{c}", h - c), h - 2.0 * c, 1.0),
        (format!("M0.5 {c}{}", arc(c, 0.5)), FRAC_PI_2 * c, shrink),
    ];
    let mut along = 0.0_f32;
    parts
        .into_iter()
        .map(|(path, counted, scale)| {
            let stretch = Stretch {
                path,
                offset: along.rem_euclid(DASH + GAP) * scale,
                pattern: (DASH * scale, GAP * scale),
            };
            along += counted.max(0.0);
            stretch
        })
        .collect()
}

/// The outline as an SVG document, drawn in the colour the widget gives it.
pub fn document(width: f32, height: f32, corner: f32) -> String {
    let mut document = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1\">"
    );
    for stretch in stretches(width, height, corner) {
        document.push_str(&format!(
            "<path d=\"{}\" stroke-dasharray=\"{} {}\" stroke-dashoffset=\"{}\"/>",
            stretch.path, stretch.pattern.0, stretch.pattern.1, stretch.offset
        ));
    }
    document.push_str("</svg>");
    document
}

/// A dashed outline for a `width` by `height` box with corners of `corner`, in `color`.
/// It is laid over the box: it takes the box's size and nothing else.
pub fn dashed_outline<'a>(width: f32, height: f32, corner: f32, color: Color) -> Svg<'a> {
    svg(svg::Handle::from_memory(
        document(width, height, corner).into_bytes(),
    ))
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    // The toolkit tints a drawing with a colour's red, green and blue only: how much of
    // what is behind it the colour lets through is given as the drawing's own.
    .opacity(color.a)
    .style(move |_theme, _status| svg::Style {
        color: Some(Color { a: 1.0, ..color }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the dashes of a stretch begin, in pixels from its start.
    fn dashes(stretch: &Stretch, length: f32) -> Vec<f32> {
        let period = stretch.pattern.0 + stretch.pattern.1;
        let mut starts = Vec::new();
        let mut at = -stretch.offset;
        while at < length {
            if at + stretch.pattern.0 > 0.0 {
                starts.push(at.max(0.0));
            }
            at += period;
        }
        starts
    }

    #[test]
    fn the_dashes_stand_where_screenshot_15_has_them() {
        // The taskbar's offline field: 440 x 44, corners of 14.
        let outline = stretches(440.0, 44.0, 14.0);
        assert_eq!(outline.len(), 8);
        let near = |found: f32, measured: f32| (found - measured).abs() < 0.5;

        // Top edge, from x 14: the first dash at its start, the last ends at its end.
        let top = dashes(&outline[0], 412.0);
        assert!(near(14.0 + top[0], 14.0) && near(14.0 + top[1], 19.0));
        let last = 14.0 + top.last().unwrap();
        assert!(near(last, 423.1) && near(last + DASH, 426.1), "{last}");

        // Right edge, from y 14 downwards: measured dashes at 14.1, 19.1, 24.1, 29.1.
        let right = dashes(&outline[2], 16.0);
        let places: Vec<f32> = right.iter().map(|start| 14.0 + start).collect();
        for measured in [19.1, 24.1, 29.1] {
            assert!(places.iter().any(|place| near(*place, measured)), "{places:?}");
        }

        // Bottom edge, from x 426 leftwards: measured dashes that end at 424 and at 19.75.
        let bottom = dashes(&outline[4], 412.0);
        let ends: Vec<f32> = bottom.iter().map(|start| 426.0 - start).collect();
        for measured in [424.0, 419.0, 19.75] {
            assert!(ends.iter().any(|end| near(*end, measured)), "{measured}");
        }

        // Left edge, from y 30 upwards: measured dashes that end at 27.75, 22.75, 17.75.
        let left = dashes(&outline[6], 16.0);
        let ends: Vec<f32> = left.iter().map(|start| 30.0 - start).collect();
        for measured in [27.75, 22.75, 17.75] {
            assert!(ends.iter().any(|end| near(*end, measured)), "{ends:?}");
        }
    }

    #[test]
    fn the_document_draws_inside_the_box() {
        let document = document(440.0, 44.0, 14.0);
        assert!(document.contains("viewBox=\"0 0 440 44\"") && document.contains("currentColor"));
        assert_eq!(document.matches("<path").count(), 8);
        assert!(document.contains("M14 0.5H426") && document.contains("A13.5 13.5 0 0 1 439.5 14"));
        // A corner larger than the box allows is the largest that fits.
        assert!(super::document(20.0, 10.0, 40.0).contains("A4.5 4.5"));
        // A box of no size, or of a size that is not a number, has no outline.
        assert!(stretches(0.5, 44.0, 14.0).is_empty());
        assert!(stretches(f32::NAN, 44.0, 14.0).is_empty());
        assert!(stretches(440.0, 44.0, f32::NAN).is_empty());
        assert_eq!(super::document(0.0, 0.0, 4.0).matches("<path").count(), 0);
    }
}
