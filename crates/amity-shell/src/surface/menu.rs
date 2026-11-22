//! The shell's menus (design screenshot 20): the desktop's, opened by a secondary press
//! beside its items, and a taskbar button's, opened by a secondary press on it. A menu is
//! glass with rows of 34, 35 apart, a heading in capitals, lines between groups, and
//! destructive rows in red. It stands where it was asked for, inside the screen; a press
//! beside it, Escape or a choice closes it. Up and Down go through its rows, Enter
//! chooses, and the keys a row shows choose it too.

use std::path::PathBuf;

use amity_ui::{
    icon::{emblem, icon, Icon},
    pressable::{pressable, Appearance},
    shadow::cast,
    surfaces::panel,
    text::label,
    theme,
    tokens::{self, typography},
};
use iced::{
    alignment::Vertical,
    widget::{column, container, mouse_area, opaque, row, space, stack, text::Wrapping, Column},
    Alignment, Color, Element, Length, Padding, Point, Size,
};

use crate::app::Message;

/// A row, the space between rows, and from the panel's edge to its rows.
pub const ROW: f32 = 34.0;
const ROW_GAP: f32 = 1.0;
const PADDING: f32 = 7.0;
pub const CORNER: f32 = 14.0;
const ROW_CORNER: f32 = 8.0;
/// The heading's room above the first row (its capitals 9 below its top).
const HEADING: f32 = 24.0;
/// A line between groups: 1 high, 5 under the row above (6 with the gap), as far over
/// the row below, 6 in from the rows' edges.
const LINE: f32 = 11.0;
/// From a row's left edge to its symbol, and to its words with and without a symbol.
const SYMBOL_LEFT: f32 = 10.0;
const SYMBOL: f32 = 16.0;
const WORDS_WITH_SYMBOL: f32 = 37.0;
const WORDS_LEFT: f32 = 10.5;
/// The keys' right edge from the row's.
const KEYS_RIGHT: f32 = 10.5;
/// The glass of a menu: nearly opaque.
const PANEL: Color = Color::from_rgb(15.0 / 255.0, 13.0 / 255.0, 38.0 / 255.0);
const PANEL_OPACITY: f32 = 0.97;
/// The words of what cannot be undone (red 300 of the palette).
const DESTRUCTIVE: Color = Color::from_rgb(0xFC as f32 / 255.0, 0xA5 as f32 / 255.0, 0xA5 as f32 / 255.0);
/// The widths of the desktop's menu and a taskbar button's.
pub const DESKTOP_WIDTH: f32 = 260.0;
pub const TASKBAR_WIDTH: f32 = 280.0;
/// A taskbar button's menu stands this far left of the button and this far from the bar.
pub const TASKBAR_LEFT: f32 = 4.0;
pub const TASKBAR_GAP: f32 = 12.0;

/// What a row of a menu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    NewFolder,
    NewFile,
    TerminalHere,
    TidyDesktop,
    ChangeWallpaper,
    DisplaySettings,
    /// Opens a recent file with the application whose menu it is (its desktop file's id).
    OpenRecent(PathBuf, String),
    NewWindow(String),
    TogglePin(String),
    CloseAll(String),
    /// Shows another workspace (a Space).
    SwitchSpace(u64),
    WorkspaceSettings,
}

/// The keys a row shows, as the menu takes them while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub shift: bool,
    /// The key, as iced names a character key ("n", "`").
    pub key: &'static str,
}

impl Keys {
    pub const fn ctrl(key: &'static str) -> Keys {
        Keys {
            ctrl: true,
            shift: false,
            key,
        }
    }

    pub const fn ctrl_shift(key: &'static str) -> Keys {
        Keys {
            ctrl: true,
            shift: true,
            key,
        }
    }

    /// "Ctrl Shift N"
    pub fn words(&self) -> String {
        let mut words = Vec::new();
        if self.ctrl {
            words.push("Ctrl".to_owned());
        }
        if self.shift {
            words.push("Shift".to_owned());
        }
        words.push(self.key.to_uppercase());
        words.join(" ")
    }
}

/// A row of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(&'static str),
    Item {
        symbol: Option<Icon>,
        /// Amity's emblem in place of a symbol.
        emblem: bool,
        label: String,
        keys: Option<Keys>,
        destructive: bool,
        choice: Choice,
    },
    /// A recent file: its name in the code face, and the project or folder it is in at
    /// the right.
    File {
        name: String,
        place: String,
        choice: Choice,
    },
    Line,
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Heading(_) => HEADING,
            Row::Line => LINE,
            _ => ROW,
        }
    }

    pub fn choice(&self) -> Option<&Choice> {
        match self {
            Row::Item { choice, .. } | Row::File { choice, .. } => Some(choice),
            _ => None,
        }
    }
}

