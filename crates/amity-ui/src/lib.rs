//! AmityOS design tokens and shared interface components.
//!
//! The design system is documented in `docs/design/system.md`. [`tokens`] has no
//! dependencies. The rest needs the `iced` feature and is what the shell and every
//! Amity application are built from, so that one change here changes them all.

pub mod tokens;

#[cfg(feature = "iced")]
pub mod controls;
#[cfg(feature = "iced")]
pub mod dashed;
#[cfg(feature = "iced")]
pub mod icon;
#[cfg(feature = "iced")]
pub mod popover;
#[cfg(feature = "iced")]
pub mod pressable;
#[cfg(feature = "iced")]
pub mod rows;
#[cfg(feature = "iced")]
pub mod scroll;
#[cfg(feature = "iced")]
pub mod shadow;
#[cfg(feature = "iced")]
pub mod slider;
#[cfg(feature = "iced")]
pub mod surfaces;
#[cfg(feature = "iced")]
pub mod text;
#[cfg(feature = "iced")]
pub mod theme;
#[cfg(feature = "iced")]
pub mod window;

#[cfg(feature = "iced")]
pub use icon::Icon;
#[cfg(feature = "iced")]
pub use pressable::{pressable, Appearance, Pressable, Status};

/// The fonts an application has to load at start: pass each to iced's `font()`.
/// Inter and JetBrains Mono come from the system (`fonts-inter`, `fonts-jetbrains-mono`).
#[cfg(feature = "iced")]
pub const FONTS: [&[u8]; 1] = [include_bytes!("../assets/fonts/SpaceGrotesk-Variable.ttf")];
