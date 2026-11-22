//! Outline icons and the Amity emblem.
//!
//! The icons are a subset of Feather 4.29 (MIT) plus AmityOS drawings for symbols Feather
//! lacks, see `assets/icons/README.md`. They are drawn in one colour.

use std::sync::OnceLock;

use iced::{
    widget::{image, svg, Image, Svg},
    Color, Length,
};

macro_rules! icons {
    ($($name:ident => $path:literal),* $(,)?) => {
        /// A symbol of the icon set.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($name),*
        }

        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$name),*];

            /// The SVG source of the icon.
            pub fn source(self) -> &'static [u8] {
                match self {
                    $(Icon::$name => include_bytes!(concat!("../assets/icons/", $path, ".svg"))),*
                }
            }
        }
    };
}

icons! {
    Activity => "feather/activity",
    AlertTriangle => "feather/alert-triangle",
    Aperture => "feather/aperture",
    Archive => "feather/archive",
    ArrowLeft => "feather/arrow-left",
    ArrowRight => "feather/arrow-right",
    ArrowUp => "feather/arrow-up",
    Battery => "feather/battery",
    BatteryCharging => "feather/battery-charging",
    Bell => "feather/bell",
    Bluetooth => "feather/bluetooth",
    Book => "feather/book",
    Box => "feather/box",
    Calendar => "feather/calendar",
    Camera => "feather/camera",
    Check => "feather/check",
    ChevronDown => "feather/chevron-down",
    ChevronLeft => "feather/chevron-left",
    ChevronRight => "feather/chevron-right",
    ChevronUp => "feather/chevron-up",
    Circle => "feather/circle",
    Clock => "feather/clock",
    Cloud => "feather/cloud",
    CloudOff => "feather/cloud-off",
    Code => "feather/code",
    Columns => "feather/columns",
    Command => "feather/command",
    Copy => "feather/copy",
    CornerDownLeft => "feather/corner-down-left",
    Cpu => "feather/cpu",
    Crop => "feather/crop",
    Database => "feather/database",
    Disc => "feather/disc",
    Download => "feather/download",
    Edit2 => "feather/edit-2",
    Edit3 => "feather/edit-3",
    ExternalLink => "feather/external-link",
    Eye => "feather/eye",
    EyeOff => "feather/eye-off",
    File => "feather/file",
    FilePlus => "feather/file-plus",
    FileText => "feather/file-text",
    Filter => "feather/filter",
    FolderPlus => "feather/folder-plus",
    GitBranch => "feather/git-branch",
    Globe => "feather/globe",
    Grid => "feather/grid",
    HardDrive => "feather/hard-drive",
    Headphones => "feather/headphones",
    HelpCircle => "feather/help-circle",
    Home => "feather/home",
    Image => "feather/image",
    Inbox => "feather/inbox",
    Info => "feather/info",
    Key => "feather/key",
    Layers => "feather/layers",
    Layout => "feather/layout",
    Link => "feather/link",
    List => "feather/list",
    Loader => "feather/loader",
    Lock => "feather/lock",
    LogOut => "feather/log-out",
    MapPin => "feather/map-pin",
    Maximize => "feather/maximize",
    MessageSquare => "feather/message-square",
    Mic => "feather/mic",
    Minus => "feather/minus",
    Monitor => "feather/monitor",
    Moon => "feather/moon",
    MoreHorizontal => "feather/more-horizontal",
    Music => "feather/music",
    Package => "feather/package",
    Paperclip => "feather/paperclip",
    Pause => "feather/pause",
    PenTool => "feather/pen-tool",
    Play => "feather/play",
    Plus => "feather/plus",
    Power => "feather/power",
    RefreshCw => "feather/refresh-cw",
    RotateCw => "feather/rotate-cw",
    Save => "feather/save",
    Scissors => "feather/scissors",
    Search => "feather/search",
    Send => "feather/send",
    Settings => "feather/settings",
    Share => "feather/share-2",
    Shield => "feather/shield",
    Sidebar => "feather/sidebar",
    Sliders => "feather/sliders",
    Smartphone => "feather/smartphone",
    Speaker => "feather/speaker",
    Square => "feather/square",
    Star => "feather/star",
    StopCircle => "feather/stop-circle",
    Sun => "feather/sun",
    Target => "feather/target",
    Terminal => "feather/terminal",
    Tool => "feather/tool",
    Trash => "feather/trash-2",
    Type => "feather/type",
    Unlock => "feather/unlock",
    Upload => "feather/upload",
    User => "feather/user",
    Video => "feather/video",
    Volume => "feather/volume",
    Volume1 => "feather/volume-1",
    Volume2 => "feather/volume-2",
    VolumeX => "feather/volume-x",
    Watch => "feather/watch",
    Wifi => "feather/wifi",
    WifiOff => "feather/wifi-off",
    X => "feather/x",
    Zap => "feather/zap",
    AppWindow => "own/app-window",
    ArrowDownToLine => "own/arrow-down-to-line",
    Gamepad => "own/gamepad",
    Palette => "own/palette",
    Phone => "own/phone",
    BatteryFull => "own/battery-full",
    // A cloud crossed out; the small form shows only what the stroke leaves of it.
    CloudSlash => "own/cloud-slash",
    CloudCut => "own/cloud-cut",
    CommandLine => "own/command-line",
    Contrast => "own/contrast",
    Folder => "own/folder",
    // A flatter folder with a plus: "New folder" in the desktop's menu (screenshot 20).
    FolderAdd => "own/folder-plus",
    // A filled folder: folders in the file chooser's list (screenshot 21).
    FolderFill => "own/folder-fill",
    GridPlus => "own/grid-plus",
    GridRound => "own/grid-round",
    Keyboard => "own/keyboard",
    // A microphone without its stand: the input of Settings > Sound (screenshot 32).
    MicHead => "own/mic",
    Prompt => "own/prompt",
    // A filled triangle: "play" in Settings > Sound (screenshot 32).
    PlayFilled => "own/play-filled",
    Record => "own/record",
    Region => "own/region",
    // A screen's frame, for "Screen recording" in Settings > Privacy (screenshot 34).
    ScreenFrame => "own/screen-frame",
    Restart => "own/restart",
    SignOut => "own/sign-out",
    Timer => "own/timer",
    Accessibility => "own/accessibility",
    // Filled triangles: a disclosure that is open, and one that is closed (screenshot 23).
    TriangleDown => "own/triangle-down",
    TriangleRight => "own/triangle-right",
    // A clock with a bar above it: the focus timer of the calendar (screenshot 25).
    FocusTimer => "own/focus-timer",
    VolumeLoud => "own/volume-loud",
    WifiOn => "own/wifi",
    Window => "own/window",
}

