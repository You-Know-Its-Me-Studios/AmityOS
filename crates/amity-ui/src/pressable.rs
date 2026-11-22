//! The control every button, row, tile and tab is built on.
//!
//! iced's own button cannot take keyboard focus. A [`Pressable`] can: Tab reaches it,
//! Enter or Space activates it, and while it has keyboard focus it shows the focus ring
//! of the design system. Its look is a function of its [`Status`].

use iced::{
    advanced::{
        layout, mouse, overlay, renderer,
        widget::{
            operation::{Focusable, Operation},
            tree, Id, Tree, Widget,
        },
        Clipboard, Layout, Shell,
    },
    alignment, border,
    keyboard::{self, key},
    touch, window, Alignment, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Size, Theme, Vector,
};

use crate::{theme, tokens::metric};

/// What the control is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub hovered: bool,
    pub pressed: bool,
    /// Focused from the keyboard: the focus ring is showing.
    pub focused: bool,
    /// No action is attached.
    pub disabled: bool,
}

/// How the control looks in a [`Status`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Appearance {
    pub background: Option<Background>,
    pub border: Border,
    pub shadow: Shadow,
    /// The colour inherited by text inside that sets none itself.
    pub text_color: Option<Color>,
    /// Opacity of the whole control's fill and border (1.0 unless disabled).
    pub opacity: f32,
}

impl Appearance {
    pub fn filled(color: Color, radius: f32) -> Self {
        Self {
            background: Some(Background::Color(color)),
            border: border::rounded(radius),
            opacity: 1.0,
            ..Self::default()
        }
    }

    pub fn clear(radius: f32) -> Self {
        Self {
            border: border::rounded(radius),
            opacity: 1.0,
            ..Self::default()
        }
    }

    pub fn border(mut self, color: Color, width: f32) -> Self {
        self.border.color = color;
        self.border.width = width;
        self
    }

    pub fn text(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = shadow;
        self
    }
}

type StyleFn<'a> = Box<dyn Fn(Status) -> Appearance + 'a>;

pub struct Pressable<'a, Message> {
    content: Element<'a, Message>,
    id: Option<Id>,
    on_press: Option<Message>,
    /// What a press says when it has to say where the control stands (a popup that opens
    /// above its button): made from the control's place in its surface.
    on_press_at: Option<Box<dyn Fn(Rectangle) -> Message + 'a>>,
    on_secondary_press: Option<Message>,
    /// What a secondary press says when it has to say where it was: made from the
    /// control's place in its surface and the pointer's.
    on_secondary_press_at: Option<Box<dyn Fn(Rectangle, Point) -> Message + 'a>>,
    width: Length,
    height: Length,
    padding: Padding,
    align_x: alignment::Horizontal,
    align_y: alignment::Vertical,
    style: StyleFn<'a>,
    focusable: bool,
    /// How far the control reaches beyond the room it takes in its layout.
    outset: Padding,
    status: Option<Status>,
}

/// A control around `content`. Without [`Pressable::on_press`] it is disabled.
pub fn pressable<'a, Message>(content: impl Into<Element<'a, Message>>) -> Pressable<'a, Message> {
    Pressable {
        content: content.into(),
        id: None,
        on_press: None,
        on_press_at: None,
        on_secondary_press: None,
        on_secondary_press_at: None,
        width: Length::Shrink,
        height: Length::Shrink,
        padding: Padding::ZERO,
        align_x: alignment::Horizontal::Left,
        align_y: alignment::Vertical::Center,
        style: Box::new(|_| Appearance {
            opacity: 1.0,
            ..Appearance::default()
        }),
        focusable: true,
        outset: Padding::ZERO,
        status: None,
    }
}

impl<'a, Message> Pressable<'a, Message> {
    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// A press says where the control stands: `message` is given the control's place in
    /// its surface, with what it reaches beyond its layout.
    pub fn on_press_at(mut self, message: impl Fn(Rectangle) -> Message + 'a) -> Self {
        self.on_press_at = Some(Box::new(message));
        self
    }

