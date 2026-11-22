//! The locked session (design screenshot 05). The compositor holds the lock: while it is
//! locked, no window is drawn or gets input, and of the shell's surfaces only the lock
//! screen and the few it opens over itself (the Wi-Fi picker, the power dialog) are drawn
//! and get input; the wallpaper stays. The shell draws the lock screen and checks the
//! password; it asks the compositor to unlock. A shell that crashes or restarts while the
//! session is locked does not unlock it: the new shell is told at once that it is locked.

use smithay::{
    desktop::{LayerMap, LayerSurface},
    utils::{Logical, Point},
    wayland::shell::wlr_layer::Layer,
};
use tracing::info;

use crate::state::{AmityState, Backend};

/// The shell's surfaces that may be drawn and get input while the session is locked.
pub const ALLOWED: [&str; 3] = ["amity-lock", "amity-wifi", "amity-power"];

/// Whether a shell surface may be drawn and get input while the session is locked.
pub fn allowed(surface: &LayerSurface) -> bool {
    ALLOWED.contains(&surface.namespace())
}

/// The allowed shell surface at `point` (logical, on the output), the overlay layer first.
pub fn allowed_layer_under(map: &LayerMap, point: Point<f64, Logical>) -> Option<LayerSurface> {
    [Layer::Overlay, Layer::Top].into_iter().find_map(|layer| {
        map.layers_on(layer)
            .rev()
            .filter(|surface| allowed(surface))
            .find(|surface| {
                map.layer_geometry(surface)
                    .is_some_and(|geometry| geometry.to_f64().contains(point))
            })
            .cloned()
    })
}

impl<B: Backend> AmityState<B> {
    /// Locks the session: nothing but the lock screen gets input from now on.
    pub fn lock_session(&mut self) {
        if !self.locked {
            info!("the session is locked");
        }
        self.locked = true;
        self.switcher_cancel();
        self.overview.clear();
        // The keyboard and the pointer leave the windows at once.
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, None, smithay::utils::SERIAL_COUNTER.next_serial());
        self.shell_send(&amity_ipc::CompositorMessage::Locked);
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
    }

    /// Unlocks the session (the shell checked the password): the windows come back, the
    /// one that had the keyboard gets it again.
    pub fn unlock_session(&mut self) {
        if !self.locked {
            return;
        }
        info!("the session is unlocked");
        self.locked = false;
        self.restore_window_focus();
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            self.backend_data.reset_buffers(&output);
        }
    }
}
