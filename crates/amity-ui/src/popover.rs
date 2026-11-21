//! A control that opens a panel next to itself: dropdowns and menus.
//!
//! [`Popover`] shows its `anchor` in place. Pressing the anchor (or Enter or Space while
//! it has keyboard focus) opens `panel` below it, above everything else in the window.
//! The panel closes when something in it is chosen, on a press outside it, and on Escape.

use iced::{
    advanced::{
        layout, mouse, overlay, renderer,
        widget::{
            operation::{Focusable, Operation},
            tree, Tree, Widget,
        },
        Clipboard, Layout, Shell,
    },
    keyboard::{self, key},
    touch, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};

use crate::pressable::draw_focus_ring;

/// Which edge of the anchor the panel lines up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

pub struct Popover<'a, Message> {
    anchor: Element<'a, Message>,
    panel: Element<'a, Message>,
    align: Align,
    gap: f32,
    focus_radius: f32,
}

/// A popover: `anchor` in place, `panel` shown below it when open.
pub fn popover<'a, Message>(
    anchor: impl Into<Element<'a, Message>>,
    panel: impl Into<Element<'a, Message>>,
) -> Popover<'a, Message> {
    Popover {
        anchor: anchor.into(),
        panel: panel.into(),
        align: Align::End,
        gap: 4.0,
        focus_radius: crate::tokens::radius::SMALL,
    }
}

impl<'a, Message> Popover<'a, Message> {
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Distance between the anchor and the panel.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Corner radius of the focus ring around the anchor.
    pub fn focus_radius(mut self, radius: f32) -> Self {
        self.focus_radius = radius;
        self
    }
}

#[derive(Default)]
struct State {
    is_open: bool,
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

impl<'a, Message: 'a> Widget<Message, Theme, Renderer> for Popover<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.anchor), Tree::new(&self.panel)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.anchor, &self.panel]);
    }

    fn size(&self) -> Size<Length> {
        self.anchor.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.anchor
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(None, layout.bounds(), state);
        operation.traverse(&mut |operation| {
            self.anchor
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, operation);
        });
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
        self.anchor.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.is_focused = false;
                if over {
                    state.is_open = !state.is_open;
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key, repeat: false, ..
            }) if state.is_focused => {
                if matches!(key, keyboard::Key::Named(key::Named::Enter | key::Named::Space)) {
                    state.is_open = !state.is_open;
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.anchor.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if tree.state.downcast_ref::<State>().is_focused {
            draw_focus_ring(renderer, layout.bounds(), self.focus_radius.into());
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let (state, children) = (&mut tree.state, &mut tree.children);
        let state = state.downcast_mut::<State>();
        if !state.is_open {
            return None;
        }
        Some(overlay::Element::new(Box::new(Panel {
            content: &mut self.panel,
            tree: &mut children[1],
            is_open: &mut state.is_open,
            anchor: layout.bounds() + translation,
            align: self.align,
            gap: self.gap,
        })))
    }
}

struct Panel<'a, 'b, Message> {
    content: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
    is_open: &'b mut bool,
    anchor: Rectangle,
    align: Align,
    gap: f32,
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Panel<'_, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node = self.content.as_widget_mut().layout(self.tree, renderer, &limits);
        let size = node.size();
        let x = match self.align {
            Align::Start => self.anchor.x,
            Align::End => self.anchor.x + self.anchor.width - size.width,
        };
        // Below the anchor; above it when there is no room below.
        let below = self.anchor.y + self.anchor.height + self.gap;
        let y = if below + size.height <= bounds.height {
            below
        } else {
            (self.anchor.y - self.gap - size.height).max(0.0)
        };
        let x = x.clamp(0.0, (bounds.width - size.width).max(0.0));
        node.move_to(Point::new(x, y))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.content.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        // The panel's messages are collected first: choosing something closes it.
        let mut chosen = Vec::new();
        let mut inner = Shell::new(&mut chosen);
        self.content.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut inner,
            &layout.bounds(),
        );
        let any = !inner.is_empty();
        shell.merge(inner, std::convert::identity);
        if any {
            *self.is_open = false;
            shell.request_redraw();
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if !cursor.is_over(layout.bounds()) {
                    *self.is_open = false;
                    shell.request_redraw();
                    // A press on the anchor is the anchor's to handle: it toggles.
                    if !cursor.is_over(self.anchor) {
                        shell.capture_event();
                    }
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            }) => {
                *self.is_open = false;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Window(window::Event::Unfocused) => {
                *self.is_open = false;
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }
}

impl<'a, Message: 'a> From<Popover<'a, Message>> for Element<'a, Message> {
    fn from(popover: Popover<'a, Message>) -> Self {
        Element::new(popover)
    }
}