/// An icon with a stroke of `stroke` units on the 24 unit grid instead of 2: the
/// taskbar's status icons are drawn heavier.
pub fn icon_stroked<'a>(icon: Icon, size: f32, color: Color, stroke: f32) -> Svg<'a> {
    let source = String::from_utf8_lossy(icon.source())
        .replace("stroke-width=\"2\"", &format!("stroke-width=\"{stroke}\""));
    svg(svg::Handle::from_memory(source.into_bytes()))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .opacity(color.a)
        .style(move |_theme, _status| svg::Style {
            color: Some(Color { a: 1.0, ..color }),
        })
}

/// The Wi-Fi symbol with `lit` of its three arcs lit (the others faint) and with or
/// without the dot under them, at `size` logical pixels: the arcs of `own/wifi` as
/// screenshots 01 and 24 draw them. The taskbar shows it with its dot (01); the Wi-Fi
/// picker shows a network's strength with it, without the dot in its list (24).
pub fn wifi_signal<'a>(lit: u8, dot: bool, size: f32, color: Color) -> Svg<'a> {
    let faint = |arc: u8| if lit >= arc { "1" } else { "0.32" };
    let mut source = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" \
         fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\"><path stroke-opacity=\"{}\" d=\"M0.96 8.77A15.75 15.75 0 0 1 23.04 8.77\"/>\
         <path stroke-opacity=\"{}\" d=\"M4.15 13.41A10.25 10.25 0 0 1 19.85 13.41\"/>\
         <path d=\"M7.9 17.13A5 5 0 0 1 16.1 17.13\"/>",
        faint(3),
        faint(2),
    );
    if dot {
        source.push_str("<circle cx=\"12\" cy=\"20\" r=\"2.1\" fill=\"currentColor\" stroke=\"none\"/>");
    }
    source.push_str("</svg>");
    svg(svg::Handle::from_memory(source.into_bytes()))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .opacity(color.a)
        .style(move |_theme, _status| svg::Style {
            color: Some(Color { a: 1.0, ..color }),
        })
}

