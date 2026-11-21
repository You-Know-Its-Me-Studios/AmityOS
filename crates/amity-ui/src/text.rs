//! Text in the type styles of the design system.

use std::sync::Arc;

use iced::{
    advanced::{
        graphics::text::{self as graphics_text, cosmic_text, Raw, Renderer as _},
        layout, mouse, renderer,
        widget::{tree, Tree, Widget},
        Layout,
    },
    font::{Family, Weight},
    widget::{text::LineHeight, Text},
    Color, Element, Font, Length, Pixels, Rectangle, Renderer, Size, Theme,
};

use crate::tokens::{typography, TypeStyle};

/// The iced font of a type style.
pub fn font(style: TypeStyle) -> Font {
    Font {
        family: Family::Name(style.family),
        weight: weight(style.weight),
        ..Font::DEFAULT
    }
}

fn weight(value: u16) -> Weight {
    match value {
        0..=349 => Weight::Light,
        350..=449 => Weight::Normal,
        450..=549 => Weight::Medium,
        550..=649 => Weight::Semibold,
        650..=749 => Weight::Bold,
        _ => Weight::ExtraBold,
    }
}

/// Ascent and descent of a family as fractions of the font size (from the fonts' own
/// tables; Inter and Inter Display share theirs).
fn vertical_metrics(family: &str) -> (f32, f32) {
    match family {
        crate::tokens::family::DISPLAY => (0.984, 0.292),
        crate::tokens::family::CODE => (1.02, 0.30),
        _ => (0.96875, 0.2412),
    }
}

/// How far below this renderer's position a web browser draws text of a style, in
/// logical pixels.
///
/// The design references were drawn by a browser, which rounds a font's ascent and
/// descent to whole pixels before it centres the text in its line; this renderer does
/// not, and it places glyphs about half a pixel higher. Text is moved by this amount so
/// that a line of text sits where its reference has it.
pub fn browser_shift(style: TypeStyle) -> f32 {
    /// Measured against the references on single lines of 13 and 14 px text.
    const PLACEMENT: f32 = 0.6;
    let (ascent, descent) = vertical_metrics(style.family);
    let (ascent, descent) = (ascent * style.size, descent * style.size);
    ((ascent.round() - ascent) - (descent.round() - descent)) / 2.0 + PLACEMENT
}

/// Text in a type style. Its colour is inherited from the control it sits in unless
/// `.color()` is called. Styles with letter spacing are drawn by [`tracked`].
pub fn label<'a>(content: impl Into<String>, style: TypeStyle) -> Label<'a> {
    let content: String = content.into();
    let content = if style.uppercase {
        content.to_uppercase()
    } else {
        content
    };
    Label {
        // Full shaping: with the basic kind, letters are not kerned, and text is a pixel
        // or two wider than the references' browser sets it ("Yesterday", "Tools").
        text: iced::widget::text(content)
            .font(font(style))
            .size(Pixels(style.size))
            .line_height(LineHeight::Absolute(Pixels(style.line_height)))
            .shaping(iced::widget::text::Shaping::Advanced),
        shift: browser_shift(style),
    }
}

/// Text made by [`label`]: iced's text widget, drawn where a browser would draw it.
pub struct Label<'a> {
    text: Text<'a>,
    shift: f32,
}

impl<'a> Label<'a> {
    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.text = self.text.color(color);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.text = self.text.width(width);
        self
    }

    pub fn align_x(mut self, alignment: impl Into<iced::widget::text::Alignment>) -> Self {
        self.text = self.text.align_x(alignment);
        self
    }

    pub fn wrapping(mut self, wrapping: iced::widget::text::Wrapping) -> Self {
        self.text = self.text.wrapping(wrapping);
        self
    }

    /// Draws the text `dy` logical pixels lower (negative: higher) without changing the
    /// layout, for the places where a reference has it off the middle of its line.
    pub fn nudge(mut self, dy: f32) -> Self {
        self.shift += dy;
        self
    }
}

