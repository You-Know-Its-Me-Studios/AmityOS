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

/// Text in a type style. Its colour is inherited from the control it sits in unless
/// `.color()` is called. Styles with letter spacing are drawn by [`tracked`].
pub fn label<'a>(content: impl Into<String>, style: TypeStyle) -> Text<'a> {
    let content: String = content.into();
    let content = if style.uppercase { content.to_uppercase() } else { content };
    iced::widget::text(content)
        .font(font(style))
        .size(Pixels(style.size))
        .line_height(LineHeight::Absolute(Pixels(style.line_height)))
}

/// A section label: upper case, widely spaced, muted.
pub fn overline<'a, Message: 'a>(content: impl Into<String>) -> Element<'a, Message> {
    tracked(content, typography::OVERLINE).color(crate::theme::muted()).into()
}

/// Single-line text with the letter spacing of its style, which iced's own text widget
/// cannot draw.
pub fn tracked(content: impl Into<String>, style: TypeStyle) -> Tracked {
    let content: String = content.into();
    Tracked {
        content: if style.uppercase { content.to_uppercase() } else { content },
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
        let mut buffer =
            cosmic_text::Buffer::new(font_system, cosmic_text::Metrics::new(style.size, style.line_height));
        buffer.set_size(font_system, None, None);
        let attributes = cosmic_text::Attrs::new()
            .family(cosmic_text::Family::Name(style.family))
            .weight(cosmic_text::Weight(style.weight))
            .letter_spacing(style.letter_spacing);
        buffer.set_text(font_system, content, &attributes, cosmic_text::Shaping::Advanced, None);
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
            position: bounds.position(),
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
