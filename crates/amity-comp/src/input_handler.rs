use std::{convert::TryInto, sync::atomic::Ordering};

use amity_ipc::CompositorMessage;

use crate::{
    focus::{KeyboardFocusTarget, PointerFocusTarget},
    layout::Tiling,
    shell::FullscreenSurface,
    shortcuts::Bindings,
    AmityState,
};

#[cfg(feature = "udev")]
use crate::udev::UdevData;
use smithay::{
    backend::input::{
        self, Axis, AxisSource, Event, InputBackend, InputEvent, KeyState, KeyboardKeyEvent,
        PointerAxisEvent, PointerButtonEvent,
    },
    desktop::{layer_map_for_output, WindowSurfaceType},
    input::{
        keyboard::{keysyms as xkb, FilterResult, Keysym, ModifiersState},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    reexports::wayland_server::protocol::wl_pointer,
    utils::{IsAlive, Logical, Point, Serial, SERIAL_COUNTER as SCOUNTER},
    wayland::{
        compositor::with_states,
        input_method::InputMethodSeat,
        shell::wlr_layer::{KeyboardInteractivity, Layer as WlrLayer, LayerSurfaceCachedState},
    },
};

#[cfg(any(feature = "winit", feature = "x11", feature = "udev"))]
use smithay::backend::input::AbsolutePositionEvent;

#[cfg(any(feature = "winit", feature = "x11"))]
use smithay::output::Output;
use tracing::{debug, error, info};

use crate::state::Backend;
#[cfg(feature = "udev")]
use smithay::{
    backend::{
        input::{
            Device, DeviceCapability, GestureBeginEvent, GestureEndEvent, GesturePinchUpdateEvent as _,
            GestureSwipeUpdateEvent as _, PointerMotionEvent, ProximityState, TabletToolButtonEvent,
            TabletToolEvent, TabletToolProximityEvent, TabletToolTipEvent, TabletToolTipState, TouchEvent,
        },
        session::Session,
    },
    input::{
        pointer::{
            GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
            GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent,
            RelativeMotionEvent,
        },
        touch::{DownEvent, UpEvent},
    },
    reexports::wayland_server::DisplayHandle,
    wayland::{
        pointer_constraints::{with_pointer_constraint, PointerConstraint},
        seat::WaylandFocus,
        tablet_manager::{TabletDescriptor, TabletSeatTrait},
    },
};

impl<BackendData: Backend> AmityState<BackendData> {
    /// Carries out a shortcut that works the same on every backend.
    fn process_common_key_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::None => (),
            KeyAction::Quit => {
                info!("Quitting.");
                self.running.store(false, Ordering::SeqCst);
            }
            KeyAction::VtSwitch(vt) => {
                debug!(vt, "virtual terminal switching is not available on this backend");
            }
            KeyAction::ToggleLauncher => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::ToggleLauncher);
            }
            KeyAction::PowerDialog => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::Power);
            }
            KeyAction::Switcher { reverse } => {
                if self.wm.switcher().is_none() {
                    // Opening the switcher closes the launcher and menus.
                    self.shell_send(&CompositorMessage::Dismiss);
                }
                self.switcher_step(reverse);
            }
            KeyAction::SwitcherCancel => self.switcher_cancel(),
            KeyAction::CloseWindow => {
                if let Some(window) = self.active_window() {
                    self.close_window(&window);
                }
            }
            KeyAction::ToggleMaximize => {
                if let Some(window) = self.active_window() {
                    self.toggle_maximize(&window);
                }
            }
            KeyAction::Snap(tiling) => {
                if let Some(window) = self.active_window() {
                    self.set_tiling(&window, tiling);
                }
            }
            KeyAction::Restore => {
                if let Some(window) = self.active_window() {
                    self.set_tiling(&window, Tiling::Floating);
                }
            }
            // What the shell shows or starts: it is told, and does it.
            KeyAction::ShortcutSheet => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::ShortcutSheet);
            }
            KeyAction::OpenSettings => self.shell_send(&CompositorMessage::OpenSettings),
            KeyAction::ControlCenter => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::ControlCenter);
            }
            KeyAction::OpenTerminal => self.shell_send(&CompositorMessage::OpenTerminal),
            // The shell is told the keys: it finds the shortcut that has them in the
            // settings as they are when it reads them.
            KeyAction::Custom(place) => {
                if let Some(keys) = self.bindings.custom_keys(place).map(str::to_owned) {
                    self.shell_send(&CompositorMessage::RunShortcut { keys });
                }
            }
            KeyAction::Overview => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::Overview);
            }
            KeyAction::StepWorkspace(step) => self.shell_send(&CompositorMessage::StepWorkspace { step }),
            KeyAction::Screenshot => {
                self.switcher_cancel();
                self.shell_send(&CompositorMessage::Screenshot);
            }
            KeyAction::Lock => self.lock_session(),
            KeyAction::SnapLayouts => {
                // Where the window is on its output: the shell shows the layouts beside it.
                let (id, place) = self
                    .active_window()
                    .and_then(|window| {
                        let place = self.window_place(&window)?;
                        let origin = self
                            .output_of(&window)
                            .and_then(|output| self.space.output_geometry(&output))
                            .map(|geometry| geometry.loc)
                            .unwrap_or_default();
                        Some((
                            window.id()?,
                            [
                                place.loc.x - origin.x,
                                place.loc.y - origin.y,
                                place.size.w,
                                place.size.h,
                            ],
                        ))
                    })
                    .unwrap_or((0, [0; 4]));
                self.shell_send(&CompositorMessage::SnapLayouts { id, place });
            }
            // With one layout this changes nothing.
            KeyAction::NextLayout => {
                if let Some(keyboard) = self.seat.get_keyboard() {
                    keyboard.with_xkb_state(self, |mut context| context.cycle_next_layout());
                }
            }
        }
    }

    /// The shell surface that currently demands all keyboard input (the
    /// launcher), if one is mapped.
    pub(crate) fn exclusive_keyboard_layer(&self) -> Option<smithay::desktop::LayerSurface> {
        for layer in self.layer_shell_state.layer_surfaces().rev() {
            let data = with_states(layer.wl_surface(), |states| {
                *states.cached_state.get::<LayerSurfaceCachedState>().current()
            });
            if data.keyboard_interactivity == KeyboardInteractivity::Exclusive
                && (data.layer == WlrLayer::Top || data.layer == WlrLayer::Overlay)
            {
                let mapped = self.space.outputs().find_map(|o| {
                    let map = layer_map_for_output(o);
                    let cloned = map.layers().find(|l| l.layer_surface() == &layer).cloned();
                    cloned
                });
                // Locked: only the lock screen's surfaces take the keyboard.
                if mapped
                    .as_ref()
                    .is_some_and(|mapped| !self.locked || crate::lock::allowed(mapped))
                {
                    return mapped;
                }
            }
        }
        None
    }

    /// Gives the keyboard to a shell surface that demands it, and takes it
    /// back from a shell surface that no longer accepts it. Runs once per
    /// event-loop iteration.
    pub fn sync_shell_keyboard_focus(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        if let Some(layer) = self.exclusive_keyboard_layer() {
            let target = KeyboardFocusTarget::from(layer);
            if keyboard.current_focus().as_ref() != Some(&target) {
                keyboard.set_focus(self, Some(target), SCOUNTER.next_serial());
            }
        } else if self.locked {
            // Locked: the keyboard is the lock screen's or nobody's.
            let allowed = matches!(
                keyboard.current_focus(),
                Some(KeyboardFocusTarget::LayerSurface(ref layer))
                    if layer.alive() && layer.can_receive_keyboard_focus() && crate::lock::allowed(layer)
            );
            if !allowed && keyboard.current_focus().is_some() {
                keyboard.set_focus(self, None, SCOUNTER.next_serial());
            }
        } else if let Some(KeyboardFocusTarget::LayerSurface(layer)) = keyboard.current_focus() {
            if !layer.alive() || !layer.can_receive_keyboard_focus() {
                self.restore_window_focus();
            }
        }
    }

    fn keyboard_key_to_action<B: InputBackend>(&mut self, evt: B::KeyboardKeyEvent) -> KeyAction {
        self.key_to_action(evt.key_code(), evt.state(), Event::time_msec(&evt))
    }

    /// Applies the keyboard's settings (Settings > Keyboard & shortcuts) when they are
    /// not the ones in use: the layout, how fast a held key repeats, and after how long.
    /// A layout that xkb does not have leaves the keyboard as it is.
    pub(crate) fn apply_keyboard_settings(&mut self) {
        let Some((settings, other_layouts)) = self.keyboard_settings.changed() else {
            return;
        };
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let (rate, delay) = settings.repeat();
        keyboard.change_repeat_info(rate as i32, delay as i32);
        // A new keymap puts the keyboard back on its first layout: only for other
        // layouts, not when the repeat alone changed.
        if !other_layouts {
            return;
        }
        let (layout, variant) = settings.xkb_layouts();
        let config = smithay::input::keyboard::XkbConfig {
            layout: &layout,
            variant: &variant,
            ..Default::default()
        };
        if let Err(error) = keyboard.set_xkb_config(self, config) {
            tracing::warn!(
                layout,
                ?error,
                "the keyboard layout of the settings could not be used"
            );
        }
    }

    /// Takes a key press or release: delivers it to the client that has the keyboard, or
    /// returns the shortcut it is.
    pub(crate) fn key_to_action(
        &mut self,
        keycode: smithay::input::keyboard::Keycode,
        state: KeyState,
        time: u32,
    ) -> KeyAction {
        debug!(?keycode, ?state, "key");
        let serial = SCOUNTER.next_serial();
        let keyboard = self.seat.get_keyboard().unwrap();

        // The launcher takes all typing while it is open. Shortcuts that act on
        // the window behind it are then not shortcuts; the ones that open and
        // close shell surfaces still are, so the same shortcut closes it again.
        self.sync_shell_keyboard_focus();
        let shell_has_keyboard = self.exclusive_keyboard_layer().is_some();

        let pressed = state == KeyState::Pressed;
        let code = keycode.raw();
        let dev_keys = dev_keys_enabled();
        // Settings > Keyboard & shortcuts: what was changed there holds from the next
        // key on.
        if pressed {
            self.bindings.refresh();
            self.apply_keyboard_settings();
        }
        // Keys whose press was consumed here; their release is consumed too.
        let mut suppressed_keys = std::mem::take(&mut self.suppressed_keys);
        let mut commit_switcher = false;

        let action = keyboard
            .input(self, keycode, state, serial, time, |data, modifiers, handle| {
                let keysym = handle.modified_sym();
                debug!(
                    ?state,
                    mods = ?modifiers,
                    keysym = ::xkbcommon::xkb::keysym_get_name(keysym),
                    "keysym"
                );

                if data.wm.switcher().is_some() {
                    if !modifiers.alt {
                        // Alt was released. Forward this event, so the client
                        // that saw Alt go down also sees it come up, and commit
                        // once the event is delivered.
                        commit_switcher = true;
                        return FilterResult::Forward;
                    }
                    // Everything else belongs to the switcher while it is open.
                    if !pressed {
                        suppressed_keys.retain(|key| *key != code);
                        return FilterResult::Intercept(KeyAction::None);
                    }
                    suppressed_keys.push(code);
                    let action = if keysym == Keysym::Tab || keysym == Keysym::ISO_Left_Tab {
                        KeyAction::Switcher {
                            reverse: modifiers.shift,
                        }
                    } else if keysym == Keysym::Escape || keysym == Keysym::BackSpace {
                        KeyAction::SwitcherCancel
                    } else {
                        KeyAction::None
                    };
                    return FilterResult::Intercept(action);
                }

                if pressed {
                    // Letter shortcuts also work on layouts without Latin letters.
                    let latin = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(keysym);
                    let locked = data.locked;
                    let action =
                        process_keyboard_shortcut(*modifiers, keysym, latin, dev_keys, &data.bindings)
                            .filter(|action| !shell_has_keyboard || action.allowed_over_shell_surface())
                            // While the session is locked only the power dialog and switching
                            // terminals are shortcuts; other keys go to the lock screen.
                            .filter(|action| !locked || action.allowed_while_locked());
                    if let Some(action) = action {
                        suppressed_keys.push(code);
                        return FilterResult::Intercept(action);
                    }
                    FilterResult::Forward
                } else if suppressed_keys.contains(&code) {
                    suppressed_keys.retain(|key| *key != code);
                    FilterResult::Intercept(KeyAction::None)
                } else {
                    FilterResult::Forward
                }
            })
            .unwrap_or(KeyAction::None);

        self.suppressed_keys = suppressed_keys;
        if commit_switcher {
            self.switcher_commit();
        }
        action
    }

    fn on_pointer_button<B: InputBackend>(&mut self, evt: B::PointerButtonEvent) {
        let state = wl_pointer::ButtonState::from(evt.state());
        self.pointer_button(evt.button_code(), state, evt.time_msec());
    }

    /// Takes a press or release of a pointer button where the pointer is.
    pub(crate) fn pointer_button(&mut self, button: u32, state: wl_pointer::ButtonState, time: u32) {
        let serial = SCOUNTER.next_serial();
        if wl_pointer::ButtonState::Pressed == state {
            self.update_keyboard_focus(self.pointer.current_location(), serial);
        };
        let pointer = self.pointer.clone();
        pointer.button(
            self,
            &ButtonEvent {
                button,
                state: state.try_into().unwrap(),
                serial,
                time,
            },
        );
        pointer.frame(self);
    }

    /// Moves the pointer to a place in the global space.
    pub(crate) fn pointer_move_to(&mut self, location: Point<f64, Logical>, time: u32) {
        let pointer = self.pointer.clone();
        let under = self.surface_under(location);
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location,
                serial: SCOUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
    }

    /// Carries out a shortcut on a backend without virtual terminals.
    pub(crate) fn process_key_action(&mut self, action: KeyAction) {
        self.process_common_key_action(action);
    }

    /// Click to focus: moves keyboard focus to what was pressed on.
    fn update_keyboard_focus(&mut self, location: Point<f64, Logical>, serial: Serial) {
        // A press anywhere cancels the window switcher.
        self.switcher_cancel();

        let keyboard = self.seat.get_keyboard().unwrap();
        let touch = self.seat.get_touch();
        let input_method_grab = self.seat.input_method().keyboard_grabbed();

        // change the keyboard focus unless the pointer or keyboard is grabbed
        // We test for any matching surface type here but always use the root
        // (in case of a window the toplevel) surface for the focus.
        // So for example if a user clicks on a subsurface or popup the toplevel
        // will receive the keyboard focus. Directly assigning the focus to the
        // matching surface leads to issues with clients dismissing popups and
        // subsurface menus (for example firefox-wayland).
        // see here for a discussion about that issue:
        // https://gitlab.freedesktop.org/wayland/wayland/-/issues/294
        if self.pointer.is_grabbed()
            || (keyboard.is_grabbed() && !input_method_grab)
            || touch.map(|touch| touch.is_grabbed()).unwrap_or(false)
        {
            return;
        }

        let output = self.space.output_under(location).next().cloned();
        if self.locked {
            // Locked: a press can give the keyboard only to the lock screen's surfaces.
            if let Some(output) = output.as_ref() {
                let point = location - self.space.output_geometry(output).unwrap().loc.to_f64();
                let layer = crate::lock::allowed_layer_under(&layer_map_for_output(output), point);
                if let Some(layer) = layer.filter(|layer| layer.can_receive_keyboard_focus()) {
                    keyboard.set_focus(self, Some(layer.into()), serial);
                }
            }
            return;
        }
        if let Some(output) = output.as_ref() {
            let output_geo = self.space.output_geometry(output).unwrap();
            let point = location - output_geo.loc.to_f64();

            if let Some(window) = output
                .user_data()
                .get::<FullscreenSurface>()
                .and_then(|f| f.covering())
            {
                if window.surface_under(point, WindowSurfaceType::ALL).is_some() {
                    self.focus_window(&window);
                    return;
                }
            }

            // Shell surfaces above the windows (taskbar, launcher).
            let layer_hit = {
                let layers = layer_map_for_output(output);
                layers
                    .layer_under(WlrLayer::Overlay, point)
                    .or_else(|| layers.layer_under(WlrLayer::Top, point))
                    .filter(|layer| {
                        let layer_loc = layers.layer_geometry(layer).unwrap().loc.to_f64();
                        layer
                            .surface_under(point - layer_loc, WindowSurfaceType::ALL)
                            .is_some()
                    })
                    .cloned()
            };
            if let Some(layer) = layer_hit {
                if layer.can_receive_keyboard_focus() {
                    keyboard.set_focus(self, Some(layer.into()), serial);
                }
                // A press on a shell surface never reaches the window below it.
                return;
            }
        }

        if let Some(window) = self.space.element_under(location).map(|(w, _)| w.clone()) {
            if window.record().is_some() {
                self.focus_window(&window);
            } else {
                // An unmanaged X11 window, such as a menu.
                self.space.raise_element(&window, false);
                #[cfg(feature = "xwayland")]
                if let Some(surface) = window.0.x11_surface() {
                    if let Some(xwm) = self.xwm.as_mut() {
                        let _ = xwm.raise_window(surface);
                    }
                }
                keyboard.set_focus(self, Some(window.into()), serial);
            }
            return;
        }

        if let Some(output) = output.as_ref() {
            let output_geo = self.space.output_geometry(output).unwrap();
            let point = location - output_geo.loc.to_f64();
            let layer_hit = {
                let layers = layer_map_for_output(output);
                layers
                    .layer_under(WlrLayer::Bottom, point)
                    .or_else(|| layers.layer_under(WlrLayer::Background, point))
                    .filter(|layer| {
                        let layer_loc = layers.layer_geometry(layer).unwrap().loc.to_f64();
                        layer.can_receive_keyboard_focus()
                            && layer
                                .surface_under(point - layer_loc, WindowSurfaceType::ALL)
                                .is_some()
                    })
                    .cloned()
            };
            if let Some(layer) = layer_hit {
                keyboard.set_focus(self, Some(layer.into()), serial);
                return;
            }
        }

        // A press on the empty desktop takes focus away from windows.
        self.clear_window_focus();
    }

    /// Re-evaluates what is under the pointer when the scene changed without the
    /// pointer moving: a window opened, closed, moved or was raised there, or a
    /// drag ended. Without this the next click would go to what used to be
    /// there, or nowhere. Runs once per event-loop iteration.
    pub fn refresh_pointer_focus(&mut self) {
        let pointer = self.pointer.clone();
        // While something holds the pointer (a drag, a menu), focus is its business.
        if pointer.is_grabbed() {
            return;
        }
        let location = pointer.current_location();
        let under = self.surface_under(location);
        let target_changed = pointer.current_focus() != under.as_ref().map(|(target, _)| target.clone());
        // The same surface can also move under a pointer that stays where it is; the
        // client then needs the pointer's new position within the surface.
        let scene = Some((location, under.clone()));
        let surface_moved = self.pointer_scene != scene
            && self
                .pointer_scene
                .as_ref()
                .is_some_and(|(previous, _)| *previous == location);
        self.pointer_scene = scene;
        if !target_changed && !surface_moved {
            return;
        }
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location,
                serial: SCOUNTER.next_serial(),
                time: self.clock.now().as_millis(),
            },
        );
        pointer.frame(self);
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(PointerFocusTarget, Point<f64, Logical>)> {
        let output = self.space.outputs().find(|o| {
            let geometry = self.space.output_geometry(o).unwrap();
            geometry.contains(pos.to_i32_round())
        })?;
        let output_geo = self.space.output_geometry(output).unwrap();
        let layers = layer_map_for_output(output);

        // Locked: only the lock screen's surfaces are under the pointer.
        if self.locked {
            let point = pos - output_geo.loc.to_f64();
            let layer = crate::lock::allowed_layer_under(&layers, point)?;
            let layer_loc = layers.layer_geometry(&layer)?.loc;
            return layer
                .surface_under(point - layer_loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(surface, loc)| {
                    (
                        PointerFocusTarget::from(surface),
                        (loc + layer_loc + output_geo.loc).to_f64(),
                    )
                });
        }

        let mut under = None;
        if let Some((surface, loc)) = output
            .user_data()
            .get::<FullscreenSurface>()
            .and_then(|f| f.covering())
            .and_then(|w| w.surface_under(pos - output_geo.loc.to_f64(), WindowSurfaceType::ALL))
        {
            under = Some((surface, loc + output_geo.loc));
        } else if let Some(focus) = layers
            .layer_under(WlrLayer::Overlay, pos - output_geo.loc.to_f64())
            .or_else(|| layers.layer_under(WlrLayer::Top, pos - output_geo.loc.to_f64()))
            .and_then(|layer| {
                let layer_loc = layers.layer_geometry(layer).unwrap().loc;
                layer
                    .surface_under(
                        pos - output_geo.loc.to_f64() - layer_loc.to_f64(),
                        WindowSurfaceType::ALL,
                    )
                    .map(|(surface, loc)| {
                        (
                            PointerFocusTarget::from(surface),
                            loc + layer_loc + output_geo.loc,
                        )
                    })
            })
        {
            under = Some(focus)
        } else if let Some(focus) = self.space.element_under(pos).and_then(|(window, loc)| {
            window
                .surface_under(pos - loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(surface, surf_loc)| (surface, surf_loc + loc))
        }) {
            under = Some(focus);
        } else if let Some(focus) = layers
            .layer_under(WlrLayer::Bottom, pos - output_geo.loc.to_f64())
            .or_else(|| layers.layer_under(WlrLayer::Background, pos - output_geo.loc.to_f64()))
            .and_then(|layer| {
                let layer_loc = layers.layer_geometry(layer).unwrap().loc;
                layer
                    .surface_under(
                        pos - output_geo.loc.to_f64() - layer_loc.to_f64(),
                        WindowSurfaceType::ALL,
                    )
                    .map(|(surface, loc)| {
                        (
                            PointerFocusTarget::from(surface),
                            loc + layer_loc + output_geo.loc,
                        )
                    })
            })
        {
            under = Some(focus)
        };
        under.map(|(s, l)| (s, l.to_f64()))
    }

    fn on_pointer_axis<B: InputBackend>(&mut self, evt: B::PointerAxisEvent) {
        let horizontal_amount = evt
            .amount(input::Axis::Horizontal)
            .unwrap_or_else(|| evt.amount_v120(input::Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.);
        let vertical_amount = evt
            .amount(input::Axis::Vertical)
            .unwrap_or_else(|| evt.amount_v120(input::Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.);
        let horizontal_amount_discrete = evt.amount_v120(input::Axis::Horizontal);
        let vertical_amount_discrete = evt.amount_v120(input::Axis::Vertical);

        {
            let mut frame = AxisFrame::new(evt.time_msec()).source(evt.source());
            if horizontal_amount != 0.0 {
                frame = frame.relative_direction(Axis::Horizontal, evt.relative_direction(Axis::Horizontal));
                frame = frame.value(Axis::Horizontal, horizontal_amount);
                if let Some(discrete) = horizontal_amount_discrete {
                    frame = frame.v120(Axis::Horizontal, discrete as i32);
                }
            }
            if vertical_amount != 0.0 {
                frame = frame.relative_direction(Axis::Vertical, evt.relative_direction(Axis::Vertical));
                frame = frame.value(Axis::Vertical, vertical_amount);
                if let Some(discrete) = vertical_amount_discrete {
                    frame = frame.v120(Axis::Vertical, discrete as i32);
                }
            }
            if evt.source() == AxisSource::Finger {
                if evt.amount(Axis::Horizontal) == Some(0.0) {
                    frame = frame.stop(Axis::Horizontal);
                }
                if evt.amount(Axis::Vertical) == Some(0.0) {
                    frame = frame.stop(Axis::Vertical);
                }
            }
            let pointer = self.pointer.clone();
            pointer.axis(self, frame);
            pointer.frame(self);
        }
    }
}

#[cfg(any(feature = "winit", feature = "x11"))]
impl<BackendData: Backend> AmityState<BackendData> {
    pub fn process_input_event_windowed<B: InputBackend>(&mut self, event: InputEvent<B>, output_name: &str) {
        match event {
            InputEvent::Keyboard { event } => {
                let action = self.keyboard_key_to_action::<B>(event);
                self.process_common_key_action(action);
            }

            InputEvent::PointerMotionAbsolute { event } => {
                let output = self
                    .space
                    .outputs()
                    .find(|o| o.name() == output_name)
                    .unwrap()
                    .clone();
                self.on_pointer_move_absolute_windowed::<B>(event, &output)
            }
            InputEvent::PointerButton { event } => self.on_pointer_button::<B>(event),
            InputEvent::PointerAxis { event } => self.on_pointer_axis::<B>(event),
            _ => (), // other events are not handled in anvil (yet)
        }
    }

    fn on_pointer_move_absolute_windowed<B: InputBackend>(
        &mut self,
        evt: B::PointerMotionAbsoluteEvent,
        output: &Output,
    ) {
        let output_geo = self.space.output_geometry(output).unwrap();

        let pos = evt.position_transformed(output_geo.size) + output_geo.loc.to_f64();
        let serial = SCOUNTER.next_serial();

        let pointer = self.pointer.clone();
        let under = self.surface_under(pos);
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location: pos,
                serial,
                time: evt.time_msec(),
            },
        );
        pointer.frame(self);
    }

    pub fn release_all_keys(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        for keycode in keyboard.pressed_keys() {
            keyboard.input(
                self,
                keycode,
                KeyState::Released,
                SCOUNTER.next_serial(),
                0,
                |_, _, _| FilterResult::Forward::<bool>,
            );
        }
    }
}

