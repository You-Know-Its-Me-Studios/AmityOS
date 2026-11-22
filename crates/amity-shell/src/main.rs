//! The AmityOS shell: the desktop, the taskbar, notifications, the launcher and the
//! window switcher. It is a Wayland client of `amity-comp`, which starts it, gives it a
//! privileged connection for its layer-shell surfaces, and tells it about windows over a
//! private channel.
//!
//! Behaviour reference: docs/specs/shell-behaviour.md. Look: docs/design/system.md.

mod app;
mod calendar;
mod capture;
mod channel;
mod chooser;
mod crash;
mod debug;
mod desktop;
mod install;
mod logic;
mod machine;
mod model;
mod notifications;
mod overview;
mod recent;
mod status;
mod surface;
mod updates;

use std::borrow::Cow;

use amity_ui::tokens::typography;
use iced::{Pixels, Theme};
use iced_layershell::{
    build_pattern::daemon,
    reexport::{Anchor, KeyboardInteractivity, Layer},
    settings::{LayerShellSettings, Settings, StartMode},
};

use app::Shell;

pub fn main() -> Result<(), iced_layershell::Error> {
    // Before anything starts a thread: this reads and changes the environment.
    let connected = channel::init();
    if !connected {
        eprintln!("amity-shell: no compositor channel (AMITY_SHELL_FD); running unconnected");
    }

    daemon(
        move || Shell::boot(connected),
        Shell::namespace,
        Shell::update_and_report,
        Shell::view,
    )
    .subscription(Shell::subscription)
    .style(Shell::style)
    .theme(Theme::Dark)
    .settings(Settings {
        // The surfaces opened at start are the desktop background, one per
        // output; the taskbar and the overlays are opened by the shell itself.
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Background,
            exclusive_zone: -1,
            // Anchored to all four edges: 0 lets the compositor choose the size.
            size: Some((0, 0)),
            margin: (0, 0, 0, 0),
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::AllScreens,
            events_transparent: false,
        },
        fonts: amity_ui::FONTS.iter().map(|font| Cow::Borrowed(*font)).collect(),
        default_font: surface::taskbar::default_font(),
        default_text_size: Pixels(typography::BODY.size),
        antialiasing: true,
        ..Settings::default()
    })
    .run()
}
