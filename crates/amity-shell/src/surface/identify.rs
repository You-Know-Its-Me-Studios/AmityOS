//! A display's number, shown on it for three seconds when Settings > Displays asks to
//! identify the displays (design screenshot 30's "Identify displays"): the number of the
//! display's tile in Settings, large, on glass in the middle of the display.

use amity_ui::{surfaces::panel, text::label, theme, tokens::typography};
use iced::{widget::container, Element, Length};

use crate::app::Message;

/// The side of the square it stands in.
pub const SIZE: f32 = 180.0;

pub fn view<'a>(number: u32) -> Element<'a, Message> {
    container(label(number.to_string(), typography::DISPLAY.size(96.0, 110.0)).color(theme::text()))
        .width(Length::Fill)
        .height(Length::Fill)
        .center(Length::Fill)
        .style(|_| panel(theme::glass(), theme::control_border(), 36.0))
        .into()
}