#[cfg(feature = "udev")]
impl AmityState<UdevData> {
    pub fn process_input_event<B: InputBackend>(&mut self, dh: &DisplayHandle, event: InputEvent<B>) {
        match event {
            InputEvent::Keyboard { event, .. } => match self.keyboard_key_to_action::<B>(event) {
                KeyAction::VtSwitch(vt) => {
                    info!(to = vt, "Trying to switch vt");
                    if let Err(err) = self.backend_data.session.change_vt(vt) {
                        error!(vt, "Error switching vt: {}", err);
                    }
                }
                action => self.process_common_key_action(action),
            },
            InputEvent::PointerMotion { event, .. } => self.on_pointer_move::<B>(dh, event),
            InputEvent::PointerMotionAbsolute { event, .. } => self.on_pointer_move_absolute::<B>(dh, event),
            InputEvent::PointerButton { event, .. } => self.on_pointer_button::<B>(event),
            InputEvent::PointerAxis { event, .. } => self.on_pointer_axis::<B>(event),
            InputEvent::TabletToolAxis { event, .. } => self.on_tablet_tool_axis::<B>(event),
            InputEvent::TabletToolProximity { event, .. } => self.on_tablet_tool_proximity::<B>(dh, event),
            InputEvent::TabletToolTip { event, .. } => self.on_tablet_tool_tip::<B>(event),
            InputEvent::TabletToolButton { event, .. } => self.on_tablet_button::<B>(event),
            InputEvent::GestureSwipeBegin { event, .. } => self.on_gesture_swipe_begin::<B>(event),
            InputEvent::GestureSwipeUpdate { event, .. } => self.on_gesture_swipe_update::<B>(event),
            InputEvent::GestureSwipeEnd { event, .. } => self.on_gesture_swipe_end::<B>(event),
            InputEvent::GesturePinchBegin { event, .. } => self.on_gesture_pinch_begin::<B>(event),
            InputEvent::GesturePinchUpdate { event, .. } => self.on_gesture_pinch_update::<B>(event),
            InputEvent::GesturePinchEnd { event, .. } => self.on_gesture_pinch_end::<B>(event),
            InputEvent::GestureHoldBegin { event, .. } => self.on_gesture_hold_begin::<B>(event),
            InputEvent::GestureHoldEnd { event, .. } => self.on_gesture_hold_end::<B>(event),

            InputEvent::TouchDown { event } => self.on_touch_down::<B>(event),
            InputEvent::TouchUp { event } => self.on_touch_up::<B>(event),
            InputEvent::TouchMotion { event } => self.on_touch_motion::<B>(event),
            InputEvent::TouchFrame { event } => self.on_touch_frame::<B>(event),
            InputEvent::TouchCancel { event } => self.on_touch_cancel::<B>(event),

            InputEvent::DeviceAdded { device } => {
                if device.has_capability(DeviceCapability::TabletTool) {
                    self.seat
                        .tablet_seat()
                        .add_tablet::<Self>(dh, &TabletDescriptor::from(&device));
                }
                if device.has_capability(DeviceCapability::Touch) && self.seat.get_touch().is_none() {
                    self.seat.add_touch();
                }
            }
            InputEvent::DeviceRemoved { device } => {
                if device.has_capability(DeviceCapability::TabletTool) {
                    let tablet_seat = self.seat.tablet_seat();

                    tablet_seat.remove_tablet(&TabletDescriptor::from(&device));

                    // If there are no tablets in seat we can remove all tools
                    if tablet_seat.count_tablets() == 0 {
                        tablet_seat.clear_tools();
                    }
                }
            }
            _ => {
                // other events are not handled in anvil (yet)
            }
        }
    }

