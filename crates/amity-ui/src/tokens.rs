//! Design tokens, dark theme v1.
//!
//! The values and where each was measured are in `docs/design/system.md`. This module has
//! no dependencies, so the compositor can use it too.

/// An sRGB colour with straight (non-premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color::rgb(0xFFFFFF);
    pub const BLACK: Color = Color::rgb(0x000000);
    pub const TRANSPARENT: Color = Color::rgb(0x000000).with_alpha(0);

    pub const fn rgb(hex: u32) -> Self {
        Self {
            r: (hex >> 16) as u8,
            g: (hex >> 8) as u8,
            b: hex as u8,
            a: 255,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// The same colour at `percent` opacity (0 to 100).
    pub const fn at(self, percent: u8) -> Self {
        Self {
            a: ((percent as u32 * 255 + 50) / 100) as u8,
            ..self
        }
    }

    /// This colour drawn over an opaque background, blended in sRGB space as the design
    /// references were composed.
    pub fn over(self, background: Color) -> Color {
        let alpha = u32::from(self.a);
        let mix = |top: u8, bottom: u8| {
            ((u32::from(top) * alpha + u32::from(bottom) * (255 - alpha) + 127) / 255) as u8
        };
        Color {
            r: mix(self.r, background.r),
            g: mix(self.g, background.g),
            b: mix(self.b, background.b),
            a: 255,
        }
    }

    /// WCAG 2.x relative luminance of the opaque colour.
    pub fn luminance(self) -> f64 {
        fn channel(value: u8) -> f64 {
            let c = f64::from(value) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }
}

/// WCAG 2.x contrast ratio between two opaque colours (1.0 to 21.0).
pub fn contrast_ratio(a: Color, b: Color) -> f64 {
    let (x, y) = (a.luminance(), b.luminance());
    let (light, dark) = if x >= y { (x, y) } else { (y, x) };
    (light + 0.05) / (dark + 0.05)
}

/// Surfaces, from back to front.
pub mod surface {
    use super::Color;
    /// Darkest layer: terminal and code backgrounds, the boot screen.
    pub const GROUND: Color = Color::rgb(0x07071A);
    /// Sidebars and tab rows.
    pub const SUNKEN: Color = Color::rgb(0x0B0A1C);
    /// Window content, dialogs.
    pub const SURFACE: Color = Color::rgb(0x0E0D22);
    /// Title bars, cards, status bars.
    pub const RAISED: Color = Color::rgb(0x131230);
    /// The tint of translucent shell surfaces. Its opacity is [`GLASS_OPACITY`] by
    /// default and a user setting; the compositor blurs what is behind it.
    pub const GLASS_TINT: Color = Color::rgb(0x0E0C22);
    /// Default opacity of glass, in percent.
    pub const GLASS_OPACITY: u8 = 74;
    /// Opacity of glass where the compositor cannot blur, in percent.
    pub const GLASS_OPACITY_UNBLURRED: u8 = 92;
    /// Glass at its default opacity.
    pub const GLASS: Color = GLASS_TINT.at(GLASS_OPACITY);
}

/// Text colours.
pub mod text {
    use super::Color;
    pub const TEXT: Color = Color::rgb(0xF4F2FF);
    pub const BODY: Color = Color::rgb(0xC9C6E4);
    pub const MUTED: Color = Color::rgb(0xA9A6C8);
    /// The words a field shows while it is empty. The design's `#757575` is 3.7:1 on the
    /// fields' fills; this is the nearest grey that meets WCAG AA (gap 4.10).
    pub const PLACEHOLDER: Color = Color::rgb(0x868686);
    /// On a filled accent button.
    pub const ON_ACCENT: Color = Color::rgb(0xFFFFFF);
}

/// The fixed colours of the brand. The accent a user picked is [`Accent`].
pub mod accent {
    use super::Color;
    pub const VIOLET: Color = Color::rgb(0x8B5CF6);
    pub const VIOLET_SOFT: Color = Color::rgb(0xC4B5FD);
    pub const VIOLET_MID: Color = Color::rgb(0xA78BFA);
    pub const VIOLET_DEEP: Color = Color::rgb(0x4C1D95);
    pub const BLUE: Color = Color::rgb(0x60A5FA);
    pub const ORCHID: Color = Color::rgb(0xF0ABFC);
}

/// The accent choices of Settings > Appearance (screenshot 28).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Accent {
    #[default]
    Violet,
    Blue,
    Cyan,
    Magenta,
}

impl Accent {
    pub const ALL: [Accent; 4] = [Accent::Violet, Accent::Blue, Accent::Cyan, Accent::Magenta];

    /// The accent as shown on switches, sliders, borders and indicators.
    pub const fn color(self) -> Color {
        match self {
            Accent::Violet => accent::VIOLET,
            Accent::Blue => Color::rgb(0x3B82F6),
            Accent::Cyan => Color::rgb(0x06B6D4),
            Accent::Magenta => Color::rgb(0xD946EF),
        }
    }

    /// The fill of a button that carries text. For violet this is one step darker than
    /// [`Accent::color`], because white on `#8B5CF6` is 4.23:1 and WCAG AA asks for 4.5:1.
    pub const fn action(self) -> Color {
        match self {
            Accent::Violet => Color::rgb(0x8456F5),
            other => other.color(),
        }
    }

    /// The text colour on [`Accent::action`].
    pub const fn on_action(self) -> Color {
        match self {
            Accent::Violet => text::ON_ACCENT,
            _ => surface::GROUND,
        }
    }

    /// The lighter companion: links, focus rings, emphasised text.
    pub const fn soft(self) -> Color {
        match self {
            Accent::Violet => accent::VIOLET_SOFT,
            Accent::Blue => Color::rgb(0xBFDBFE),
            Accent::Cyan => Color::rgb(0xA5F3FC),
            Accent::Magenta => Color::rgb(0xF5D0FE),
        }
    }

    /// Between the accent and its soft companion: indicators, selected outlines.
    pub const fn mid(self) -> Color {
        match self {
            Accent::Violet => accent::VIOLET_MID,
            Accent::Blue => Color::rgb(0x60A5FA),
            Accent::Cyan => Color::rgb(0x22D3EE),
            Accent::Magenta => Color::rgb(0xE879F9),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Accent::Violet => "violet",
            Accent::Blue => "blue",
            Accent::Cyan => "cyan",
            Accent::Magenta => "magenta",
        }
    }

    pub fn from_name(name: &str) -> Option<Accent> {
        Accent::ALL.into_iter().find(|accent| accent.name() == name)
    }
}

/// State colours.
pub mod state {
    use super::Color;
    pub const SUCCESS: Color = Color::rgb(0x4ADE80);
    /// Text in the success colour ("Connected"): lighter than the dot beside it.
    pub const SUCCESS_TEXT: Color = Color::rgb(0x86EFAC);
    pub const WORKING: Color = Color::rgb(0xA78BFA);
    pub const WARNING: Color = Color::rgb(0xFBBF24);
    pub const DANGER: Color = Color::rgb(0xF87171);
}

/// Lines and tints. All translucent, so they work on every surface.
pub mod line {
    use super::{text::TEXT, Color};
    /// Window, card and taskbar borders.
    pub const HAIRLINE: Color = TEXT.at(8);
    /// Lines between rows; the sidebar divider.
    pub const SEPARATOR: Color = TEXT.at(6);
    /// Secondary buttons, dropdowns, choice tiles.
    pub const CONTROL_BORDER: Color = TEXT.at(16);
    /// Text fields, the track of a segmented control.
    pub const FIELD_FILL: Color = TEXT.at(5);
    /// Active taskbar button, key caps, hover.
    pub const HOVER_FILL: Color = TEXT.at(8);
    /// Pressed.
    pub const PRESSED_FILL: Color = TEXT.at(12);
    /// Unfilled part of sliders, meters and usage bars.
    pub const TRACK: Color = Color::rgb(0x2A2750);
    pub const SWITCH_OFF: Color = Color::rgb(0x3A3760);
    pub const SWITCH_OFF_KNOB: Color = Color::rgb(0xC9C6E4);
}

/// Opacity, in percent, of the tints derived from the accent or a state colour.
pub mod tint {
    /// Selected sidebar row, selected list row.
    pub const SELECTION: u8 = 20;
    /// Active segment, highlighted menu row, tags.
    pub const SELECTION_STRONG: u8 = 30;
    /// Fill of a card through which Amity reports or offers something.
    pub const CARD_FILL: u8 = 10;
    /// Border of the same cards (of the soft accent).
    pub const CARD_BORDER: u8 = 26;
    pub const WARNING_FILL: u8 = 8;
    pub const WARNING_BORDER: u8 = 45;
    pub const DANGER_FILL: u8 = 14;
    /// The halo of a focus ring.
    pub const FOCUS_HALO: u8 = 20;
    /// The border of the taskbar prompt (of the soft accent).
    pub const PROMPT_BORDER: u8 = 27;
}

/// Corner radii in logical pixels, by use.
pub mod radius {
    pub const CHECKBOX: f32 = 4.0;
    /// Key caps, tags, menu rows.
    pub const KEY: f32 = 6.0;
    /// Dropdowns, inline buttons, segments.
    pub const SMALL: f32 = 8.0;
    /// Buttons, sidebar rows, segmented controls.
    pub const CONTROL: f32 = 9.0;
    /// Text fields, large buttons, menus.
    pub const FIELD: f32 = 10.0;
    pub const MENU: f32 = 10.0;
    /// Icon tiles, desktop icon cells.
    pub const TILE: f32 = 12.0;
    /// Cards, tiles, the taskbar prompt and buttons.
    pub const CARD: f32 = 14.0;
    /// Application windows, toasts.
    pub const WINDOW: f32 = 16.0;
    pub const TASKBAR: f32 = 20.0;
    /// Dialogs and popups.
    pub const OVERLAY: f32 = 22.0;
    pub const LAUNCHER: f32 = 24.0;
}

/// Spacing scale in logical pixels.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 20.0;
    pub const DIALOG: f32 = 28.0;
    pub const PAGE: f32 = 40.0;
}

