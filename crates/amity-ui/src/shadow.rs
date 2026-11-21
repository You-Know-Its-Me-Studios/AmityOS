//! A wide, soft shadow around a panel, as the design references' browser draws a box
//! shadow: a Gaussian blur of the panel's box, moved down, and not drawn under the panel.
//!
//! The toolkit's own shadows fall off differently and cannot be darker than half their
//! colour, which is not enough for the shadows of dialogs on a scrim (screenshots 02
//! and 14). This one is computed, at a quarter of the size, into an image that is
//! stretched under the panel; a shadow this soft loses nothing by that.

use iced::{
    advanced::{
        image::{self, FilterMethod, Image, Renderer as _},
        layout, mouse, overlay, renderer,
        widget::{tree, Operation, Tree, Widget},
        Clipboard, Layout, Shell,
    },
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
};

use crate::tokens;

/// Logical pixels per pixel of the shadow's image.
const TEXEL: f32 = 4.0;
/// How far under the panel's edge the shadow goes on. The panel covers this; without it
/// the stretched image would thin out just outside the edge.
const UNDER: f32 = 8.0;

/// The error function (Abramowitz and Stegun 7.1.26; within 1.5e-7).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly =
        t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4))));
    let value = 1.0 - poly * (-x * x).exp();
    if x < 0.0 {
        -value
    } else {
        value
    }
}

/// How much of a Gaussian of deviation `sigma` centred at `at` lies between 0 and
/// `length`: the blur of an edge-to-edge bar, at one point across it.
fn coverage(at: f32, length: f32, sigma: f32) -> f32 {
    let scale = sigma * std::f32::consts::SQRT_2;
    0.5 * (erf(at / scale) - erf((at - length) / scale))
}

/// The shadow of a `width` by `height` box as an image.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    /// Pixels of the image.
    pub columns: u32,
    pub rows: u32,
    /// From the image's left and top edges to the box's, in logical pixels.
    pub margin: f32,
    /// Opacity per pixel, row by row: 0 to 255.
    pub alpha: Vec<u8>,
}

/// Computes the shadow of a box with rounded corners. `shadow.blur` is twice the
/// Gaussian's deviation, as in CSS.
pub fn raster(width: f32, height: f32, corner: f32, shadow: tokens::Shadow) -> Raster {
    let sigma = (shadow.blur / 2.0).max(1.0);
    let strength = f32::from(shadow.color.a) / 255.0;
    // Beyond three deviations nothing of the shadow is left.
    let margin = (3.0 * sigma / TEXEL).ceil() * TEXEL;
    let columns = ((width + 2.0 * margin) / TEXEL).ceil().max(1.0) as u32;
    let rows = ((height + 2.0 * margin + shadow.offset_y.max(0.0)) / TEXEL)
        .ceil()
        .max(1.0) as u32;
    let across: Vec<f32> = (0..columns)
        .map(|column| (column as f32 + 0.5) * TEXEL - margin)
        .collect();
    let down: Vec<f32> = (0..rows).map(|row| (row as f32 + 0.5) * TEXEL - margin).collect();
    let wide: Vec<f32> = across.iter().map(|x| coverage(*x, width, sigma)).collect();
    let high: Vec<f32> = down
        .iter()
        .map(|y| coverage(*y - shadow.offset_y, height, sigma))
        .collect();
    // Under the panel there is no shadow: inside its box, drawn in by `UNDER`.
    let radius = (corner - UNDER).max(0.0);
    let (half_w, half_h) = (width / 2.0 - UNDER, height / 2.0 - UNDER);
    let covered = |x: f32, y: f32| {
        let (dx, dy) = (
            (x - width / 2.0).abs() - (half_w - radius),
            (y - height / 2.0).abs() - (half_h - radius),
        );
        let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0);
        half_w > 0.0 && half_h > 0.0 && outside <= radius
    };
    let mut alpha = Vec::with_capacity((columns * rows) as usize);
    for (row, y) in down.iter().enumerate() {
        for (column, x) in across.iter().enumerate() {
            let value = if covered(*x, *y) {
                0.0
            } else {
                strength * wide[column] * high[row]
            };
            alpha.push((value * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    Raster {
        columns,
        rows,
        margin,
        alpha,
    }
}

#[derive(Default)]
struct State {
    /// What the image was made for: the panel's size in whole pixels.
    made_for: Option<(u32, u32)>,
    drawn: Option<(image::Handle, Rectangle)>,
}

pub struct Cast<'a, Message> {
    content: Element<'a, Message>,
    shadow: tokens::Shadow,
    corner: f32,
}

/// `content`, a panel with corners of radius `corner`, with `shadow` around it.
pub fn cast<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    shadow: tokens::Shadow,
    corner: f32,
) -> Element<'a, Message> {
    Element::new(Cast {
        content: content.into(),
        shadow,
        corner,
    })
}