    fn on_pointer_move<B: InputBackend>(&mut self, _dh: &DisplayHandle, evt: B::PointerMotionEvent) {
        let mut pointer_location = self.pointer.current_location();
        let serial = SCOUNTER.next_serial();

        let pointer = self.pointer.clone();
        let under = self.surface_under(pointer_location);

        let mut pointer_locked = false;
        let mut pointer_confined = false;
        let mut confine_region = None;
        if let Some((surface, surface_loc)) = under
            .as_ref()
            .and_then(|(target, l)| Some((target.wl_surface()?, l)))
        {
            with_pointer_constraint(&surface, &pointer, |constraint| match constraint {
                Some(constraint) if constraint.is_active() => {
                    // Constraint does not apply if not within region
                    if !constraint.region().map_or(true, |x| {
                        x.contains((pointer_location - *surface_loc).to_i32_round())
                    }) {
                        return;
                    }
                    match &*constraint {
                        PointerConstraint::Locked(_locked) => {
                            pointer_locked = true;
                        }
                        PointerConstraint::Confined(confine) => {
                            pointer_confined = true;
                            confine_region = confine.region().cloned();
                        }
                    }
                }
                _ => {}
            });
        }

        pointer.relative_motion(
            self,
            under.clone(),
            &RelativeMotionEvent {
                delta: evt.delta(),
                delta_unaccel: evt.delta_unaccel(),
                utime: evt.time(),
            },
        );

        // If pointer is locked, only emit relative motion
        if pointer_locked {
            pointer.frame(self);
            return;
        }

        pointer_location += evt.delta();

        // clamp to screen limits
        // this event is never generated by winit
        pointer_location = self.clamp_coords(pointer_location);

        let new_under = self.surface_under(pointer_location);

        // If confined, don't move pointer if it would go outside surface or region
        if pointer_confined {
            if let Some((surface, surface_loc)) = &under {
                if new_under.as_ref().and_then(|(under, _)| under.wl_surface()) != surface.wl_surface() {
                    pointer.frame(self);
                    return;
                }
                if let Some(region) = confine_region {
                    if !region.contains((pointer_location - *surface_loc).to_i32_round()) {
                        pointer.frame(self);
                        return;
                    }
                }
            }
        }

        pointer.motion(
            self,
            under,
            &MotionEvent {
                location: pointer_location,
                serial,
                time: evt.time_msec(),
            },
        );
        pointer.frame(self);

        // If pointer is now in a constraint region, activate it
        // TODO Anywhere else pointer is moved needs to do this
        if let Some((under, surface_location)) =
            new_under.and_then(|(target, loc)| Some((target.wl_surface()?.into_owned(), loc)))
        {
            with_pointer_constraint(&under, &pointer, |constraint| match constraint {
                Some(constraint) if !constraint.is_active() => {
                    let point = (pointer_location - surface_location).to_i32_round();
                    if constraint.region().map_or(true, |region| region.contains(point)) {
                        constraint.activate();
                    }
                }
                _ => {}
            });
        }
    }

