//! The settings every component reads: accent, glass opacity, reduced motion.
//!
//! They are process-wide, because they are the user's choice for the whole desktop
//! (Settings > Appearance). An application sets them at start and when the settings
//! change; components read them when they draw.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use iced::Color;

use crate::tokens::{self, line, surface, tint, Accent};

static ACCENT: AtomicU8 = AtomicU8::new(0);
static GLASS_OPACITY: AtomicU8 = AtomicU8::new(surface::GLASS_OPACITY);
static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

pub fn set_accent(accent: Accent) {
    let index = Accent::ALL
        .iter()
        .position(|candidate| *candidate == accent)
        .unwrap_or(0);
    ACCENT.store(index as u8, Ordering::Relaxed);
}

pub fn accent() -> Accent {
    Accent::ALL[usize::from(ACCENT.load(Ordering::Relaxed)) % Accent::ALL.len()]
}

/// Sets the opacity of glass in percent (clamped to 40 to 100).
pub fn set_glass_opacity(percent: u8) {
    GLASS_OPACITY.store(percent.clamp(40, 100), Ordering::Relaxed);
}

pub fn glass_opacity() -> u8 {
    GLASS_OPACITY.load(Ordering::Relaxed)
}

pub fn set_reduced_motion(reduced: bool) {
    REDUCED_MOTION.store(reduced, Ordering::Relaxed);
}

pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

/// Converts a token colour to an iced colour.
pub fn color(token: tokens::Color) -> Color {
    Color::from_rgba8(token.r, token.g, token.b, f32::from(token.a) / 255.0)
}

/// A token colour at `percent` opacity.
pub fn tinted(token: tokens::Color, percent: u8) -> Color {
    color(token.at(percent))
}

pub fn ground() -> Color {
    color(surface::GROUND)
}
pub fn sunken() -> Color {
    color(surface::SUNKEN)
}
pub fn surface() -> Color {
    color(surface::SURFACE)
}
pub fn raised() -> Color {
    color(surface::RAISED)
}
/// The fill of translucent shell surfaces at the user's opacity.
pub fn glass() -> Color {
    tinted(surface::GLASS_TINT, glass_opacity())
}

pub fn text() -> Color {
    color(tokens::text::TEXT)
}
pub fn body() -> Color {
    color(tokens::text::BODY)
}
pub fn muted() -> Color {
    color(tokens::text::MUTED)
}

/// The words of an empty field.
pub fn placeholder() -> Color {
    color(tokens::text::PLACEHOLDER)
}

pub fn accent_color() -> Color {
    color(accent().color())
}
pub fn accent_action() -> Color {
    color(accent().action())
}
pub fn on_accent() -> Color {
    color(accent().on_action())
}
pub fn accent_soft() -> Color {
    color(accent().soft())
}
pub fn accent_mid() -> Color {
    color(accent().mid())
}

pub fn success() -> Color {
    color(tokens::state::SUCCESS)
}
/// Text in the success colour.
pub fn success_text() -> Color {
    color(tokens::state::SUCCESS_TEXT)
}
pub fn warning() -> Color {
    color(tokens::state::WARNING)
}
pub fn danger() -> Color {
    color(tokens::state::DANGER)
}

pub fn hairline() -> Color {
    color(line::HAIRLINE)
}
pub fn separator() -> Color {
    color(line::SEPARATOR)
}
pub fn control_border() -> Color {
    color(line::CONTROL_BORDER)
}
pub fn field_fill() -> Color {
    color(line::FIELD_FILL)
}
pub fn hover_fill() -> Color {
    color(line::HOVER_FILL)
}
pub fn pressed_fill() -> Color {
    color(line::PRESSED_FILL)
}
pub fn track() -> Color {
    color(line::TRACK)
}

/// Selected sidebar row, selected list row.
pub fn selection() -> Color {
    tinted(accent().color(), tint::SELECTION)
}
/// Active segment, highlighted menu row, tags.
pub fn selection_strong() -> Color {
    tinted(accent().color(), tint::SELECTION_STRONG)
}
pub fn accent_card_fill() -> Color {
    tinted(accent().color(), tint::CARD_FILL)
}
/// The border of a card through which Amity speaks: the soft accent at 26 %
/// (measured on screenshots 23 and 38).
pub fn accent_card_border() -> Color {
    tinted(accent().soft(), tint::CARD_BORDER)
}
pub fn focus_halo() -> Color {
    tinted(accent().color(), tint::FOCUS_HALO)
}

/// `top` drawn over `bottom`, both possibly translucent, blended in sRGB space.
///
/// The renderer blends a translucent border with what is behind the element. The design
/// references blend it with the element's own fill, so components pass their border
/// through this with their fill.
pub fn over(top: Color, bottom: Color) -> Color {
    let alpha = top.a + bottom.a * (1.0 - top.a);
    if alpha <= f32::EPSILON {
        return Color::TRANSPARENT;
    }
    let mix = |t: f32, b: f32| (t * top.a + b * bottom.a * (1.0 - top.a)) / alpha;
    Color {
        r: mix(top.r, bottom.r),
        g: mix(top.g, bottom.g),
        b: mix(top.b, bottom.b),
        a: alpha,
    }
}

/// A colour made lighter (positive) or darker (negative) by `amount` (0 to 1) of the way
/// to white or black.
pub fn shade(base: Color, amount: f32) -> Color {
    let target = if amount >= 0.0 { 1.0 } else { 0.0 };
    let t = amount.abs().min(1.0);
    Color {
        r: base.r + (target - base.r) * t,
        g: base.g + (target - base.g) * t,
        b: base.b + (target - base.b) * t,
        a: base.a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_opacity_is_clamped() {
        set_glass_opacity(5);
        assert_eq!(glass_opacity(), 40);
        set_glass_opacity(surface::GLASS_OPACITY);
        assert_eq!(glass_opacity(), 74);
    }

    #[test]
    fn over_matches_the_measured_card_border() {
        // Hairline over a raised card: #252440 in screenshot 07.
        let edge = over(hairline(), raised()).into_rgba8();
        assert!((i16::from(edge[0]) - 0x25).abs() <= 2 && (i16::from(edge[2]) - 0x40).abs() <= 2);
        assert_eq!(edge[3], 255);
        // Over nothing, a colour is itself.
        assert_eq!(
            over(hairline(), Color::TRANSPARENT).into_rgba8(),
            hairline().into_rgba8()
        );
    }

    #[test]
    fn shade_moves_towards_white_or_black() {
        let grey = Color::from_rgb(0.5, 0.5, 0.5);
        assert!(shade(grey, 0.1).r > grey.r);
        assert!(shade(grey, -0.1).r < grey.r);
        assert_eq!(shade(grey, 0.0), grey);
    }
}