/// A shadow below an element: its blur is twice the Gaussian's deviation, as in CSS.
/// `WINDOW` and `DIALOG` are fitted on the references; the others are estimates
/// (system.md 5.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_y: f32,
    pub blur: f32,
    pub color: Color,
}

pub mod shadow {
    use super::{Color, Shadow};
    /// What stands on the desktop: an application window (the compositor draws that
    /// one, with the same values) or a dialog. Fitted on the wallpaper around the
    /// windows of screenshots 07 and 17, and it fits the dialog of 15: a Gaussian of
    /// 48 px, 36 px down, 60 %.
    pub const WINDOW: Shadow = Shadow {
        offset_y: 36.0,
        blur: 96.0,
        color: Color::BLACK.at(60),
    };
    pub const OVERLAY: Shadow = Shadow {
        offset_y: 20.0,
        blur: 56.0,
        color: Color::BLACK.at(50),
    };
    /// A popup above the taskbar (the calendar, screenshot 25), drawn by
    /// `amity_ui::shadow::cast`. Fitted on what is around the reference's panel: a
    /// Gaussian of 48 px, 24 px down, 50 %.
    pub const POPUP: Shadow = Shadow {
        offset_y: 24.0,
        blur: 96.0,
        color: Color::BLACK.at(50),
    };
    /// A dialog or the launcher on its scrim: a wide, deep shadow below it, drawn by
    /// `amity_ui::shadow::cast`. Fitted on the backdrops of screenshots 02 and 14: a
    /// Gaussian of 55 px (the blur is twice that, as in CSS), 36 px down, 85 %.
    pub const DIALOG: Shadow = Shadow {
        offset_y: 36.0,
        blur: 110.0,
        color: Color::BLACK.at(85),
    };
    /// The dialog that says an application quit unexpectedly (screenshot 23), fitted
    /// under its panel: a Gaussian of 60 px, 42 px down, 68 %.
    pub const CRASH: Shadow = Shadow {
        offset_y: 42.0,
        blur: 120.0,
        color: Color::BLACK.at(68),
    };
    /// A menu (screenshot 20), drawn by `amity_ui::shadow::cast`. Fitted on the Files
    /// window under the "Open with" menu: a Gaussian of 46 px, 14 px down, 78 %.
    pub const MENU: Shadow = Shadow {
        offset_y: 14.0,
        blur: 92.0,
        color: Color::BLACK.at(78),
    };
    /// The taskbar and notifications (the compositor draws these, with the same
    /// values). Fitted on the wallpaper around both in screenshot 01: a Gaussian of
    /// 24 px, 12 px down, 50 %.
    pub const TOAST: Shadow = Shadow {
        offset_y: 12.0,
        blur: 48.0,
        color: Color::BLACK.at(50),
    };
}