    fn on_pointer_move_absolute<B: InputBackend>(
        &mut self,
        _dh: &DisplayHandle,
        evt: B::PointerMotionAbsoluteEvent,
    ) {
        let serial = SCOUNTER.next_serial();

        let max_x = self
            .space
            .outputs()
            .fold(0, |acc, o| acc + self.space.output_geometry(o).unwrap().size.w);

        let max_h_output = self
            .space
            .outputs()
            .max_by_key(|o| self.space.output_geometry(o).unwrap().size.h)
            .unwrap();

        let max_y = self.space.output_geometry(max_h_output).unwrap().size.h;

        let mut pointer_location = (evt.x_transformed(max_x), evt.y_transformed(max_y)).into();

        // clamp to screen limits
        pointer_location = self.clamp_coords(pointer_location);

        let pointer = self.pointer.clone();
        let under = self.surface_under(pointer_location);

        pointer.motion(
            self,
            under,
            &MotionEvent {
                location: pointer_location,
                serial,
                time: evt.time_msec(),
            },
        );
        pointer.frame(self);
    }

    fn on_tablet_tool_axis<B: InputBackend>(&mut self, evt: B::TabletToolAxisEvent) {
        let tablet_seat = self.seat.tablet_seat();

        if let Some(pointer_location) = self.touch_location_transformed(&evt) {
            let pointer = self.pointer.clone();
            let under = self.surface_under(pointer_location);
            let tablet = tablet_seat.get_tablet(&TabletDescriptor::from(&evt.device()));
            let tool = tablet_seat.get_tool(&evt.tool());

            pointer.motion(
                self,
                under.clone(),
                &MotionEvent {
                    location: pointer_location,
                    serial: SCOUNTER.next_serial(),
                    time: self.clock.now().as_millis(),
                },
            );

            if let (Some(tablet), Some(tool)) = (tablet, tool) {
                if evt.pressure_has_changed() {
                    tool.pressure(evt.pressure());
                }
                if evt.distance_has_changed() {
                    tool.distance(evt.distance());
                }
                if evt.tilt_has_changed() {
                    tool.tilt(evt.tilt());
                }
                if evt.slider_has_changed() {
                    tool.slider_position(evt.slider_position());
                }
                if evt.rotation_has_changed() {
                    tool.rotation(evt.rotation());
                }
                if evt.wheel_has_changed() {
                    tool.wheel(evt.wheel_delta(), evt.wheel_delta_discrete());
                }

                tool.motion(
                    pointer_location,
                    under.and_then(|(f, loc)| f.wl_surface().map(|s| (s.into_owned(), loc))),
                    &tablet,
                    SCOUNTER.next_serial(),
                    evt.time_msec(),
                );
            }

            pointer.frame(self);
        }
    }

