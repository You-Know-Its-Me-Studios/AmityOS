//! The Wi-Fi picker above its taskbar button (design screenshot 24): the network the
//! computer is connected to, the others in reach, and a field for a network's password.
//!
//! It opens above the taskbar with a gap of 16, its right edge 3 before its button, on a
//! surface that covers the screen: a press beside it closes it. The compositor blurs
//! what is behind its panel. Everything it lists is what NetworkManager says.

use amity_config::TaskbarPosition;
use amity_net::{Network, Wifi};
use amity_ui::{
    controls::switch,
    icon::{icon, wifi_signal, Icon},
    pressable::{pressable, Appearance},
    scroll::scroll,
    shadow::cast,
    surfaces::panel,
    text::{font, label, tracked},
    theme,
    tokens::{self, text as ink, typography},
};
use iced::{
    advanced::widget::{
        operation::{Focusable, Outcome, Scrollable},
        Id, Operation,
    },
    alignment::{Horizontal, Vertical},
    border,
    widget::{
        column, container, mouse_area, opaque, row, space, stack,
        text::{LineHeight, Wrapping},
        text_input, Column,
    },
    Alignment, Background, Border, Color, Element, Length, Padding, Pixels, Rectangle, Size, Vector,
};

use crate::{app::Message, model::WifiPicker};

/// The field a network's password is typed into, and the one for a network's name.
pub const PASSWORD_ID: &str = "wifi-password";
pub const NAME_ID: &str = "wifi-name";
/// The picker's other controls, by which the keyboard goes from one to the next.
const SWITCH_ID: &str = "wifi-switch";
const DISCONNECT_ID: &str = "wifi-disconnect";
const EYE_ID: &str = "wifi-eye";
const CANCEL_ID: &str = "wifi-cancel";
const CONNECT_ID: &str = "wifi-connect";
const JOIN_ID: &str = "wifi-join";
const SETTINGS_ID: &str = "wifi-settings";

/// The list of the networks, when it scrolls.
pub const LIST_ID: &str = "wifi-list";

/// The row of the `index`th network of the list.
fn row_id(index: usize) -> Id {
    Id::from(format!("wifi-row-{index}"))
}

/// Every control of the picker that can have the keyboard, in no order: which of them
/// are on the screen, and in what order, the picker's surface says (see [`Focusables`]).
pub fn controls(state: &WifiPicker) -> Vec<Id> {
    let rows = state.wifi.as_ref().map_or(0, |wifi| wifi.others.len());
    [
        SWITCH_ID,
        DISCONNECT_ID,
        NAME_ID,
        PASSWORD_ID,
        EYE_ID,
        CANCEL_ID,
        CONNECT_ID,
        JOIN_ID,
        SETTINGS_ID,
    ]
    .into_iter()
    .map(Id::new)
    .chain((0..rows).map(row_id))
    .collect()
}

/// What the picker's surface says of its controls: which of them can have the
/// keyboard, in their order on the screen, where each stands, which has the keyboard,
/// and where the list stands and how far it is scrolled, when it scrolls.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub ids: Vec<Id>,
    pub bounds: Vec<Rectangle>,
    pub focused: Option<usize>,
    /// The list's room, its content and how far it is scrolled.
    pub list: Option<(Rectangle, Rectangle, Vector)>,
}

/// Finds which of `ours` can have the keyboard: what Tab and Shift+Tab go by.
pub struct Focusables {
    ours: Vec<Id>,
    found: Found,
}

impl Focusables {
    pub fn new(ours: Vec<Id>) -> Self {
        Focusables {
            ours,
            found: Found::default(),
        }
    }
}

impl Operation<Found> for Focusables {
    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let Some(id) = id.filter(|id| self.ours.contains(id)) else {
            return;
        };
        if state.is_focused() {
            self.found.focused = Some(self.found.ids.len());
        }
        self.found.ids.push(id.clone());
        self.found.bounds.push(bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(LIST_ID)) {
            self.found.list = Some((bounds, content, translation));
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Found>)) {
        operate(self);
    }

    fn finish(&self) -> Outcome<Found> {
        Outcome::Some(self.found.clone())
    }
}

/// Which of the controls found the keyboard goes to from the one that has it: the next
/// one, or the one before; the first or the last when none has it.
pub fn next_focus(found: &Found, forward: bool) -> Option<usize> {
    let count = found.ids.len();
    if count == 0 {
        return None;
    }
    Some(match (found.focused, forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
    })
}