/// An icon at `size` logical pixels in one colour. The toolkit tints a drawing with a
/// colour's red, green and blue only: a colour that lets through what is behind it gives
/// that as the drawing's own opacity.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Svg<'a> {
    svg(svg::Handle::from_memory(icon.source()))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .opacity(color.a)
        .style(move |_theme, _status| svg::Style {
            color: Some(Color { a: 1.0, ..color }),
        })
}

macro_rules! art {
    ($($name:ident => $path:literal),* $(,)?) => {
        /// A multi-colour drawing: the icon of an Amity application or of a desktop item.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Art {
            $($name),*
        }

        impl Art {
            pub const ALL: &'static [Art] = &[$(Art::$name),*];

            pub fn source(self) -> &'static [u8] {
                match self {
                    $(Art::$name => include_bytes!(concat!("../assets/apps/", $path, ".svg"))),*
                }
            }
        }
    };
}

art! {
    Files => "files",
    Code => "code",
    Terminal => "terminal",
    Browser => "browser",
    Images => "images",
    Notes => "notes",
    Settings => "settings",
    SettingsMark => "settings-mark",
    Home => "home",
    Folder => "folder",
    Project => "project",
    Document => "document",
}

/// Up to this size a drawing's simpler form is used, where it has one.
pub const SMALL_ART: f32 = 20.0;

impl Art {
    /// The drawing without its fine parts, for sizes at which they would blur: the
    /// references draw these icons that way in lists (screenshot 14).
    pub fn small_source(self) -> Option<&'static [u8]> {
        match self {
            Art::Code => Some(include_bytes!("../assets/apps/code-small.svg")),
            Art::Document => Some(include_bytes!("../assets/apps/document-small.svg")),
            _ => None,
        }
    }
}

/// A multi-colour drawing at `size` logical pixels, in its own colours.
pub fn art<'a>(art: Art, size: f32) -> Svg<'a> {
    let source = art
        .small_source()
        .filter(|_| size <= SMALL_ART)
        .unwrap_or_else(|| art.source());
    svg(svg::Handle::from_memory(source))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
}

/// The emblem images, smallest first: (pixel size, PNG data).
const EMBLEMS: [(u32, &[u8]); 4] = [
    (48, include_bytes!("../assets/emblem/emblem-48.png")),
    (96, include_bytes!("../assets/emblem/emblem-96.png")),
    (192, include_bytes!("../assets/emblem/emblem-192.png")),
    (384, include_bytes!("../assets/emblem/emblem-384.png")),
];

fn emblem_handle(index: usize) -> image::Handle {
    static HANDLES: OnceLock<Vec<image::Handle>> = OnceLock::new();
    HANDLES.get_or_init(|| {
        EMBLEMS
            .iter()
            .map(|(_, data)| {
                let decoded = ::image::load_from_memory_with_format(data, ::image::ImageFormat::Png)
                    .expect("the bundled emblem is a valid PNG")
                    .into_rgba8();
                image::Handle::from_rgba(decoded.width(), decoded.height(), decoded.into_raw())
            })
            .collect()
    })[index]
        .clone()
}

/// The Amity emblem at `size` logical pixels. It is never recoloured.
pub fn emblem<'a>(size: f32) -> Image<image::Handle> {
    // The smallest image with at least two pixels per logical pixel, so that it stays
    // sharp at 200 % and is never scaled down by much more than a factor of two.
    let wanted = (size * 2.0).ceil() as u32;
    let index = EMBLEMS
        .iter()
        .position(|(pixels, _)| *pixels >= wanted)
        .unwrap_or(EMBLEMS.len() - 1);
    iced::widget::image(emblem_handle(index))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .filter_method(image::FilterMethod::Linear)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_single_colour_outline_svg() {
        for icon in Icon::ALL {
            let source = std::str::from_utf8(icon.source()).expect("utf-8");
            assert!(source.contains("<svg"), "{icon:?}");
            assert!(source.contains("viewBox=\"0 0 24 24\""), "{icon:?}");
            assert!(source.contains("currentColor"), "{icon:?}");
        }
    }

    #[test]
    fn emblem_images_decode_at_their_stated_size() {
        for (pixels, data) in EMBLEMS {
            let decoded = ::image::load_from_memory_with_format(data, ::image::ImageFormat::Png).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (pixels, pixels));
        }
    }
}