    fn on_tablet_tool_proximity<B: InputBackend>(
        &mut self,
        dh: &DisplayHandle,
        evt: B::TabletToolProximityEvent,
    ) {
        let tablet_seat = self.seat.tablet_seat();

        if let Some(pointer_location) = self.touch_location_transformed(&evt) {
            let tool = evt.tool();
            tablet_seat.add_tool::<Self>(self, dh, &tool);

            let pointer = self.pointer.clone();
            let under = self.surface_under(pointer_location);
            let tablet = tablet_seat.get_tablet(&TabletDescriptor::from(&evt.device()));
            let tool = tablet_seat.get_tool(&tool);

            pointer.motion(
                self,
                under.clone(),
                &MotionEvent {
                    location: pointer_location,
                    serial: SCOUNTER.next_serial(),
                    time: evt.time_msec(),
                },
            );
            pointer.frame(self);

            if let (Some(under), Some(tablet), Some(tool)) = (
                under.and_then(|(f, loc)| f.wl_surface().map(|s| (s.into_owned(), loc))),
                tablet,
                tool,
            ) {
                match evt.state() {
                    ProximityState::In => tool.proximity_in(
                        pointer_location,
                        under,
                        &tablet,
                        SCOUNTER.next_serial(),
                        evt.time_msec(),
                    ),
                    ProximityState::Out => tool.proximity_out(evt.time_msec()),
                }
            }
        }
    }