impl<Message> Widget<Message, Theme, Renderer> for Cast<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = content.size();
        // The shadow is made again when the panel's size changes.
        let state = tree.state.downcast_mut::<State>();
        let key = (size.width.round() as u32, size.height.round() as u32);
        if state.made_for != Some(key) {
            let made = raster(size.width, size.height, self.corner, self.shadow);
            let color = self.shadow.color;
            let pixels: Vec<u8> = made
                .alpha
                .iter()
                .flat_map(|alpha| [color.r, color.g, color.b, *alpha])
                .collect();
            let area = Rectangle {
                x: -made.margin,
                y: -made.margin,
                width: made.columns as f32 * TEXEL,
                height: made.rows as f32 * TEXEL,
            };
            state.drawn = Some((image::Handle::from_rgba(made.columns, made.rows, pixels), area));
            state.made_for = Some(key);
        }
        layout::Node::with_children(size, vec![content])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        if let Some((handle, area)) = &tree.state.downcast_ref::<State>().drawn {
            let area = Rectangle {
                x: bounds.x + area.x,
                y: bounds.y + area.y,
                ..*area
            };
            // The shadow ends where what it is drawn in ends: a picture is cut by the
            // bounds it is given, not by the layer it is drawn in.
            if let Some(seen) = area.intersection(viewport) {
                renderer.draw_image(
                    Image::new(handle.clone()).filter_method(FilterMethod::Linear),
                    area,
                    seen,
                );
            }
        }
        // Within one layer images are drawn over boxes, whatever the order: the panel
        // gets a layer of its own, above the shadow.
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                defaults,
                layout.children().next().unwrap(),
                cursor,
                viewport,
            );
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Color, Shadow};

    const SHADOW: Shadow = Shadow {
        offset_y: 36.0,
        blur: 110.0,
        color: Color::BLACK.at(85),
    };

    /// The opacity at a point given from the box's top-left corner, in logical pixels.
    fn at(made: &Raster, x: f32, y: f32) -> f32 {
        let column = ((x + made.margin) / TEXEL).floor() as u32;
        let row = ((y + made.margin) / TEXEL).floor() as u32;
        f32::from(made.alpha[(row * made.columns + column) as usize]) / 255.0
    }

    #[test]
    fn the_error_function_is_close() {
        for (x, expected) in [
            (0.0, 0.0),
            (0.5, 0.520_5),
            (1.0, 0.842_7),
            (2.0, 0.995_3),
            (-1.0, -0.842_7),
        ] {
            assert!((erf(x) - expected).abs() < 1e-4, "erf({x})");
        }
    }

    #[test]
    fn a_shadow_is_a_blurred_box_moved_down() {
        let (width, height) = (800.0, 584.0);
        let made = raster(width, height, 24.0, SHADOW);
        assert_eq!(made.alpha.len(), (made.columns * made.rows) as usize);
        assert_eq!(made.margin, 168.0);
        // Half of the full strength at the middle of a side: half the blur is over the box.
        let side = at(&made, -2.0, 320.0);
        assert!((side - 0.85 * 0.5).abs() < 0.03, "{side}");
        // Moved down: weak above the top edge, strong below the bottom edge.
        let above = at(&made, 400.0, -2.0);
        let below = at(&made, 400.0, height + 2.0);
        assert!((above - 0.85 * 0.245).abs() < 0.03, "{above}");
        assert!((below - 0.85 * 0.73).abs() < 0.03, "{below}");
        // Less at a corner than along the edge next to it.
        assert!(at(&made, -2.0, height + 2.0) < 0.6 * below);
        // Gone three deviations away, and not drawn under the panel.
        assert!(at(&made, -166.0, 300.0) < 0.01);
        assert_eq!(at(&made, 400.0, 300.0), 0.0);
        assert_eq!(at(&made, 12.0, 300.0), 0.0);
        // It goes on a little under the panel's edge, and in the notch of a round corner.
        assert!(at(&made, 2.0, 300.0) > 0.3);
        assert!(at(&made, 1.0, 1.0) > 0.05);
    }

    #[test]
    fn a_box_too_small_to_cover_anything_is_all_shadow() {
        let made = raster(10.0, 10.0, 4.0, SHADOW);
        assert!(at(&made, 5.0, 5.0) > 0.0);
    }
}