/// How far the list is to be scrolled for the control at `at` to be seen in it: `None`
/// when it is seen already, or is not in the list.
pub fn scroll_into_view(found: &Found, at: usize) -> Option<f32> {
    let (room, content, translation) = found.list?;
    let control = *found.bounds.get(at)?;
    let inside = control.x >= content.x - 0.5
        && control.y >= content.y - 0.5
        && control.y + control.height <= content.y + content.height + 0.5;
    if !inside {
        return None;
    }
    let top = control.y - content.y;
    let bottom = top + control.height;
    if top < translation.y {
        Some(top)
    } else if bottom > translation.y + room.height {
        Some(bottom - room.height)
    } else {
        None
    }
}

/// The panel's width and corners, how far it stands from the taskbar and from the
/// screen's sides, and how far before its button its right edge is.
pub const WIDTH: f32 = 380.0;
pub const CORNER: f32 = 22.0;
const GAP: f32 = 16.0;
const SIDE: f32 = 16.0;
const BEFORE_BUTTON: f32 = 3.0;
/// The panel's own colour and how much of what is behind it that covers: the calendar's.
const PANEL: Color = Color::from_rgb(13.9 / 255.0, 11.5 / 255.0, 33.8 / 255.0);
const PANEL_OPACITY: f32 = 0.917;
/// The parts of the panel from its top: the space above the heading, the heading, and
/// the space under it.
const TOP: f32 = 21.0;
const HEADING: f32 = 28.0;
const UNDER_HEADING: f32 = 12.0;
/// Cards and rows begin 17 from the panel's sides; text that stands alone 5 further in.
const EDGE: f32 = 17.0;
const INSET: f32 = 5.0;
/// The card of the network the computer is connected to, and the space under it; in
/// it, how far below its top the network's name stands, and the space between the name
/// and the line under it.
const CONNECTED: f32 = 122.0;
const NAME_TOP: f32 = 12.0;
const DETAIL_GAP: f32 = 1.5;
/// The card's upper part (the symbol, the name and Disconnect), and how far below its top
/// the symbol and the button stand; the figures follow it.
const UPPER: f32 = 72.4;
const SYMBOL_TOP: f32 = 29.5;
const BUTTON_TOP: f32 = 24.0;
const UNDER_CONNECTED: f32 = 15.0;
/// The heading of the list, and the space under it.
const LIST_HEADING: f32 = 16.0;
const UNDER_LIST_HEADING: f32 = 11.5;
/// A network's row, the space between rows, and a row opened for its password.
const ROW: f32 = 40.0;
const ROW_GAP: f32 = 5.2;
const OPENED: f32 = 132.5;
/// The corners of a row, and of a row opened for typing.
const ROW_CORNER: f32 = 13.0;
/// A row opened for a network's name and password ("Join other network...").
const NAMING: f32 = 181.5;
/// A line that says something in the list's place: no Wi-Fi, switched off, looking.
const SAYING: f32 = 46.0;
/// What is under the list: the space, and the line with the two links under it.
const UNDER_LIST: f32 = 14.4;
const FOOTER: f32 = 58.0;
/// A line that says what is under way or what went wrong, above the footer's line.
const NOTE: f32 = 30.0;
/// Text on the panel that is a step below the text colour.
const SOFT: Color = Color::from_rgb(228.0 / 255.0, 225.0 / 255.0, 247.0 / 255.0);
/// The connected network's symbol.
const LAVENDER: Color = Color::from_rgb(221.0 / 255.0, 214.0 / 255.0, 254.0 / 255.0);
/// The size of the symbols of the networks.
const SYMBOL: f32 = 19.0;
/// The space between a field and Cancel and Connect under it.
const ABOVE_BUTTONS: f32 = 10.5;

/// A wash of the text colour at `percent`: the panel's parts are washes over it.
fn over(percent: u8) -> Color {
    theme::tinted(ink::TEXT, percent)
}

/// How high a list of `rows` is, with one of them opened (`opened` high) or none.
fn list_height(rows: usize, opened: Option<f32>) -> f32 {
    let plain = rows - usize::from(opened.is_some() && rows > 0);
    plain as f32 * ROW + opened.unwrap_or(0.0) + rows.saturating_sub(1) as f32 * ROW_GAP
}