    fn on_tablet_tool_tip<B: InputBackend>(&mut self, evt: B::TabletToolTipEvent) {
        let tool = self.seat.tablet_seat().get_tool(&evt.tool());

        if let Some(tool) = tool {
            match evt.tip_state() {
                TabletToolTipState::Down => {
                    let serial = SCOUNTER.next_serial();
                    tool.tip_down(serial, evt.time_msec());

                    // change the keyboard focus
                    self.update_keyboard_focus(self.pointer.current_location(), serial);
                }
                TabletToolTipState::Up => {
                    tool.tip_up(evt.time_msec());
                }
            }
        }
    }

    fn on_tablet_button<B: InputBackend>(&mut self, evt: B::TabletToolButtonEvent) {
        let tool = self.seat.tablet_seat().get_tool(&evt.tool());

        if let Some(tool) = tool {
            tool.button(
                evt.button(),
                evt.button_state(),
                SCOUNTER.next_serial(),
                evt.time_msec(),
            );
        }
    }

    fn on_gesture_swipe_begin<B: InputBackend>(&mut self, evt: B::GestureSwipeBeginEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_swipe_begin(
            self,
            &GestureSwipeBeginEvent {
                serial,
                time: evt.time_msec(),
                fingers: evt.fingers(),
            },
        );
    }

    fn on_gesture_swipe_update<B: InputBackend>(&mut self, evt: B::GestureSwipeUpdateEvent) {
        let pointer = self.pointer.clone();
        pointer.gesture_swipe_update(
            self,
            &GestureSwipeUpdateEvent {
                time: evt.time_msec(),
                delta: evt.delta(),
            },
        );
    }

    fn on_gesture_swipe_end<B: InputBackend>(&mut self, evt: B::GestureSwipeEndEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_swipe_end(
            self,
            &GestureSwipeEndEvent {
                serial,
                time: evt.time_msec(),
                cancelled: evt.cancelled(),
            },
        );
    }

    fn on_gesture_pinch_begin<B: InputBackend>(&mut self, evt: B::GesturePinchBeginEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_pinch_begin(
            self,
            &GesturePinchBeginEvent {
                serial,
                time: evt.time_msec(),
                fingers: evt.fingers(),
            },
        );
    }

    fn on_gesture_pinch_update<B: InputBackend>(&mut self, evt: B::GesturePinchUpdateEvent) {
        let pointer = self.pointer.clone();
        pointer.gesture_pinch_update(
            self,
            &GesturePinchUpdateEvent {
                time: evt.time_msec(),
                delta: evt.delta(),
                scale: evt.scale(),
                rotation: evt.rotation(),
            },
        );
    }

    fn on_gesture_pinch_end<B: InputBackend>(&mut self, evt: B::GesturePinchEndEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_pinch_end(
            self,
            &GesturePinchEndEvent {
                serial,
                time: evt.time_msec(),
                cancelled: evt.cancelled(),
            },
        );
    }

    fn on_gesture_hold_begin<B: InputBackend>(&mut self, evt: B::GestureHoldBeginEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_hold_begin(
            self,
            &GestureHoldBeginEvent {
                serial,
                time: evt.time_msec(),
                fingers: evt.fingers(),
            },
        );
    }

    fn on_gesture_hold_end<B: InputBackend>(&mut self, evt: B::GestureHoldEndEvent) {
        let serial = SCOUNTER.next_serial();
        let pointer = self.pointer.clone();
        pointer.gesture_hold_end(
            self,
            &GestureHoldEndEvent {
                serial,
                time: evt.time_msec(),
                cancelled: evt.cancelled(),
            },
        );
    }

    fn touch_location_transformed<B: InputBackend, E: AbsolutePositionEvent<B>>(
        &self,
        evt: &E,
    ) -> Option<Point<f64, Logical>> {
        let output = self
            .space
            .outputs()
            .find(|output| output.name().starts_with("eDP"))
            .or_else(|| self.space.outputs().next());

        let output = output?;
        let output_geometry = self.space.output_geometry(output)?;

        let transform = output.current_transform();
        let size = transform.invert().transform_size(output_geometry.size);
        Some(
            transform.transform_point_in(evt.position_transformed(size), &size.to_f64())
                + output_geometry.loc.to_f64(),
        )
    }