/// A menu that is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub rows: Vec<Row>,
    /// The point it opens from: the press (its top left there), or for a taskbar
    /// button's, the corner of the bar it stands on (`above`: its bottom left there).
    pub at: Point,
    pub width: f32,
    pub above: bool,
    /// The row the keyboard is on.
    pub highlighted: Option<usize>,
}

impl Menu {
    pub fn height(&self) -> f32 {
        let rows: f32 = self.rows.iter().map(Row::height).sum();
        rows + ROW_GAP * self.rows.len().saturating_sub(1) as f32 + PADDING * 2.0
    }

    /// Where the panel stands on a screen of `screen`: inside it, with 8 to spare.
    pub fn place(&self, screen: Size) -> (f32, f32) {
        let height = self.height();
        let left = self.at.x.min(screen.width - 8.0 - self.width).max(8.0);
        let top = if self.above || self.at.y + height > screen.height - 8.0 {
            // Above its point, when it is asked to or there is no room below.
            self.at.y - height
        } else {
            self.at.y
        };
        (
            left.round(),
            top.min(screen.height - 8.0 - height).max(8.0).round(),
        )
    }

    /// The rows that can be chosen, by their places in `rows`.
    fn choosable(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.choice().is_some())
            .map(|(at, _)| at)
            .collect()
    }

    /// The keyboard goes to the next row that can be chosen (or the one before).
    pub fn step(&mut self, forward: bool) {
        let choosable = self.choosable();
        if choosable.is_empty() {
            return;
        }
        let at = match self
            .highlighted
            .and_then(|row| choosable.iter().position(|&at| at == row))
        {
            None if forward => 0,
            None => choosable.len() - 1,
            Some(at) if forward => (at + 1) % choosable.len(),
            Some(at) => (at + choosable.len() - 1) % choosable.len(),
        };
        self.highlighted = Some(choosable[at]);
    }

    pub fn highlighted_choice(&self) -> Option<Choice> {
        self.rows.get(self.highlighted?)?.choice().cloned()
    }

    /// The choice of the row that shows these keys.
    pub fn choice_of_keys(&self, ctrl: bool, shift: bool, key: &str) -> Option<Choice> {
        self.rows.iter().find_map(|row| match row {
            Row::Item {
                keys: Some(keys),
                choice,
                ..
            } if keys.ctrl == ctrl && keys.shift == shift && keys.key.eq_ignore_ascii_case(key) => {
                Some(choice.clone())
            }
            _ => None,
        })
    }
}

/// How a row looks: lit while the pointer or the keyboard is on it.
fn row_style(lit: bool) -> impl Fn(amity_ui::pressable::Status) -> Appearance {
    move |status| {
        if lit || status.hovered || status.pressed {
            Appearance::filled(theme::selection_strong(), ROW_CORNER)
        } else {
            Appearance::clear(ROW_CORNER)
        }
    }
}

fn row_view(row: &Row, at: usize, highlighted: Option<usize>) -> Element<'_, Message> {
    let lit = highlighted == Some(at);
    match row {
        Row::Heading(words) => container(
            label(
                words.to_uppercase(),
                typography::LABEL.weight(500).size(12.0, 16.0),
            )
            .color(theme::muted())
            .wrapping(Wrapping::None),
        )
        .height(HEADING)
        .padding(Padding {
            left: WORDS_LEFT,
            top: 5.0,
            ..Padding::ZERO
        })
        .into(),
        Row::Line => {
            container(
                container(space())
                    .width(Length::Fill)
                    .height(1)
                    .style(|_| container::Style {
                        background: Some(iced::Background::Color(theme::separator())),
                        ..container::Style::default()
                    }),
            )
            .width(Length::Fill)
            .height(LINE)
            .padding(Padding {
                top: 5.0,
                left: 6.0,
                right: 6.0,
                bottom: 0.0,
            })
            .into()
        }
        Row::Item {
            symbol,
            emblem: amity,
            label: words,
            keys,
            destructive,
            choice,
        } => {
            let colour = if *destructive { DESTRUCTIVE } else { theme::text() };
            let mut content = row![].align_y(Alignment::Center);
            let has_symbol = *amity || symbol.is_some();
            if *amity {
                content = content.push(container(emblem(14.5)).width(SYMBOL).center_x(SYMBOL));
            } else if let Some(symbol) = symbol {
                content = content.push(icon(*symbol, SYMBOL, theme::accent_soft()));
            }
            if has_symbol {
                content = content.push(space().width(WORDS_WITH_SYMBOL - SYMBOL_LEFT - SYMBOL));
            }
            content = content
                .push(
                    label(words.clone(), typography::BODY.size(14.0, 20.0))
                        .color(colour)
                        .wrapping(Wrapping::None),
                )
                .push(space().width(Length::Fill));
            if let Some(keys) = keys {
                content = content.push(
                    label(keys.words(), typography::SMALL.weight(400).size(12.0, 16.0))
                        .color(theme::muted())
                        .wrapping(Wrapping::None),
                );
            }
            pressable(content)
                .width(Length::Fill)
                .height(ROW)
                .padding(Padding {
                    left: if has_symbol { SYMBOL_LEFT } else { WORDS_LEFT },
                    right: KEYS_RIGHT,
                    ..Padding::ZERO
                })
                .on_press(Message::MenuChose(choice.clone()))
                .style(row_style(lit))
                .into()
        }
        Row::File { name, place, choice } => pressable(
            row![
                label(name.clone(), typography::CODE.size(13.0, 18.0))
                    .color(theme::text())
                    .wrapping(Wrapping::None),
                space().width(Length::Fill),
                space().width(12),
                label(place.clone(), typography::SMALL.weight(400).size(12.0, 16.0))
                    .color(theme::muted())
                    .wrapping(Wrapping::None),
            ]
            .align_y(Alignment::Center)
            .clip(true),
        )
        .width(Length::Fill)
        .height(ROW)
        .padding(Padding {
            left: WORDS_LEFT,
            right: KEYS_RIGHT,
            ..Padding::ZERO
        })
        .on_press(Message::MenuChose(choice.clone()))
        .style(row_style(lit))
        .into(),
    }
}