    /// Whether a press does anything.
    fn enabled(&self) -> bool {
        self.on_press.is_some() || self.on_press_at.is_some()
    }

    /// The message for the secondary (right) mouse button, usually a context menu.
    pub fn on_secondary_press(mut self, message: Message) -> Self {
        self.on_secondary_press = Some(message);
        self
    }

    /// A secondary press says where it was (a menu that opens at the pointer, or at the
    /// control): `message` is given the control's place in its surface and the pointer's.
    pub fn on_secondary_press_at(mut self, message: impl Fn(Rectangle, Point) -> Message + 'a) -> Self {
        self.on_secondary_press_at = Some(Box::new(message));
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn align_x(mut self, alignment: impl Into<alignment::Horizontal>) -> Self {
        self.align_x = alignment.into();
        self
    }

    pub fn align_y(mut self, alignment: impl Into<alignment::Vertical>) -> Self {
        self.align_y = alignment.into();
        self
    }

    /// Centres the content in both directions.
    pub fn center(self) -> Self {
        self.align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center)
    }

    pub fn style(mut self, style: impl Fn(Status) -> Appearance + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    /// Takes the control out of the Tab order (for a part of a larger focusable control).
    pub fn skip_focus(mut self) -> Self {
        self.focusable = false;
        self
    }

    /// Lets the control's fill, its focus ring and the place it is pressed at reach
    /// beyond the room it takes in its layout: for a control that is to stand where its
    /// content stood without it (the taskbar's clock, screenshot 25).
    pub fn outset(mut self, outset: impl Into<Padding>) -> Self {
        self.outset = outset.into();
        self
    }

    /// The control's own rectangle for a place in the layout.
    fn reach(&self, bounds: Rectangle) -> Rectangle {
        Rectangle {
            x: bounds.x - self.outset.left,
            y: bounds.y - self.outset.top,
            width: bounds.width + self.outset.left + self.outset.right,
            height: bounds.height + self.outset.top + self.outset.bottom,
        }
    }
}

impl<Message: Clone> Pressable<'_, Message> {
    /// What a press says, for a control that stands at `bounds` (with what it reaches
    /// beyond its layout).
    fn press(&self, bounds: Rectangle) -> Option<Message> {
        match &self.on_press_at {
            Some(message) => Some(message(bounds)),
            None => self.on_press.clone(),
        }
    }
}