    fn on_touch_down<B: InputBackend>(&mut self, evt: B::TouchDownEvent) {
        let Some(handle) = self.seat.get_touch() else {
            return;
        };

        let Some(touch_location) = self.touch_location_transformed(&evt) else {
            return;
        };

        let serial = SCOUNTER.next_serial();
        self.update_keyboard_focus(touch_location, serial);

        let under = self.surface_under(touch_location);
        handle.down(
            self,
            under,
            &DownEvent {
                slot: evt.slot(),
                location: touch_location,
                serial,
                time: evt.time_msec(),
            },
        );
    }
    fn on_touch_up<B: InputBackend>(&mut self, evt: B::TouchUpEvent) {
        let Some(handle) = self.seat.get_touch() else {
            return;
        };
        let serial = SCOUNTER.next_serial();
        handle.up(
            self,
            &UpEvent {
                slot: evt.slot(),
                serial,
                time: evt.time_msec(),
            },
        )
    }
    fn on_touch_motion<B: InputBackend>(&mut self, evt: B::TouchMotionEvent) {
        let Some(handle) = self.seat.get_touch() else {
            return;
        };
        let Some(touch_location) = self.touch_location_transformed(&evt) else {
            return;
        };

        let under = self.surface_under(touch_location);
        handle.motion(
            self,
            under,
            &smithay::input::touch::MotionEvent {
                slot: evt.slot(),
                location: touch_location,
                time: evt.time_msec(),
            },
        );
    }
    fn on_touch_frame<B: InputBackend>(&mut self, _evt: B::TouchFrameEvent) {
        let Some(handle) = self.seat.get_touch() else {
            return;
        };
        handle.frame(self);
    }
    fn on_touch_cancel<B: InputBackend>(&mut self, _evt: B::TouchCancelEvent) {
        let Some(handle) = self.seat.get_touch() else {
            return;
        };
        handle.cancel(self);
    }

    fn clamp_coords(&self, pos: Point<f64, Logical>) -> Point<f64, Logical> {
        if self.space.outputs().next().is_none() {
            return pos;
        }

        let (pos_x, pos_y) = pos.into();
        let max_x = self
            .space
            .outputs()
            .fold(0, |acc, o| acc + self.space.output_geometry(o).unwrap().size.w);
        let clamped_x = pos_x.clamp(0.0, max_x as f64);
        let max_y = self
            .space
            .outputs()
            .find(|o| {
                let geo = self.space.output_geometry(o).unwrap();
                geo.contains((clamped_x as i32, 0))
            })
            .map(|o| self.space.output_geometry(o).unwrap().size.h);

        if let Some(max_y) = max_y {
            let clamped_y = pos_y.clamp(0.0, max_y as f64);
            (clamped_x, clamped_y).into()
        } else {
            (clamped_x, pos_y).into()
        }
    }
}

/// What a key press asks the compositor to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// Quit the compositor (only with development keys enabled).
    Quit,
    /// Switch to another virtual terminal.
    VtSwitch(i32),
    /// Open or close the launcher.
    ToggleLauncher,
    /// Show the power dialog: shut down, restart, sleep, sign out.
    PowerDialog,
    /// Open the window switcher, or move its selection.
    Switcher { reverse: bool },
    /// Close the window switcher without switching.
    SwitcherCancel,
    /// Ask the active window to close.
    CloseWindow,
    /// Maximize the active window, or restore it when it is maximized.
    ToggleMaximize,
    /// Snap the active window to half of the screen.
    Snap(Tiling),
    /// Return the active window to its floating size and position.
    Restore,
    /// Show the shortcut sheet, or close it.
    ShortcutSheet,
    /// Start Settings.
    OpenSettings,
    /// Show the control centre, or close it.
    ControlCenter,
    /// Start a terminal.
    OpenTerminal,
    /// Run one of the user's own shortcuts, by its place in the settings.
    Custom(u32),
    /// Switch to the keyboard's next layout.
    NextLayout,
    /// Open or close the workspace overview (the shell shows it).
    Overview,
    /// Show the next (1) or previous (-1) workspace.
    StepWorkspace(i32),
    /// Show the snap layouts for the active window.
    SnapLayouts,
    /// Open the capture tool (the shell shows it).
    Screenshot,
    /// Lock the session.
    Lock,
    /// Consume the key and do nothing.
    None,
}

impl KeyAction {
    /// Whether the shortcut still applies while a shell surface such as the
    /// launcher holds the keyboard. Shortcuts that act on the active window do
    /// not: the window is behind the shell surface, and the keys belong to
    /// what the user is typing into.
    pub fn allowed_while_locked(self) -> bool {
        matches!(
            self,
            KeyAction::PowerDialog | KeyAction::VtSwitch(_) | KeyAction::Quit | KeyAction::Lock
        )
    }

    pub fn allowed_over_shell_surface(self) -> bool {
        !matches!(
            self,
            KeyAction::CloseWindow | KeyAction::ToggleMaximize | KeyAction::Snap(_) | KeyAction::Restore
        )
    }
}

/// `AMITY_COMP_DEV_KEYS` enables shortcuts that only make sense while
/// developing the compositor, such as quitting it from the keyboard.
fn dev_keys_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("AMITY_COMP_DEV_KEYS").is_some())
}