/// Blur radius behind glass, in logical pixels (inferred).
pub const GLASS_BLUR: f32 = 32.0;
/// The veil over the wallpaper while something stands on the desktop. Fitted on the
/// references together with the shadow of what stands there: around the windows of
/// screenshots 07 and 17, and around the dialog of 15.
pub mod veil {
    use super::Color;
    pub const WINDOW: Color = Color::rgb(0x04_04_16).at(44);
    pub const DIALOG: Color = Color::rgb(0x04_01_0F).at(35);
    /// Behind the dialog that says an application quit unexpectedly (screenshot 23).
    pub const CRASH: Color = Color::rgb(0x05_03_12).at(55);
}

/// Motion (inferred from the design language; no screenshot shows motion).
pub mod motion {
    /// Hover and press feedback, in milliseconds.
    pub const INSTANT: u16 = 80;
    /// Switches, checkboxes, selection, focus ring.
    pub const QUICK: u16 = 140;
    /// Popups, menus, toasts, dialogs.
    pub const STANDARD: u16 = 200;
    /// Window open and close.
    pub const WINDOW: u16 = 240;
    /// Workspace slide.
    pub const WORKSPACE: u16 = 320;
    /// Distance an overlay rises while it fades in, in logical pixels.
    pub const RISE: f32 = 8.0;
    /// Scale a window grows from.
    pub const WINDOW_SCALE_FROM: f32 = 0.96;
    /// The longest transition with reduced motion: a cross-fade.
    pub const REDUCED: u16 = 80;
}