impl<'a, Message: 'a> From<Label<'a>> for Element<'a, Message> {
    fn from(label: Label<'a>) -> Self {
        Element::new(Nudge {
            dx: 0.0,
            content: label.text.into(),
            dy: label.shift,
        })
    }
}

/// Draws `content` moved by (`dx`, `dy`) logical pixels. Its place in the layout is
/// unchanged: for a mark that a reference has standing a few pixels off its place, also
/// beyond the edge of what holds it.
pub fn shifted<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    dx: f32,
    dy: f32,
) -> Element<'a, Message> {
    Element::new(Nudge {
        content: content.into(),
        dx,
        dy,
    })
}

/// Draws its content moved by (`dx`, `dy`); its place in the layout is unchanged.
struct Nudge<'a, Message> {
    dx: f32,
    content: Element<'a, Message>,
    dy: f32,
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Nudge<'a, Message> {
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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

        renderer.with_translation(iced::Vector::new(self.dx, self.dy), |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                defaults,
                layout,
                cursor,
                viewport,
            );
        });
    }
}

/// A section label: upper case, widely spaced, muted.
pub fn overline<'a, Message: 'a>(content: impl Into<String>) -> Element<'a, Message> {
    tracked(content, typography::OVERLINE)
        .color(crate::theme::muted())
        .into()
}

/// Single-line text with the letter spacing of its style, which iced's own text widget
/// cannot draw.
pub fn tracked(content: impl Into<String>, style: TypeStyle) -> Tracked {
    let content: String = content.into();
    Tracked {
        content: if style.uppercase {
            content.to_uppercase()
        } else {
            content
        },
        style,
        color: None,
    }
}

pub struct Tracked {
    content: String,
    style: TypeStyle,
    color: Option<Color>,
}

impl Tracked {
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

#[derive(Default)]
struct TrackedState {
    shaped_for: Option<(String, TypeStyle)>,
    buffer: Option<Arc<cosmic_text::Buffer>>,
    size: Size,
}

impl TrackedState {
    fn shape(&mut self, content: &str, style: TypeStyle) {
        if self
            .shaped_for
            .as_ref()
            .is_some_and(|(text, shaped)| text == content && *shaped == style)
        {
            return;
        }
        let mut font_system = graphics_text::font_system().write().expect("font system lock");
        let font_system = font_system.raw();
        let mut buffer = cosmic_text::Buffer::new(
            font_system,
            cosmic_text::Metrics::new(style.size, style.line_height),
        );
        buffer.set_size(font_system, None, None);
        let attributes = cosmic_text::Attrs::new()
            .family(cosmic_text::Family::Name(style.family))
            .weight(cosmic_text::Weight(style.weight))
            .letter_spacing(style.letter_spacing);
        buffer.set_text(
            font_system,
            content,
            &attributes,
            cosmic_text::Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(font_system, false);
        let (size, _) = graphics_text::measure(&buffer);
        // The spacing after the last letter is not part of the visible text.
        let trailing = style.letter_spacing * style.size;
        self.size = Size::new((size.width - trailing).max(0.0).ceil(), style.line_height);
        self.buffer = Some(Arc::new(buffer));
        self.shaped_for = Some((content.to_owned(), style));
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Tracked {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TrackedState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(TrackedState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<TrackedState>();
        state.shape(&self.content, self.style);
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, state.size))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<TrackedState>();
        let Some(buffer) = &state.buffer else {
            return;
        };
        let bounds = layout.bounds();
        let Some(clip_bounds) = bounds.intersection(viewport) else {
            return;
        };
        renderer.fill_raw(Raw {
            buffer: Arc::downgrade(buffer),
            position: bounds.position() + iced::Vector::new(0.0, browser_shift(self.style)),
            color: self.color.unwrap_or(defaults.text_color),
            clip_bounds,
        });
    }
}

impl<'a, Message: 'a> From<Tracked> for Element<'a, Message> {
    fn from(tracked: Tracked) -> Self {
        Element::new(tracked)
    }
}