/// Maps a key press to a compositor shortcut. `keysym` is the symbol on the
/// current layout; `latin` is the Latin letter on the same key, so that letter
/// shortcuts keep working on layouts without Latin letters.
///
/// A few keys are the system's whatever the settings say: the virtual terminals, the
/// power key, and the window switcher, which also takes Shift and works for as long as
/// Alt is held. The others are the shortcuts of the design's shortcut sheet that the
/// system has so far, with the keys the user's settings give them (`bindings`).
pub fn process_keyboard_shortcut(
    modifiers: ModifiersState,
    keysym: Keysym,
    latin: Keysym,
    dev_keys: bool,
    bindings: &Bindings,
) -> Option<KeyAction> {
    let ModifiersState {
        ctrl,
        alt,
        shift,
        logo,
        ..
    } = modifiers;

    if (xkb::KEY_XF86Switch_VT_1..=xkb::KEY_XF86Switch_VT_12).contains(&keysym.raw()) {
        // Ctrl+Alt+F1…F12
        return Some(KeyAction::VtSwitch(
            (keysym.raw() - xkb::KEY_XF86Switch_VT_1 + 1) as i32,
        ));
    }
    if dev_keys && ctrl && alt && keysym == Keysym::BackSpace {
        return Some(KeyAction::Quit);
    }
    if keysym == Keysym::XF86_PowerOff {
        return Some(KeyAction::PowerDialog);
    }

    let tab = keysym == Keysym::Tab || keysym == Keysym::ISO_Left_Tab;
    if alt && !ctrl && !logo && tab {
        // Alt+Tab, Alt+Shift+Tab
        return Some(KeyAction::Switcher { reverse: shift });
    }
    bindings.action(&modifiers, latin, keysym)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, alt: bool, shift: bool, logo: bool) -> ModifiersState {
        ModifiersState {
            ctrl,
            alt,
            shift,
            logo,
            ..ModifiersState::default()
        }
    }

    /// A key press with the shortcuts' own keys, as on a system without changed settings.
    fn shortcut(modifiers: ModifiersState, keysym: Keysym) -> Option<KeyAction> {
        process_keyboard_shortcut(modifiers, keysym, keysym, false, &Bindings::default())
    }

    #[test]
    fn window_shortcuts_from_the_design_sheet() {
        let alt = mods(false, true, false, false);
        let alt_shift = mods(false, true, true, false);
        let logo = mods(false, false, false, true);
        let ctrl = mods(true, false, false, false);
        assert_eq!(
            shortcut(alt, Keysym::Tab),
            Some(KeyAction::Switcher { reverse: false })
        );
        assert_eq!(
            shortcut(alt_shift, Keysym::ISO_Left_Tab),
            Some(KeyAction::Switcher { reverse: true })
        );
        assert_eq!(shortcut(logo, Keysym::space), Some(KeyAction::ToggleLauncher));
        assert_eq!(
            shortcut(mods(true, true, false, false), Keysym::Delete),
            Some(KeyAction::PowerDialog)
        );
        assert_eq!(
            shortcut(mods(false, false, false, false), Keysym::XF86_PowerOff),
            Some(KeyAction::PowerDialog)
        );
        assert_eq!(shortcut(ctrl, Keysym::Delete), None);
        assert_eq!(shortcut(logo, Keysym::Up), Some(KeyAction::ToggleMaximize));
        // The workspace overview, the workspaces and the snap layouts (screenshot 10).
        assert_eq!(shortcut(logo, Keysym::Tab), Some(KeyAction::Overview));
        assert_eq!(shortcut(logo, Keysym::z), Some(KeyAction::SnapLayouts));
        assert_eq!(
            shortcut(mods(true, false, false, true), Keysym::Right),
            Some(KeyAction::StepWorkspace(1))
        );
        assert_eq!(shortcut(logo, Keysym::Down), Some(KeyAction::Restore));
        assert_eq!(shortcut(logo, Keysym::Left), Some(KeyAction::Snap(Tiling::Left)));
        assert_eq!(
            shortcut(logo, Keysym::Right),
            Some(KeyAction::Snap(Tiling::Right))
        );
        assert_eq!(shortcut(ctrl, Keysym::q), Some(KeyAction::CloseWindow));
        assert_eq!(shortcut(ctrl, Keysym::Q), Some(KeyAction::CloseWindow));
    }

    #[test]
    fn keys_that_belong_to_applications_pass_through() {
        let none = mods(false, false, false, false);
        let ctrl = mods(true, false, false, false);
        let ctrl_shift = mods(true, false, true, false);
        let logo_ctrl = mods(true, false, false, true);
        let logo_shift = mods(false, false, true, true);
        // Plain keys and in-application chords.
        assert_eq!(shortcut(none, Keysym::Tab), None);
        assert_eq!(shortcut(none, Keysym::space), None);
        assert_eq!(shortcut(none, Keysym::q), None);
        assert_eq!(shortcut(ctrl, Keysym::Tab), None);
        assert_eq!(shortcut(ctrl, Keysym::space), None);
        assert_eq!(shortcut(ctrl_shift, Keysym::Q), None);
        // The sheet's chords for workspaces show them; they are not window shortcuts.
        assert_eq!(
            shortcut(logo_ctrl, Keysym::Left),
            Some(KeyAction::StepWorkspace(-1))
        );
        assert_eq!(shortcut(logo_shift, Keysym::Left), None);
        assert_eq!(shortcut(logo_ctrl, Keysym::space), None);
        // Super+Shift+Space is the keyboard's: it switches the layout.
        assert_eq!(shortcut(logo_shift, Keysym::space), Some(KeyAction::NextLayout));
    }

    #[test]
    fn window_shortcuts_do_not_apply_while_the_launcher_has_the_keyboard() {
        for action in [
            KeyAction::CloseWindow,
            KeyAction::ToggleMaximize,
            KeyAction::Restore,
            KeyAction::Snap(Tiling::Left),
            KeyAction::Snap(Tiling::Right),
        ] {
            assert!(!action.allowed_over_shell_surface(), "{action:?}");
        }
        for action in [
            KeyAction::ToggleLauncher,
            KeyAction::ShortcutSheet,
            KeyAction::OpenSettings,
            KeyAction::OpenTerminal,
            KeyAction::Custom(0),
            KeyAction::NextLayout,
            KeyAction::Switcher { reverse: false },
            KeyAction::SwitcherCancel,
            KeyAction::VtSwitch(2),
            KeyAction::Quit,
        ] {
            assert!(action.allowed_over_shell_surface(), "{action:?}");
        }
    }

    #[test]
    fn close_works_on_a_layout_without_latin_letters() {
        let ctrl = mods(true, false, false, false);
        // Cyrillic "й" is on the Q key.
        let action = process_keyboard_shortcut(
            ctrl,
            Keysym::Cyrillic_shorti,
            Keysym::q,
            false,
            &Bindings::default(),
        );
        assert_eq!(action, Some(KeyAction::CloseWindow));
    }

    #[test]
    fn virtual_terminal_keys_and_development_keys() {
        let none = mods(false, false, false, false);
        let ctrl_alt = mods(true, true, false, false);
        assert_eq!(
            shortcut(none, Keysym::from(xkb::KEY_XF86Switch_VT_3)),
            Some(KeyAction::VtSwitch(3))
        );
        assert_eq!(shortcut(ctrl_alt, Keysym::BackSpace), None);
        assert_eq!(
            process_keyboard_shortcut(
                ctrl_alt,
                Keysym::BackSpace,
                Keysym::BackSpace,
                true,
                &Bindings::default()
            ),
            Some(KeyAction::Quit)
        );
    }

    #[test]
    fn the_power_key_and_the_switcher_keep_their_keys_whatever_the_settings_say() {
        use amity_config::shortcuts::{Action, Chord, Shortcuts};

        let mut changed = Shortcuts::default();
        changed.set(Action::PowerDialog, Chord::parse("super+ctrl+p").unwrap());
        changed.set(Action::AskAmity, Chord::parse("alt+Tab").unwrap());
        let bindings = Bindings::of(&changed);
        let press =
            |modifiers, keysym| process_keyboard_shortcut(modifiers, keysym, keysym, false, &bindings);
        assert_eq!(
            press(mods(false, false, false, false), Keysym::XF86_PowerOff),
            Some(KeyAction::PowerDialog)
        );
        // Ctrl+Alt+Delete is a shortcut like the others: it went with the change.
        assert_eq!(press(mods(true, true, false, false), Keysym::Delete), None);
        assert_eq!(
            press(mods(true, false, false, true), Keysym::p),
            Some(KeyAction::PowerDialog)
        );
        // Alt+Tab is the switcher's, even when something else was given the same keys.
        assert_eq!(
            press(mods(false, true, false, false), Keysym::Tab),
            Some(KeyAction::Switcher { reverse: false })
        );
    }
}
