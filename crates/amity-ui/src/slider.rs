//! Sliders and meters (design system 8.2; screenshots 28 and 32).
//!
//! A slider is a 6 px track with a round knob whose centre travels the whole track, as
//! in the references. It takes keyboard focus: the arrow keys move it by one step, Home
//! and End go to the ends. A meter is the same track without a knob, read-only.

use iced::{
    advanced::{
        layout, mouse, renderer,
        widget::{
            operation::{Focusable, Operation},
            tree, Tree, Widget,
        },
        Clipboard, Layout, Shell,
    },
    border,
    keyboard::{self, key},
    touch,
    widget::{container, row, space, Container},
    window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
};

use crate::{
    pressable::draw_focus_ring,
    theme,
    tokens::{line, metric},
};

pub struct Slider<'a, Message> {
    fraction: f32,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
    width: Length,
    step: f32,
    fill: Option<Color>,
    thickness: f32,
    knob: Option<Color>,
    status: Option<bool>,
}

/// A slider at `fraction` (0 to 1) of its track.
pub fn slider<'a, Message>(fraction: f32, on_change: impl Fn(f32) -> Message + 'a) -> Slider<'a, Message> {
    Slider {
        fraction: fraction.clamp(0.0, 1.0),
        on_change: Box::new(on_change),
        width: Length::Fill,
        step: 0.05,
        fill: None,
        thickness: metric::SLIDER_TRACK,
        knob: None,
        status: None,
    }
}

impl<'a, Message> Slider<'a, Message> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// How far one press of an arrow key moves the slider (default 0.05).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.clamp(0.001, 1.0);
        self
    }

    /// The colour of the filled part instead of the accent.
    pub fn fill(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    /// The height of the track instead of the usual 6 (screenshot 33 has 8).
    pub fn thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness.clamp(1.0, KNOB);
        self
    }

    /// The colour of the knob instead of the text colour.
    pub fn knob(mut self, color: Color) -> Self {
        self.knob = Some(color);
        self
    }
}

#[derive(Default)]
struct State {
    is_dragging: bool,
    is_focused: bool,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.is_focused
    }
    fn focus(&mut self) {
        self.is_focused = true;
    }
    fn unfocus(&mut self) {
        self.is_focused = false;
    }
}

const KNOB: f32 = metric::SLIDER_KNOB;

/// The fraction for a pointer at `x` over a track that starts at `left` and is `width` wide.
pub fn fraction_at(x: f32, left: f32, width: f32) -> f32 {
    if width <= 0.0 {
        0.0
    } else {
        ((x - left) / width).clamp(0.0, 1.0)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Slider<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(KNOB))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, Length::Fixed(KNOB), Size::new(0.0, KNOB)))
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<State>());
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        // The knob overhangs the ends of the track by half its width.
        let reach = bounds.expand(KNOB / 2.0);
        let state = tree.state.downcast_mut::<State>();
        let mut moved_to = None;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.is_focused = false;
                if let Some(position) = cursor.position_over(reach) {
                    state.is_dragging = true;
                    moved_to = Some(fraction_at(position.x, bounds.x, bounds.width));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. })
                if state.is_dragging =>
            {
                if let Some(position) = cursor.position() {
                    moved_to = Some(fraction_at(position.x, bounds.x, bounds.width));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                if state.is_dragging {
                    state.is_dragging = false;
                    shell.capture_event();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) if state.is_focused => {
                let target = match key {
                    keyboard::Key::Named(key::Named::ArrowRight | key::Named::ArrowUp) => {
                        Some(self.fraction + self.step)
                    }
                    keyboard::Key::Named(key::Named::ArrowLeft | key::Named::ArrowDown) => {
                        Some(self.fraction - self.step)
                    }
                    keyboard::Key::Named(key::Named::Home) => Some(0.0),
                    keyboard::Key::Named(key::Named::End) => Some(1.0),
                    _ => None,
                };
                if let Some(target) = target {
                    moved_to = Some(target.clamp(0.0, 1.0));
                    shell.capture_event();
                }
            }
            _ => {}
        }
        if let Some(fraction) = moved_to {
            if (fraction - self.fraction).abs() > f32::EPSILON {
                shell.publish((self.on_change)(fraction));
            }
        }
        let hovered = cursor.is_over(reach) || state.is_dragging;
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            self.status = Some(hovered);
        } else if self.status.is_some_and(|last| last != hovered) {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        let track = Rectangle {
            x: bounds.x,
            y: bounds.y + (bounds.height - self.thickness) / 2.0,
            width: bounds.width,
            height: self.thickness,
        };
        let centre = bounds.x + bounds.width * self.fraction;
        let rounded = border::rounded(self.thickness / 2.0);
        renderer.fill_quad(
            renderer::Quad {
                bounds: track,
                border: rounded,
                ..renderer::Quad::default()
            },
            Background::Color(theme::color(line::TRACK)),
        );
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    width: (centre - track.x).max(0.0),
                    ..track
                },
                border: rounded,
                ..renderer::Quad::default()
            },
            Background::Color(self.fill.unwrap_or_else(theme::accent_color)),
        );
        let knob = Rectangle {
            x: centre - KNOB / 2.0,
            y: bounds.y + (bounds.height - KNOB) / 2.0,
            width: KNOB,
            height: KNOB,
        };
        let hovered = self.status.unwrap_or(false);
        renderer.fill_quad(
            renderer::Quad {
                bounds: knob,
                border: border::rounded(KNOB / 2.0),
                ..renderer::Quad::default()
            },
            Background::Color(if hovered {
                Color::WHITE
            } else {
                self.knob.unwrap_or_else(theme::text)
            }),
        );
        if tree.state.downcast_ref::<State>().is_focused {
            draw_focus_ring(renderer, knob, (KNOB / 2.0).into());
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.is_dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds().expand(KNOB / 2.0)) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: 'a> From<Slider<'a, Message>> for Element<'a, Message> {
    fn from(slider: Slider<'a, Message>) -> Self {
        Element::new(slider)
    }
}

/// A read-only bar: `fraction` of the track filled with `color`.
pub fn meter<'a, Message: 'a>(fraction: f32, color: Color, height: f32) -> Container<'a, Message> {
    let filled = (fraction.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let bar = |color: Color| {
        container(space())
            .height(height)
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: border::rounded(height / 2.0),
                ..container::Style::default()
            })
    };
    container(row![
        bar(color).width(Length::FillPortion(filled.max(1))),
        space().width(Length::FillPortion((1000 - filled).max(1))),
    ])
    .width(Length::Fill)
    .height(height)
    .style(move |_| container::Style {
        background: Some(Background::Color(theme::color(line::TRACK))),
        border: Border {
            radius: (height / 2.0).into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
}

#[cfg(test)]
mod tests {
    use super::fraction_at;

    #[test]
    fn the_pointer_position_maps_to_the_whole_track() {
        assert_eq!(fraction_at(100.0, 100.0, 200.0), 0.0);
        assert_eq!(fraction_at(200.0, 100.0, 200.0), 0.5);
        assert_eq!(fraction_at(300.0, 100.0, 200.0), 1.0);
        // Beyond the ends, and a track without width.
        assert_eq!(fraction_at(50.0, 100.0, 200.0), 0.0);
        assert_eq!(fraction_at(999.0, 100.0, 200.0), 1.0);
        assert_eq!(fraction_at(10.0, 0.0, 0.0), 0.0);
    }
}