/// What the list shows and how high it is: the networks, or a line in their place.
enum Listing<'a> {
    Saying(&'static str),
    Networks(&'a [Network]),
}

fn listing(state: &WifiPicker) -> Listing<'_> {
    match &state.wifi {
        None => Listing::Saying("Looking for networks…"),
        Some(Wifi { problem: Some(_), .. }) => Listing::Saying("The networks cannot be read."),
        Some(Wifi { device: None, .. }) => Listing::Saying("This computer has no Wi-Fi."),
        Some(Wifi { enabled: false, .. }) => Listing::Saying("Wi-Fi is off."),
        Some(wifi) if wifi.others.is_empty() => Listing::Saying("No other network is in reach."),
        Some(wifi) => Listing::Networks(&wifi.others),
    }
}

/// How high the opened row is, if one of `networks` is opened for its password.
fn opened_among(state: &WifiPicker, networks: &[Network]) -> Option<f32> {
    let chosen = state.chosen.as_deref()?;
    networks
        .iter()
        .any(|network| network.ssid == chosen)
        .then_some(OPENED)
}

/// How high the room of the list is: all of it up to [`WifiPicker::ROWS`] rows, with
/// the opened row always in it.
fn list_room(state: &WifiPicker) -> f32 {
    match listing(state) {
        Listing::Saying(_) => SAYING,
        Listing::Networks(networks) => {
            let opened = opened_among(state, networks);
            list_height(networks.len().min(WifiPicker::ROWS), opened)
        }
    }
}

/// How high all the list's rows are together.
fn list_content(state: &WifiPicker) -> f32 {
    match listing(state) {
        Listing::Saying(_) => SAYING,
        Listing::Networks(networks) => list_height(networks.len(), opened_among(state, networks)),
    }
}

/// How high the panel can be on a screen of `screen` beside a taskbar that takes
/// `reserved` of it: 16 from the taskbar and 16 from the screen's other edge.
pub fn available(screen: Size, reserved: f32) -> f32 {
    (screen.height - reserved - GAP - SIDE).max(0.0)
}

/// How high the panel is within `available`, and the room of its list: the list gives
/// up rows (and scrolls) where the panel would not fit, down to one row. Whole pixels.
pub fn layout(state: &WifiPicker, available: f32) -> (f32, f32) {
    let list = list_room(state);
    let rest = height_with(state, 0.0);
    let room = list.min((available - rest).floor().max(ROW.min(list)));
    ((rest + room).ceil(), room)
}

fn connected(state: &WifiPicker) -> Option<&Network> {
    state.wifi.as_ref()?.connected.as_ref()
}

fn note(state: &WifiPicker) -> Option<(&str, bool)> {
    match (&state.problem, &state.busy) {
        (Some(problem), _) => Some((problem.as_str(), true)),
        (None, Some(busy)) => Some((busy.as_str(), false)),
        (None, None) => None,
    }
}

/// How high the panel is for what it shows, on a screen of any height.
#[cfg(test)]
fn height(state: &WifiPicker) -> f32 {
    layout(state, f32::INFINITY).0
}

/// How high the panel is with a list `room` high.
fn height_with(state: &WifiPicker, room: f32) -> f32 {
    let lists = state
        .wifi
        .as_ref()
        .is_some_and(|wifi| wifi.device.is_some() && wifi.enabled);
    TOP + HEADING
        + UNDER_HEADING
        + if connected(state).is_some() {
            CONNECTED + UNDER_CONNECTED
        } else {
            0.0
        }
        + if lists {
            LIST_HEADING + UNDER_LIST_HEADING
        } else {
            0.0
        }
        + if state.naming.is_some() {
            NAMING + ROW_GAP
        } else {
            0.0
        }
        + room
        + if note(state).is_some() { NOTE } else { 0.0 }
        + UNDER_LIST
        + FOOTER
}

/// Where the panel stands on a screen of `screen`: its left and top. Above a taskbar
/// at the bottom and below one at the top, its right edge just before its button, and
/// never beyond the screen's sides.
pub fn place(screen: Size, taskbar: TaskbarPosition, reserved: f32, button: f32, height: f32) -> (f32, f32) {
    let left = (button - BEFORE_BUTTON - WIDTH)
        .min(screen.width - SIDE - WIDTH)
        .max(SIDE.min((screen.width - WIDTH).max(0.0)));
    let top = match taskbar {
        TaskbarPosition::Bottom => screen.height - reserved - GAP - height,
        TaskbarPosition::Top => reserved + GAP,
    };
    (left.round(), top.round().max(0.0))
}