#[derive(Default)]
struct State {
    is_pressed: bool,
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

fn scale_alpha(color: Color, opacity: f32) -> Color {
    Color {
        a: color.a * opacity,
        ..color
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Pressable<'a, Message> {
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
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let (align_x, align_y) = (self.align_x, self.align_y);
        layout::positioned(
            limits,
            self.width,
            self.height,
            self.padding,
            |limits| {
                self.content
                    .as_widget_mut()
                    .layout(&mut tree.children[0], renderer, &limits.loose())
            },
            |content, size| content.align(Alignment::from(align_x), Alignment::from(align_y), size),
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.focusable && self.enabled() {
            let state = tree.state.downcast_mut::<State>();
            operation.focusable(self.id.as_ref(), layout.bounds(), state);
        } else {
            operation.container(self.id.as_ref(), layout.bounds());
        }
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout.children().next().unwrap(),
                renderer,
                operation,
            );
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
        let bounds = self.reach(layout.bounds());
        let state = tree.state.downcast_mut::<State>();

        if !shell.is_event_captured() {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(touch::Event::FingerPressed { .. }) => {
                    // The pointer takes over from the keyboard: the ring goes away.
                    state.is_focused = false;
                    if self.enabled() && cursor.is_over(bounds) {
                        state.is_pressed = true;
                        shell.capture_event();
                    }
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | Event::Touch(touch::Event::FingerLifted { .. }) => {
                    if state.is_pressed {
                        state.is_pressed = false;
                        if let (Some(message), true) = (self.press(bounds), cursor.is_over(bounds)) {
                            shell.publish(message);
                        }
                        shell.capture_event();
                    }
                }
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                    let at = cursor.position_over(bounds);
                    if let (Some(message), Some(point)) = (&self.on_secondary_press_at, at) {
                        shell.publish(message(bounds, point));
                        shell.capture_event();
                    } else if let (Some(message), Some(_)) = (&self.on_secondary_press, at) {
                        shell.publish(message.clone());
                        shell.capture_event();
                    }
                }
                Event::Touch(touch::Event::FingerLost { .. }) => state.is_pressed = false,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key, repeat: false, ..
                }) if state.is_focused => {
                    let activates =
                        matches!(key, keyboard::Key::Named(key::Named::Enter | key::Named::Space));
                    if let (Some(message), true) = (self.press(bounds), activates) {
                        shell.publish(message);
                        shell.capture_event();
                    }
                }
                _ => {}
            }
        }

        let status = Status {
            hovered: cursor.is_over(bounds),
            pressed: state.is_pressed,
            focused: state.is_focused,
            disabled: !self.enabled(),
        };
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            self.status = Some(status);
        } else if self.status.is_some_and(|last| last != status) {
            shell.request_redraw();
        }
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

        let bounds = self.reach(layout.bounds());
        let state = tree.state.downcast_ref::<State>();
        let status = self.status.unwrap_or(Status {
            focused: state.is_focused,
            disabled: !self.enabled(),
            ..Status::default()
        });
        let appearance = (self.style)(status);
        let opacity = appearance.opacity;

        if appearance.background.is_some() || appearance.border.width > 0.0 || appearance.shadow.color.a > 0.0
        {
            let background = match appearance.background {
                Some(Background::Color(color)) => Background::Color(scale_alpha(color, opacity)),
                Some(other) => other,
                None => Background::Color(Color::TRANSPARENT),
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border {
                        color: scale_alpha(appearance.border.color, opacity),
                        ..appearance.border
                    },
                    shadow: appearance.shadow,
                    ..renderer::Quad::default()
                },
                background,
            );
        }

        let text_color = appearance.text_color.unwrap_or(defaults.text_color);
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            &renderer::Style {
                text_color: scale_alpha(text_color, opacity),
            },
            layout.children().next().unwrap(),
            cursor,
            viewport,
        );

        if status.focused && !status.disabled {
            draw_focus_ring(renderer, bounds, appearance.border.radius);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        );
        if inner != mouse::Interaction::default() {
            inner
        } else if self.enabled() && cursor.is_over(self.reach(layout.bounds())) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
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

/// The focus ring of the design system: a 1 px ring in the accent where the control's own
/// border is, and a halo of the accent outside it (screenshot 04, "Focus ring"). The ring
/// uses the full accent, which the sheet draws fainter, to reach 3:1 against every surface.
pub fn draw_focus_ring(renderer: &mut Renderer, bounds: Rectangle, radius: border::Radius) {
    use iced::advanced::Renderer as _;

    let ring = metric::FOCUS_RING;
    let halo = metric::FOCUS_HALO;
    let grow = |radius: border::Radius, by: f32| border::Radius {
        top_left: radius.top_left + by,
        top_right: radius.top_right + by,
        bottom_right: radius.bottom_right + by,
        bottom_left: radius.bottom_left + by,
    };
    renderer.fill_quad(
        renderer::Quad {
            bounds: bounds.expand(halo),
            border: Border {
                color: theme::focus_halo(),
                width: halo,
                radius: grow(radius, halo),
            },
            ..renderer::Quad::default()
        },
        Background::Color(Color::TRANSPARENT),
    );
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: Border {
                color: theme::accent_color(),
                width: ring,
                radius,
            },
            ..renderer::Quad::default()
        },
        Background::Color(Color::TRANSPARENT),
    );
}

impl<'a, Message: Clone + 'a> From<Pressable<'a, Message>> for Element<'a, Message> {
    fn from(pressable: Pressable<'a, Message>) -> Self {
        Element::new(pressable)
    }
}