/// The menu on a surface that covers the screen (`screen`): a press beside it closes it.
pub fn view(menu: &Menu, screen: Size) -> Element<'_, Message> {
    let mut rows: Column<'_, Message> = column![].spacing(ROW_GAP);
    for (at, row) in menu.rows.iter().enumerate() {
        rows = rows.push(row_view(row, at, menu.highlighted));
    }
    let fill = Color {
        a: PANEL_OPACITY,
        ..PANEL
    };
    let border = theme::tinted(tokens::text::TEXT, 12);
    let panel = cast(
        container(rows)
            .width(menu.width)
            .height(menu.height())
            .padding(PADDING)
            .style(move |_| panel(fill, border, CORNER)),
        tokens::shadow::MENU,
        CORNER,
    );
    let (left, top) = menu.place(screen);
    let beside = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseMenu)
        .on_right_press(Message::CloseMenu);
    stack![
        beside,
        container(opaque(panel))
            .padding(Padding {
                top,
                left,
                ..Padding::ZERO
            })
            .align_y(Vertical::Top),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(choice: Choice, keys: Option<Keys>) -> Row {
        Row::Item {
            symbol: None,
            emblem: false,
            label: String::new(),
            keys,
            destructive: false,
            choice,
        }
    }

    #[test]
    fn the_desktops_menu_is_as_high_as_the_references() {
        // The reference's desktop menu: a heading, three rows, a line, a row, a line and
        // two rows, 272 high.
        let menu = Menu {
            rows: vec![
                Row::Heading("Desktop"),
                item(Choice::NewFolder, None),
                item(Choice::NewFile, None),
                item(Choice::TerminalHere, None),
                Row::Line,
                item(Choice::TidyDesktop, None),
                Row::Line,
                item(Choice::ChangeWallpaper, None),
                item(Choice::DisplaySettings, None),
            ],
            at: Point::new(320.0, 120.0),
            width: DESKTOP_WIDTH,
            above: false,
            highlighted: None,
        };
        assert_eq!(menu.height(), 272.0);
        assert_eq!(menu.place(Size::new(1440.0, 900.0)), (320.0, 120.0));
    }

    #[test]
    fn a_menu_stands_inside_the_screen_and_the_keyboard_skips_what_cannot_be_chosen() {
        let mut menu = Menu {
            rows: vec![
                Row::Heading("Desktop"),
                item(Choice::NewFolder, Some(Keys::ctrl_shift("n"))),
                Row::Line,
                item(Choice::ChangeWallpaper, None),
            ],
            at: Point::new(1400.0, 880.0),
            width: DESKTOP_WIDTH,
            above: false,
            highlighted: None,
        };
        let screen = Size::new(1440.0, 900.0);
        let (left, top) = menu.place(screen);
        assert_eq!(left, 1440.0 - 8.0 - DESKTOP_WIDTH);
        assert_eq!(top, (880.0 - menu.height()).round());
        menu.step(true);
        assert_eq!(menu.highlighted_choice(), Some(Choice::NewFolder));
        menu.step(true);
        assert_eq!(menu.highlighted_choice(), Some(Choice::ChangeWallpaper));
        menu.step(true);
        assert_eq!(menu.highlighted_choice(), Some(Choice::NewFolder));
        menu.step(false);
        assert_eq!(menu.highlighted_choice(), Some(Choice::ChangeWallpaper));
        assert_eq!(menu.choice_of_keys(true, true, "N"), Some(Choice::NewFolder));
        assert_eq!(menu.choice_of_keys(true, false, "n"), None);
        assert_eq!(Keys::ctrl_shift("n").words(), "Ctrl Shift N");
    }
}