/// A field of the picker: for a password, hidden unless it is to be shown, or a name.
fn field<'a>(
    id: &'static str,
    placeholder: &'static str,
    value: &'a str,
    secret: bool,
    on_input: fn(String) -> Message,
    on_submit: Message,
    eye: Option<bool>,
) -> Element<'a, Message> {
    let style = typography::BODY.size(14.0, 20.0);
    let input = text_input(placeholder, value)
        .id(id)
        .on_input(on_input)
        .on_submit(on_submit)
        .secure(secret)
        .font(font(style))
        .size(style.size)
        .line_height(LineHeight::Absolute(Pixels(style.line_height)))
        .padding(Padding {
            top: 2.0,
            ..Padding::ZERO
        })
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: theme::muted(),
            placeholder: Color::from_rgb8(0x75, 0x75, 0x75),
            value: theme::text(),
            selection: theme::selection_strong(),
        });
    let mut content = row![space().width(14), input].align_y(Alignment::Center);
    if let Some(shown) = eye {
        content = content.push(
            pressable(icon(
                if shown { Icon::EyeOff } else { Icon::Eye },
                15.0,
                theme::body(),
            ))
            .id(EYE_ID)
            .width(32)
            .height(32)
            .center()
            .on_press(Message::WifiShow)
            .style(|status| {
                if status.hovered || status.pressed {
                    Appearance::filled(over(8), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            }),
        );
        content = content.push(space().width(6));
    } else {
        content = content.push(space().width(14));
    }
    let edge = Color {
        a: 0.5,
        ..theme::accent_mid()
    };
    container(content)
        .width(Length::Fill)
        .height(40)
        .align_y(Vertical::Center)
        .style(move |_| panel(Color::from_rgba8(0x10, 0x0E, 0x1C, 0.55), edge, 11.0))
        .into()
}

/// "Cancel" and "Connect" under a field. Connect is ready whatever has been typed, as
/// in the screenshot: pressed too early, the picker says what is missing.
fn field_buttons<'a>(can_connect: bool) -> Element<'a, Message> {
    let cancel =
        pressable(label("Cancel", typography::LABEL.weight(400).size(13.0, 18.0)).color(theme::body()))
            .id(CANCEL_ID)
            .height(32)
            .padding(Padding::from([0.0, 14.0]))
            .align_y(Vertical::Center)
            .on_press(Message::WifiCancel)
            .style(|status| {
                if status.hovered || status.pressed {
                    Appearance::filled(over(8), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            });
    let connect = pressable(
        label("Connect", typography::LABEL_STRONG.size(13.0, 18.0))
            .color(Color::WHITE)
            .wrapping(Wrapping::None),
    )
    .id(CONNECT_ID)
    .width(80.5)
    .height(32)
    .center()
    .on_press_maybe(can_connect.then_some(Message::WifiConnect))
    .style(move |status| {
        let fill = if !can_connect {
            Color {
                a: 0.45,
                ..theme::accent_color()
            }
        } else if status.pressed {
            theme::shade(theme::accent_color(), -0.06)
        } else if status.hovered {
            theme::shade(theme::accent_color(), 0.06)
        } else {
            theme::accent_color()
        };
        Appearance::filled(fill, 8.0)
    });
    row![space().width(Length::Fill), cancel, space().width(7), connect]
        .align_y(Alignment::Center)
        .height(32)
        .into()
}

/// The name of a network with its symbol, and what stands at the row's right end.
fn network_line<'a>(network: &'a Network, kept: bool) -> Element<'a, Message> {
    let right: Element<'a, Message> = if network.secured() {
        icon(Icon::Lock, 13.0, theme::muted()).into()
    } else {
        label("Open", typography::SMALL.size(12.0, 16.0))
            .color(theme::muted())
            .into()
    };
    let mut line = row![
        space().width(10.5),
        wifi_signal(network.arcs(), false, SYMBOL, SOFT),
        space().width(12.5),
        label(network.ssid.clone(), typography::LABEL.size(14.0, 20.0))
            .color(theme::text())
            .wrapping(Wrapping::None),
        space().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if kept {
        line = line
            .push(label("Saved", typography::SMALL.size(12.0, 16.0)).color(theme::muted()))
            .push(space().width(10));
    }
    line.push(right).push(space().width(10.5)).height(ROW).into()
}

/// The `index`th network of the list: a row that connects to it, or opens it for its
/// password.
fn network_row<'a>(
    state: &'a WifiPicker,
    index: usize,
    network: &'a Network,
    kept: bool,
) -> Element<'a, Message> {
    let opened = state.chosen.as_deref() == Some(network.ssid.as_str());
    if opened {
        let can_connect = state.busy.is_none();
        return container(
            column![
                network_line(network, kept),
                container(field(
                    PASSWORD_ID,
                    "Password",
                    &state.password,
                    !state.shown,
                    Message::WifiPassword,
                    Message::WifiConnect,
                    Some(state.shown)
                ))
                .padding(Padding::from([0.0, 10.0])),
                space().height(ABOVE_BUTTONS),
                container(field_buttons(can_connect)).padding(Padding::from([0.0, 10.5])),
            ]
            .clip(true),
        )
        .width(Length::Fill)
        .height(OPENED)
        .style(|_| container::Style {
            background: Some(Background::Color(over(5))),
            border: border::rounded(ROW_CORNER),
            ..container::Style::default()
        })
        .into();
    }
    pressable(network_line(network, kept))
        .id(row_id(index))
        .width(Length::Fill)
        .height(ROW)
        .on_press_maybe(
            state
                .busy
                .is_none()
                .then(|| Message::WifiChoose(network.ssid.clone())),
        )
        .style(|status| {
            if status.hovered || status.pressed {
                Appearance::filled(over(5), ROW_CORNER)
            } else {
                Appearance::clear(ROW_CORNER)
            }
        })
        .into()
}