/// The three font families. All are under the SIL Open Font License 1.1.
pub mod family {
    pub const DISPLAY: &str = "Space Grotesk";
    pub const TEXT: &str = "Inter";
    /// Inter's cut for larger sizes: narrower and tighter. Shipped in the same package.
    pub const TEXT_DISPLAY: &str = "Inter Display";
    pub const CODE: &str = "JetBrains Mono";
    /// Inter's digits in their tabular form, in weights 400, 500 and 600: numbers that
    /// stand in columns (the days of a calendar). Digits and the space only.
    pub const DIGITS: &str = "Amity Digits";
}

/// A type style: family, weight, size and line height in logical pixels, and letter
/// spacing in em.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub family: &'static str,
    pub weight: u16,
    pub size: f32,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub uppercase: bool,
}

impl TypeStyle {
    const fn new(family: &'static str, weight: u16, size: f32, line_height: f32) -> Self {
        Self {
            family,
            weight,
            size,
            line_height,
            letter_spacing: 0.0,
            uppercase: false,
        }
    }

    pub const fn size(self, size: f32, line_height: f32) -> Self {
        Self {
            size,
            line_height,
            ..self
        }
    }

    pub const fn weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }
}

/// Type scale (system.md section 2).
pub mod typography {
    use super::{family, TypeStyle};
    /// Boot wordmark, sheet title.
    pub const DISPLAY_XL: TypeStyle = TypeStyle {
        letter_spacing: -0.008,
        ..TypeStyle::new(family::DISPLAY, 600, 40.0, 48.0)
    };
    pub const DISPLAY: TypeStyle = TypeStyle::new(family::DISPLAY, 600, 32.0, 40.0);
    /// Settings page titles.
    pub const PAGE_TITLE: TypeStyle = TypeStyle::new(family::DISPLAY, 600, 28.0, 36.0);
    pub const DIALOG_TITLE: TypeStyle = TypeStyle::new(family::DISPLAY, 600, 22.0, 28.0);
    pub const POPUP_TITLE: TypeStyle = TypeStyle::new(family::DISPLAY, 600, 18.0, 24.0);
    /// Headings inside windows; the sheet's "Window title".
    pub const HEADING: TypeStyle = TypeStyle::new(family::TEXT, 600, 20.0, 28.0);
    pub const SUBHEADING: TypeStyle = TypeStyle::new(family::TEXT, 600, 18.0, 24.0);
    /// The taskbar clock (Inter's display cut, measured on screenshots 01 and 07).
    pub const CLOCK: TypeStyle = TypeStyle::new(family::TEXT_DISPLAY, 600, 16.0, 17.0);
    /// Labels of buttons up to the default size (sheet and toast: 13 px).
    pub const BUTTON: TypeStyle = TypeStyle::new(family::TEXT, 500, 13.0, 18.0);
    /// Labels of the large buttons in dialog footers.
    pub const BUTTON_LARGE: TypeStyle = TypeStyle::new(family::TEXT, 600, 14.0, 20.0);
    /// Button labels, toast titles, tile labels.
    pub const LABEL_STRONG: TypeStyle = TypeStyle::new(family::TEXT, 600, 14.0, 20.0);
    /// Row titles, sidebar items, controls.
    pub const LABEL: TypeStyle = TypeStyle::new(family::TEXT, 500, 14.0, 20.0);
    pub const BODY: TypeStyle = TypeStyle::new(family::TEXT, 400, 14.0, 22.0);
    /// Descriptions under row titles.
    pub const SMALL: TypeStyle = TypeStyle::new(family::TEXT, 400, 13.0, 18.0);
    /// Title bar text.
    pub const WINDOW_TITLE: TypeStyle = TypeStyle::new(family::TEXT, 500, 13.0, 18.0);
    /// Section labels: upper case, widely spaced.
    pub const OVERLINE: TypeStyle = TypeStyle {
        letter_spacing: 0.06,
        uppercase: true,
        ..TypeStyle::new(family::TEXT, 600, 13.0, 16.0)
    };
    /// Key caps, shortcuts in menus, tags.
    pub const CAPTION: TypeStyle = TypeStyle::new(family::TEXT, 500, 12.0, 16.0);
    /// The date under the clock.
    pub const MICRO: TypeStyle = TypeStyle::new(family::TEXT, 400, 11.0, 14.0);
    pub const CODE: TypeStyle = TypeStyle::new(family::CODE, 400, 13.0, 22.0);
}

