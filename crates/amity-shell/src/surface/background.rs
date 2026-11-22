//! The desktop: wallpaper and desktop items (design screenshot 01).

use amity_ui::{
    pressable::{pressable, Appearance},
    text::label,
    theme,
    tokens::{radius, typography, veil},
};
use iced::{
    alignment::Horizontal,
    widget::{column, container, image, mouse_area, pin, space, stack, text::Wrapping, Stack},
    Alignment, Background, Color, ContentFit, Element, Length, Padding,
};

use super::taskbar::picture;
use crate::{
    app::Message,
    model::{DesktopItem, Dim},
};

/// Side of a desktop item's cell.
pub const CELL: f32 = 104.0;
/// Distance between the columns of cells.
pub const COLUMN_PITCH: f32 = 112.0;
/// Distance of the first cell from the top and left edges of the screen.
pub const MARGIN: f32 = 20.0;

/// What is behind the desktop's items.
#[derive(Clone, Debug)]
pub enum Backdrop {
    Image(image::Handle),
    Color(Color),
}

/// Characters of a label that fit on one line of a cell (13 px text in 96 px).
const LABEL_LINE: usize = 13;

/// Where item `index` sits: column by column, `rows` items per column.
pub fn cell_position(index: usize, rows: usize) -> (f32, f32) {
    let rows = rows.max(1);
    let (column, row) = (index / rows, index % rows);
    (MARGIN + column as f32 * COLUMN_PITCH, MARGIN + row as f32 * CELL)
}

/// How many items fit in a column on a screen whose work area is `height` high.
pub fn rows_for(height: f32) -> usize {
    (((height - MARGIN) / CELL).floor() as usize).max(1)
}

/// How many columns of items fit on a screen `width` wide, each whole.
pub fn columns_for(width: f32) -> usize {
    (((width - MARGIN - CELL) / COLUMN_PITCH).floor().max(0.0) as usize) + 1
}

fn cell<'a>(item: &'a DesktopItem, index: usize, icon_scale: f32) -> Element<'a, Message> {
    // A label of two lines leaves less room: the picture gives way, as in the reference.
    let two_lines = item.name.chars().count() > LABEL_LINE;
    let side = (if two_lines { 44.0 } else { 48.0 } * icon_scale)
        .round()
        .min(56.0);
    let name = label(item.name.clone(), typography::SMALL.weight(500).size(13.0, 16.0))
        .color(theme::text())
        .width(Length::Fill)
        .align_x(Horizontal::Center)
        .wrapping(Wrapping::Word);
    let selected = item.selected;
    pressable(
        column![picture(&item.picture, side), space().height(8), name]
            .align_x(Alignment::Center)
            .width(Length::Fill),
    )
    .width(CELL)
    .height(CELL)
    .padding(Padding {
        top: 10.0,
        right: 4.0,
        bottom: 4.0,
        left: 4.0,
    })
    .align_y(iced::alignment::Vertical::Top)
    .on_press(Message::DesktopItemPressed(index))
    .style(move |status| {
        if selected {
            let fill = theme::selection();
            let edge = theme::over(theme::tinted(theme::accent().soft(), 34), fill);
            Appearance::filled(fill, radius::TILE).border(edge, 1.0)
        } else if status.hovered {
            Appearance::filled(theme::hover_fill(), radius::TILE)
        } else {
            Appearance::clear(radius::TILE)
        }
    })
    .into()
}

/// The background surface of one screen. `top_inset` keeps the items clear of a taskbar
/// at the top of the screen.
pub fn view<'a>(
    backdrop: &Backdrop,
    items: &'a [DesktopItem],
    rows: usize,
    dim: Dim,
    icon_scale: f32,
    top_inset: f32,
) -> Element<'a, Message> {
    let backdrop: Element<'a, Message> = match backdrop {
        Backdrop::Image(handle) => image(handle.clone())
            .content_fit(ContentFit::Cover)
            .filter_method(image::FilterMethod::Linear)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        Backdrop::Color(color) => {
            let color = *color;
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    ..container::Style::default()
                })
                .into()
        }
    };

    // A press beside the items takes the selection away.
    // A secondary press there opens the desktop's menu where it was.
    let mut layers: Stack<'a, Message> =
        stack![pressable(mouse_area(backdrop).on_press(Message::DesktopPressed))
            .skip_focus()
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| Appearance::clear(0.0))
            .on_secondary_press_at(|_, point| Message::DesktopMenu(point))];
    let veil = match dim {
        Dim::None => None,
        Dim::Dialog => Some(veil::DIALOG),
        Dim::Crash => Some(veil::CRASH),
        Dim::Window => Some(veil::WINDOW),
    };
    if let Some(veil) = veil {
        layers = layers.push(
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(theme::color(veil))),
                    ..container::Style::default()
                }),
        );
    }
    for (index, item) in items.iter().enumerate() {
        let (x, y) = cell_position(index, rows);
        layers = layers.push(pin(cell(item, index, icon_scale)).x(x).y(y + top_inset));
    }
    layers.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_fill_column_by_column() {
        assert_eq!(cell_position(0, 6), (20.0, 20.0));
        assert_eq!(cell_position(1, 6), (20.0, 124.0));
        assert_eq!(cell_position(5, 6), (20.0, 540.0));
        assert_eq!(cell_position(6, 6), (132.0, 20.0));
        // A column never has zero rows.
        assert_eq!(cell_position(2, 0), (244.0, 20.0));
    }

    #[test]
    fn a_work_area_of_824_holds_seven_rows() {
        assert_eq!(rows_for(824.0), 7);
        assert_eq!(rows_for(50.0), 1);
        // Twelve whole columns on a screen 1440 wide: the twelfth ends at 1356.
        assert_eq!(columns_for(1440.0), 12);
        assert_eq!(cell_position(11 * 7, 7).0 + CELL, 1356.0);
        assert_eq!(columns_for(124.0), 1);
        assert_eq!(columns_for(10.0), 1);
    }
}