/// The card for a network that does not say its name: its name and its password.
fn naming<'a>(state: &'a WifiPicker, name: &'a str) -> Element<'a, Message> {
    let can_connect = state.busy.is_none();
    container(
        column![
            space().height(10),
            // Enter in the name's field goes on to the password's.
            field(
                NAME_ID,
                "Network name",
                name,
                false,
                Message::WifiName,
                Message::WifiNext,
                None
            ),
            space().height(8),
            field(
                PASSWORD_ID,
                "Password, if it has one",
                &state.password,
                !state.shown,
                Message::WifiPassword,
                Message::WifiConnect,
                Some(state.shown)
            ),
            space().height(ABOVE_BUTTONS),
            field_buttons(can_connect),
        ]
        .padding(Padding::from([0.0, 10.0])),
    )
    .width(Length::Fill)
    .height(NAMING)
    .style(|_| container::Style {
        background: Some(Background::Color(over(5))),
        border: border::rounded(ROW_CORNER),
        ..container::Style::default()
    })
    .into()
}

/// A caption with its value under it: "Speed", "866 Mbps".
fn figure<'a>(caption: &'static str, value: String, code: bool) -> Element<'a, Message> {
    let value_style = if code {
        typography::CODE.size(12.0, 16.0)
    } else {
        typography::LABEL.size(12.0, 16.0)
    };
    column![
        label(caption, typography::SMALL.size(12.0, 16.0)).color(theme::muted()),
        space().height(1),
        label(if value.is_empty() { "–".to_owned() } else { value }, value_style)
            .color(theme::text())
            .wrapping(Wrapping::None),
    ]
    .into()
}

/// The card of the network the computer is connected to.
fn connected_card<'a>(state: &'a WifiPicker, network: &'a Network) -> Element<'a, Message> {
    let fill = Color {
        a: 0.14,
        ..theme::accent_color()
    };
    let edge = Color {
        a: 0.38,
        ..theme::accent_mid()
    };
    let mut detail = format!(
        "Connected · {}",
        if network.secured() { "secured" } else { "open" }
    );
    if state.cloud {
        detail.push_str(" · Amity Cloud reachable");
    }
    let disconnect = pressable(
        label("Disconnect", typography::LABEL.size(12.0, 16.0))
            .color(theme::text())
            .wrapping(Wrapping::None),
    )
    .id(DISCONNECT_ID)
    .width(85)
    .height(30)
    .center()
    .on_press_maybe(state.busy.is_none().then_some(Message::WifiDisconnect))
    .style(|status| {
        let fill = if status.hovered || status.pressed {
            over(8)
        } else {
            Color::TRANSPARENT
        };
        Appearance::filled(fill, 8.0).border(over(18), 1.0)
    });
    let address = state
        .wifi
        .as_ref()
        .and_then(|wifi| wifi.address.clone())
        .unwrap_or_default();
    container(column![
        row![
            space().width(14.5),
            container(wifi_signal(network.arcs(), true, SYMBOL, LAVENDER)).padding(Padding {
                top: SYMBOL_TOP,
                ..Padding::ZERO
            }),
            space().width(12),
            container(
                column![
                    label(network.ssid.clone(), typography::LABEL_STRONG.size(14.0, 19.0))
                        .color(theme::text())
                        .wrapping(Wrapping::None),
                    space().height(DETAIL_GAP),
                    label(detail, typography::SMALL.size(12.0, 15.0)).color(theme::body()),
                ]
                .clip(true),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: NAME_TOP,
                ..Padding::ZERO
            }),
            space().width(8),
            container(disconnect).padding(Padding {
                top: BUTTON_TOP,
                ..Padding::ZERO
            }),
            space().width(15),
        ]
        .height(UPPER),
        row![
            space().width(14),
            container(figure("Speed", network.speed(), false)).width(108),
            container(figure("Band", network.band().to_owned(), false)).width(107.5),
            figure("IP", address, true),
        ]
        .height(42),
    ])
    .width(Length::Fill)
    .height(CONNECTED)
    .padding(1)
    .style(move |_| panel(fill, edge, 14.0))
    .into()
}