/// Sizes of fixed parts, in logical pixels.
pub mod metric {
    pub const TASKBAR_HEIGHT: f32 = 64.0;
    pub const TASKBAR_SIDE_MARGIN: f32 = 16.0;
    pub const TASKBAR_BOTTOM_MARGIN: f32 = 12.0;
    pub const TASKBAR_BUTTON: f32 = 48.0;
    pub const PROMPT_WIDTH: f32 = 440.0;
    pub const PROMPT_HEIGHT: f32 = 44.0;
    pub const TITLE_BAR_HEIGHT: f32 = 44.0;
    pub const STATUS_BAR_HEIGHT: f32 = 28.0;
    pub const SIDEBAR_WIDTH: f32 = 260.0;
    pub const SIDEBAR_ROW: f32 = 38.0;
    pub const CARD_ROW: f32 = 63.0;
    pub const MENU_ROW: f32 = 34.0;
    pub const BUTTON_LARGE: f32 = 42.0;
    pub const BUTTON: f32 = 36.0;
    pub const BUTTON_COMPACT: f32 = 32.0;
    pub const BUTTON_INLINE: f32 = 28.0;
    pub const FIELD: f32 = 40.0;
    pub const DROPDOWN: f32 = 34.0;
    pub const SWITCH_WIDTH: f32 = 48.0;
    pub const SWITCH_HEIGHT: f32 = 28.0;
    pub const SWITCH_KNOB: f32 = 22.0;
    pub const CHECKBOX: f32 = 16.0;
    pub const KEY_CAP: f32 = 23.0;
    pub const SLIDER_TRACK: f32 = 6.0;
    pub const SLIDER_KNOB: f32 = 18.0;
    pub const FOCUS_RING: f32 = 1.0;
    pub const FOCUS_HALO: f32 = 4.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_opacity() {
        assert_eq!(
            surface::GROUND,
            Color {
                r: 0x07,
                g: 0x07,
                b: 0x1A,
                a: 255
            }
        );
        assert_eq!(surface::GLASS.a, 189); // round(0.74 * 255)
        assert_eq!(Color::WHITE.at(100).a, 255);
        assert_eq!(Color::WHITE.at(0).a, 0);
    }

    #[test]
    fn contrast_reference_values() {
        assert!((contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-9);
    }

    /// The composites the screenshots show (system.md 1.5).
    #[test]
    fn tints_reproduce_the_measured_composites() {
        let close = |a: Color, b: Color| {
            let d = |x: u8, y: u8| (i16::from(x) - i16::from(y)).abs();
            d(a.r, b.r) <= 3 && d(a.g, b.g) <= 3 && d(a.b, b.b) <= 3
        };
        // Card border and row separator on a raised card (screenshot 07).
        assert!(close(line::HAIRLINE.over(surface::RAISED), Color::rgb(0x252440)));
        assert!(close(line::SEPARATOR.over(surface::RAISED), Color::rgb(0x201F3C)));
        // Selected sidebar row (07) and active segment (28).
        assert!(close(
            accent::VIOLET.at(tint::SELECTION).over(surface::SUNKEN),
            Color::rgb(0x241A47)
        ));
        // Secondary button border on the sheet (04).
        assert!(close(
            line::CONTROL_BORDER.over(surface::SUNKEN),
            Color::rgb(0x323140)
        ));
    }

    /// WCAG AA (4.5:1) for every text colour on every surface it is used on.
    #[test]
    fn text_meets_wcag_aa_on_every_surface() {
        let glass = surface::GLASS_TINT;
        let selection = accent::VIOLET.at(tint::SELECTION).over(surface::SUNKEN);
        let strong = accent::VIOLET.at(tint::SELECTION_STRONG).over(surface::RAISED);
        let field = line::FIELD_FILL.over(surface::SUNKEN);
        let backgrounds = [
            surface::GROUND,
            surface::SUNKEN,
            surface::SURFACE,
            surface::RAISED,
            glass,
            selection,
            strong,
            field,
        ];
        let foregrounds = [
            text::TEXT,
            text::BODY,
            text::MUTED,
            accent::VIOLET_SOFT,
            state::DANGER,
            state::SUCCESS,
            state::WARNING,
        ];
        for background in backgrounds {
            for foreground in foregrounds {
                let ratio = contrast_ratio(foreground, background);
                assert!(ratio >= 4.5, "{foreground:?} on {background:?}: {ratio:.2}");
            }
        }
    }

    /// The words of empty fields on the fills fields have (4.5:1).
    #[test]
    fn placeholders_meet_wcag_aa_on_fields() {
        let field = line::FIELD_FILL.over(surface::SUNKEN);
        let fills = [
            field,
            surface::SUNKEN,
            surface::SURFACE,
            surface::RAISED,
            Color::rgb(0x1E1A34),
            Color::rgb(0x1A192D),
            Color::rgb(0x131230),
        ];
        for fill in fills {
            let ratio = contrast_ratio(text::PLACEHOLDER, fill);
            assert!(ratio >= 4.5, "{fill:?}: {ratio:.2}");
        }
        assert!(contrast_ratio(Color::rgb(0x757575), Color::rgb(0x1A192D)) < 4.5);
    }

    /// Text on filled buttons, for every accent choice.
    #[test]
    fn button_text_meets_wcag_aa_for_every_accent() {
        for accent in Accent::ALL {
            let ratio = contrast_ratio(accent.on_action(), accent.action());
            assert!(ratio >= 4.5, "{accent:?}: {ratio:.2}");
        }
        // The design's own value fails, which is why `action` differs from `color`.
        assert!(contrast_ratio(text::ON_ACCENT, accent::VIOLET) < 4.5);
        // The light button of permission prompts.
        assert!(contrast_ratio(surface::GROUND, text::TEXT) >= 4.5);
    }

    /// The focus ring against the surfaces a control can sit on (3:1 for interface parts).
    #[test]
    fn focus_ring_is_visible() {
        for accent in Accent::ALL {
            for background in [
                surface::SUNKEN,
                surface::SURFACE,
                surface::RAISED,
                surface::GLASS_TINT,
            ] {
                assert!(contrast_ratio(accent.soft(), background) >= 3.0);
            }
        }
    }

    #[test]
    fn accents_round_trip_by_name() {
        for accent in Accent::ALL {
            assert_eq!(Accent::from_name(accent.name()), Some(accent));
        }
        assert_eq!(Accent::from_name("teal"), None);
    }
}