/// The list of the other networks in a room `room` high, or the line that stands in
/// its place.
fn list<'a>(state: &'a WifiPicker, room: f32) -> Element<'a, Message> {
    match listing(state) {
        Listing::Saying(words) => {
            container(label(words, typography::SMALL.size(13.0, 18.0)).color(theme::muted()))
                .width(Length::Fill)
                .height(SAYING)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .into()
        }
        Listing::Networks(networks) => {
            let kept = state
                .wifi
                .as_ref()
                .map(|wifi| wifi.kept.as_slice())
                .unwrap_or_default();
            let mut rows: Column<'a, Message> = column![].spacing(ROW_GAP);
            for (index, network) in networks.iter().enumerate() {
                rows = rows.push(network_row(state, index, network, kept.contains(&network.ssid)));
            }
            if list_content(state) > room + 0.5 {
                container(scroll(rows).id(LIST_ID)).height(room).into()
            } else {
                container(rows).height(room).into()
            }
        }
    }
}

/// The picker on a surface of `screen`, by a taskbar that takes `reserved` of the
/// screen's edge.
pub fn view<'a>(
    state: &'a WifiPicker,
    screen: Size,
    taskbar: TaskbarPosition,
    reserved: f32,
) -> Element<'a, Message> {
    let wifi = state.wifi.as_ref();
    let has_device = wifi.is_some_and(|wifi| wifi.device.is_some());
    let enabled = wifi.is_some_and(|wifi| wifi.enabled);
    let heading = row![
        space().width(INSET),
        tracked("Wi-Fi", typography::POPUP_TITLE.size(18.0, 24.0)).color(theme::text()),
        space().width(Length::Fill),
        switch(enabled)
            .id(SWITCH_ID)
            .on_press_maybe((has_device && state.busy.is_none()).then_some(Message::WifiSwitch)),
        space().width(INSET - 1.0),
    ]
    .align_y(Alignment::Center)
    .height(HEADING);

    let mut parts: Column<'a, Message> = column![heading, space().height(UNDER_HEADING)];
    if let Some(network) = connected(state) {
        parts = parts
            .push(connected_card(state, network))
            .push(space().height(UNDER_CONNECTED));
    }
    if has_device && enabled {
        parts = parts
            .push(
                container(
                    row![
                        space().width(INSET - 1.0),
                        tracked("Other networks", typography::OVERLINE.size(12.0, 16.0))
                            .color(theme::muted()),
                    ]
                    .align_y(Alignment::Center),
                )
                .height(LIST_HEADING),
            )
            .push(space().height(UNDER_LIST_HEADING));
    }
    if let Some(name) = &state.naming {
        parts = parts.push(naming(state, name)).push(space().height(ROW_GAP));
    }
    let (tall, room) = layout(state, available(screen, reserved));
    parts = parts.push(list(state, room));
    if let Some((words, failed)) = note(state) {
        parts = parts.push(
            container(
                label(words.to_owned(), typography::SMALL.size(12.0, 16.0))
                    .color(if failed { theme::warning() } else { theme::muted() })
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .height(NOTE)
            .padding(Padding {
                left: 10.5,
                right: 10.5,
                top: 8.0,
                bottom: 0.0,
            })
            .clip(true),
        );
    }
    let link = |id: &'static str,
                words: &'static str,
                message: Option<Message>,
                underlined: bool|
     -> Element<'a, Message> {
        let colour = if underlined {
            theme::accent_soft()
        } else {
            theme::body()
        };
        let words = label(
            words,
            typography::BODY.size(13.0, if underlined { 15.0 } else { 18.0 }),
        )
        .color(colour)
        .wrapping(Wrapping::None);
        let content: Element<'a, Message> = if underlined {
            column![
                words,
                container(space())
                    .width(Length::Fill)
                    .height(1)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(colour)),
                        ..container::Style::default()
                    }),
            ]
            .width(Length::Shrink)
            .into()
        } else {
            words.into()
        };
        pressable(content)
            .id(id)
            .height(28)
            .padding(Padding::from([0.0, 5.0]))
            .align_y(Vertical::Center)
            .on_press_maybe(message)
            .style(|status| {
                if status.hovered || status.pressed {
                    Appearance::filled(over(6), 8.0)
                } else {
                    Appearance::clear(8.0)
                }
            })
            .into()
    };
    let footer = container(
        row![
            space().width(5.5),
            link(
                JOIN_ID,
                "Join other network...",
                (has_device && enabled && state.busy.is_none()).then_some(Message::WifiJoinOther),
                false
            ),
            space().width(Length::Fill),
            link(SETTINGS_ID, "Network settings", Some(Message::WifiSettings), true),
        ]
        .align_y(Alignment::Start),
    )
    .height(FOOTER - 1.0)
    .padding(Padding {
        top: 9.5,
        ..Padding::ZERO
    });
    parts = parts
        .push(space().height(UNDER_LIST))
        .push(
            container(space())
                .width(Length::Fill)
                .height(1)
                .style(|_| container::Style {
                    background: Some(Background::Color(over(7))),
                    ..container::Style::default()
                }),
        )
        .push(footer);

    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let panel = container(parts)
        .width(WIDTH)
        .height(tall)
        .padding(Padding {
            top: TOP,
            right: EDGE,
            bottom: 0.0,
            left: EDGE,
        })
        .clip(true)
        .style(move |_| panel(fill, over(12), CORNER));
    let panel = cast(panel, tokens::shadow::POPUP, CORNER);

    let (left, top) = place(screen, taskbar, reserved, state.button, tall);
    // A press beside the picker closes it; one on it does not reach what is behind.
    let beside =
        mouse_area(container(space()).width(Length::Fill).height(Length::Fill)).on_press(Message::CloseWifi);
    // The shadow falls on what is behind the picker, not on the taskbar it stands above.
    let taskbar_above = match taskbar {
        TaskbarPosition::Top => reserved,
        TaskbarPosition::Bottom => 0.0,
    };
    let room = container(opaque(panel))
        .padding(Padding {
            top: (top - taskbar_above).max(0.0),
            left,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height((screen.height - reserved).max(0.0))
        .clip(true);
    stack![beside, column![space().height(taskbar_above), room]].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, security: &str) -> Network {
        Network {
            ssid: name.to_owned(),
            security: security.to_owned(),
            signal: 60,
            ..Network::default()
        }
    }

    /// The picker of screenshot 24: connected, four others, the first opened.
    fn like_the_reference() -> WifiPicker {
        WifiPicker {
            wifi: Some(Wifi {
                device: Some("wlan0".to_owned()),
                enabled: true,
                connected: Some(network("a", "WPA2")),
                others: vec![
                    network("b", "WPA2"),
                    network("c", "WPA2"),
                    network("d", ""),
                    network("e", "WPA2"),
                ],
                ..Wifi::default()
            }),
            chosen: Some("b".to_owned()),
            ..WifiPicker::default()
        }
    }

    #[test]
    fn the_panel_is_as_high_as_what_it_shows() {
        // Screenshot 24: 566 from 242 to 808, on a screen 900 high with the taskbar's 76.
        let state = like_the_reference();
        assert!((height(&state) - 566.0).abs() < 0.6, "{}", height(&state));
        let screen = Size::new(1440.0, 900.0);
        assert_eq!(
            place(screen, TaskbarPosition::Bottom, 76.0, 1293.0, 566.0),
            (910.0, 242.0)
        );
        // Below a taskbar at the top; never beyond the screen's sides.
        assert_eq!(place(screen, TaskbarPosition::Top, 76.0, 1293.0, 566.0).1, 92.0);
        assert_eq!(place(screen, TaskbarPosition::Bottom, 76.0, 100.0, 566.0).0, 16.0);
        assert_eq!(
            place(screen, TaskbarPosition::Bottom, 76.0, 2000.0, 566.0).0,
            1044.0
        );

        // Without a connection and with nothing opened it is lower; with more networks
        // than the list shows, no higher than with as many as it shows.
        let mut plain = like_the_reference();
        plain.chosen = None;
        plain.wifi.as_mut().unwrap().connected = None;
        assert!(height(&plain) < height(&state) - 200.0);
        let many = |count: usize| {
            let mut state = like_the_reference();
            state.chosen = None;
            state.wifi.as_mut().unwrap().others = (0..count).map(|n| network(&n.to_string(), "")).collect();
            height(&state)
        };
        assert_eq!(many(WifiPicker::ROWS), many(40));
        assert!(many(2) < many(3));
        // Whole pixels: four rows and no opened one come to 473.5.
        assert_eq!(height(&plain).fract(), 0.0);
    }

    #[test]
    fn on_a_low_screen_the_list_gives_up_rows() {
        let mut state = like_the_reference();
        state.wifi.as_mut().unwrap().others = (0..9).map(|n| network(&n.to_string(), "WPA2")).collect();
        state.naming = Some(String::new());
        state.problem = Some("The password was not accepted.".to_owned());
        let tall = height(&state);
        // 768 high with the taskbar's 76: 660 for the panel.
        let room = available(Size::new(1366.0, 768.0), 76.0);
        assert_eq!(room, 660.0);
        assert!(tall > room);
        let (fitted, list) = layout(&state, room);
        assert!(fitted <= room, "{fitted}");
        assert!(list < list_content(&state) && list >= ROW);
        // On a screen where it fits, nothing is given up.
        assert_eq!(layout(&state, 2000.0).0, tall);
    }

    #[test]
    fn the_keyboard_goes_round_and_the_list_follows_it() {
        let found = Found {
            ids: (0..4).map(row_id).collect(),
            bounds: (0..4)
                .map(|n| {
                    Rectangle::new(
                        iced::Point::new(0.0, 100.0 + n as f32 * 45.0),
                        Size::new(300.0, 40.0),
                    )
                })
                .collect(),
            focused: Some(3),
            list: Some((
                Rectangle::new(iced::Point::new(0.0, 100.0), Size::new(300.0, 90.0)),
                Rectangle::new(iced::Point::new(0.0, 100.0), Size::new(300.0, 175.0)),
                Vector::new(0.0, 0.0),
            )),
        };
        assert_eq!(next_focus(&found, true), Some(0));
        assert_eq!(next_focus(&found, false), Some(2));
        assert_eq!(next_focus(&Found::default(), true), None);
        // Seen already; below the room; above it once scrolled down.
        assert_eq!(scroll_into_view(&found, 1), None);
        assert_eq!(scroll_into_view(&found, 3), Some(135.0 + 40.0 - 90.0));
        let scrolled = Found {
            list: found
                .list
                .map(|(room, content, _)| (room, content, Vector::new(0.0, 85.0))),
            ..found
        };
        assert_eq!(scroll_into_view(&scrolled, 0), Some(0.0));
    }

    #[test]
    fn what_stands_in_the_lists_place() {
        let says = |wifi: Option<Wifi>| match listing(&WifiPicker {
            wifi,
            ..WifiPicker::default()
        }) {
            Listing::Saying(words) => words,
            Listing::Networks(_) => "networks",
        };
        assert_eq!(says(None), "Looking for networks…");
        assert_eq!(says(Some(Wifi::default())), "This computer has no Wi-Fi.");
        let device = Wifi {
            device: Some("wlan0".to_owned()),
            ..Wifi::default()
        };
        assert_eq!(says(Some(device.clone())), "Wi-Fi is off.");
        assert_eq!(
            says(Some(Wifi {
                enabled: true,
                ..device.clone()
            })),
            "No other network is in reach."
        );
        assert_eq!(
            says(Some(Wifi {
                problem: Some("NetworkManager is not running.".to_owned()),
                ..Wifi::default()
            })),
            "The networks cannot be read."
        );
        assert_eq!(
            says(Some(Wifi {
                enabled: true,
                others: vec![network("b", "")],
                ..device
            })),
            "networks"
        );
    }
}
