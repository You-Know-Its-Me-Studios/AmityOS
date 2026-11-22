//! Markdown in the Editor (design screenshot 19): the colours of the source, and the
//! preview beside it, read with pulldown-cmark (CommonMark, with task lists and
//! strikethrough).

use std::ops::Range;

use amity_ui::{
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    text::font,
    theme,
    tokens::{typography, TypeStyle},
};
use iced::{
    advanced::text::highlighter::{Format, Highlighter},
    widget::{column, container, rich_text, row, space, span, text::Span as TextSpan},
    Alignment, Background, Border, Color, Element, Length, Padding,
};

/// The colours measured on screenshot 19.
pub mod colour {
    use iced::Color;
    /// Headings of the first level in the source.
    pub const TITLE: Color = Color::from_rgb8(0xC0, 0x84, 0xFC);
    /// Other headings in the source.
    pub const HEADING: Color = Color::from_rgb8(0x93, 0xC5, 0xFD);
    /// List items, selected text, and the text of the preview.
    pub const BRIGHT: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
    /// Code in the source.
    pub const CODE: Color = Color::from_rgb8(0xF0, 0xAB, 0xFC);
}

/// What a part of a line of source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Title,
    Heading,
    Item,
    Text,
    Quote,
    Code,
    /// A file that is not Markdown.
    Plain,
    Selected,
}

impl Kind {
    pub fn color(self) -> Color {
        match self {
            Kind::Title => colour::TITLE,
            Kind::Heading => colour::HEADING,
            Kind::Item | Kind::Plain | Kind::Selected => colour::BRIGHT,
            Kind::Text | Kind::Quote => theme::muted(),
            Kind::Code => colour::CODE,
        }
    }
}

/// How the source is coloured: as Markdown or not, and the selection (its text stands
/// out from the paragraph's, as on screenshot 19): from and to, as line and byte column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub markdown: bool,
    pub selection: Option<((usize, usize), (usize, usize))>,
}

/// Colours the source a line at a time. Whether a line is inside a fenced code block
/// depends on the lines before it, which is kept per line.
pub struct Source {
    settings: Settings,
    line: usize,
    /// Whether each line starts inside a fenced code block.
    fenced: Vec<bool>,
}

impl Highlighter for Source {
    type Settings = Settings;
    type Highlight = Kind;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Kind)>;

    fn new(settings: &Settings) -> Source {
        Source {
            settings: settings.clone(),
            line: 0,
            fenced: vec![false],
        }
    }

    fn update(&mut self, settings: &Settings) {
        self.settings = settings.clone();
        // Everything is coloured again.
        self.line = 0;
        self.fenced.truncate(1);
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
        self.fenced.truncate(self.line + 1);
    }

    fn highlight_line(&mut self, text: &str) -> Self::Iterator<'_> {
        let line = self.line;
        while self.fenced.len() <= line {
            self.fenced.push(false);
        }
        let inside = self.fenced[line];
        let (kind, after) = if self.settings.markdown {
            line_kind(text, inside)
        } else {
            (Kind::Plain, false)
        };
        self.fenced.truncate(line + 1);
        self.fenced.push(after);
        self.line += 1;

        let mut parts = vec![(0..text.len(), kind)];
        if let Some(((from_line, from), (to_line, to))) = self.settings.selection {
            if (from_line..=to_line).contains(&line) && kind != Kind::Title && kind != Kind::Heading {
                let start = if line == from_line {
                    from.min(text.len())
                } else {
                    0
                };
                let end = if line == to_line {
                    to.min(text.len())
                } else {
                    text.len()
                };
                if start < end {
                    parts = vec![
                        (0..start, kind),
                        (start..end, Kind::Selected),
                        (end..text.len(), kind),
                    ];
                    parts.retain(|(range, _)| !range.is_empty());
                }
            }
        }
        parts.into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

/// The kind of a line of Markdown, and whether the next line is inside a fenced code block.
fn line_kind(text: &str, fenced: bool) -> (Kind, bool) {
    let trimmed = text.trim_start();
    let fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
    if fence {
        return (Kind::Code, !fenced);
    }
    if fenced {
        return (Kind::Code, true);
    }
    let indent = text.len() - trimmed.len();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if indent < 4
        && (1..=6).contains(&hashes)
        && trimmed[hashes..].chars().next().is_none_or(char::is_whitespace)
    {
        return (if hashes == 1 { Kind::Title } else { Kind::Heading }, false);
    }
    if trimmed.starts_with('>') {
        return (Kind::Quote, false);
    }
    let bullet = ["- ", "* ", "+ "]
        .iter()
        .any(|marker| trimmed.starts_with(marker))
        || ["-", "*", "+"].contains(&trimmed);
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let numbered = (1..10).contains(&digits)
        && (trimmed[digits..].starts_with(". ") || trimmed[digits..].starts_with(") "));
    if bullet || numbered {
        return (Kind::Item, false);
    }
    if indent >= 4 && !trimmed.is_empty() {
        return (Kind::Code, false);
    }
    (Kind::Text, false)
}

/// The colour of a part of the source.
pub fn format(kind: &Kind, _theme: &iced::Theme) -> Format<iced::Font> {
    Format {
        color: Some(kind.color()),
        font: None,
    }
}

pub use amity_markdown::{parse, Block, Marker, Span};

/// The type styles of the preview, measured on screenshot 19.
const TITLE: TypeStyle = typography::DISPLAY;
const HEADING: TypeStyle = typography::DISPLAY.size(20.0, 28.0);
const MINOR: TypeStyle = typography::DISPLAY.size(17.0, 24.0);
const TEXT: TypeStyle = typography::BODY.size(16.0, 25.0);
const ITEM: TypeStyle = typography::BODY.size(16.0, 27.0);
const CODE: TypeStyle = typography::CODE.size(13.0, 20.0);

/// The space above a block that follows `before`.
fn space_above(block: &Block, before: Option<&Block>) -> f32 {
    match (before, block) {
        (None, _) => 0.0,
        (Some(Block::Item { .. }), Block::Item { .. }) => 0.0,
        (Some(Block::Heading { .. }), Block::Item { .. } | Block::Paragraph(_)) => 12.5,
        (Some(_), Block::Heading { level: 1, .. }) => 24.0,
        (Some(_), Block::Heading { .. }) => 20.0,
        (Some(Block::Heading { .. }), _) => 10.0,
        (Some(Block::Paragraph(_)), Block::Item { .. }) => 10.5,
        _ => 14.0,
    }
}

/// The preview of Markdown: a press on a task's box ticks it off in the source.
pub fn view<'a, Message: Clone + 'a>(
    blocks: &'a [Block],
    on_toggle: impl Fn(usize) -> Message + 'a,
    on_link: impl Fn(String) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let mut page = column![].width(Length::Fill);
    let mut before = None;
    for block in blocks {
        let gap = space_above(block, before);
        before = Some(block);
        let element: Element<'a, Message> = match block {
            Block::Heading { level, spans } => {
                let (style, color) = match level {
                    1 => (TITLE, theme::text()),
                    2 => (HEADING, theme::accent_soft()),
                    _ => (MINOR, theme::text()),
                };
                runs(spans, style, color, false, on_link.clone())
            }
            Block::Paragraph(spans) => runs(spans, TEXT, colour::BRIGHT, false, on_link.clone()),
            Block::Quote(spans) => row![
                container(space().width(3).height(Length::Fill)).style(|_| container::Style {
                    background: Some(Background::Color(theme::tinted(
                        amity_ui::tokens::accent::VIOLET_SOFT,
                        45
                    ))),
                    border: Border::default().rounded(2),
                    ..container::Style::default()
                }),
                runs(spans, TEXT, theme::muted(), false, on_link.clone()),
            ]
            .spacing(14)
            .height(Length::Shrink)
            .into(),
            Block::Item { depth, marker, spans } => {
                let done = matches!(marker, Marker::Task { done: true, .. });
                let lead: Element<'a, Message> = match marker {
                    Marker::Task { done, line } => checkbox(*done, on_toggle(*line)),
                    Marker::Bullet => container(amity_ui::text::label("•", ITEM).color(theme::muted()))
                        .width(16)
                        .center_x(16)
                        .into(),
                    Marker::Number(number) => amity_ui::text::label(format!("{number}."), ITEM)
                        .color(theme::muted())
                        .into(),
                };
                let color = if done { theme::muted() } else { colour::BRIGHT };
                row![lead, runs(spans, ITEM, color, done, on_link.clone())]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .padding(Padding {
                        left: 24.0 * *depth as f32,
                        ..Padding::ZERO
                    })
                    .into()
            }
            Block::Code { text, .. } => {
                container(amity_ui::text::label(text.clone(), CODE).color(colour::BRIGHT))
                    .width(Length::Fill)
                    .padding(12)
                    .style(|_| container::Style {
                        background: Some(Background::Color(theme::ground())),
                        border: Border::default().rounded(8),
                        ..container::Style::default()
                    })
                    .into()
            }
            Block::Rule => amity_ui::surfaces::separator().into(),
        };
        page = page.push(container(element).padding(Padding {
            top: gap,
            ..Padding::ZERO
        }));
    }
    page.into()
}

/// A task's box: ticked, in the accent, or empty.
fn checkbox<'a, Message: Clone + 'a>(done: bool, on_press: Message) -> Element<'a, Message> {
    let mark: Element<'a, Message> = if done {
        icon(Icon::Check, 12.0, theme::on_accent()).into()
    } else {
        space().into()
    };
    pressable(mark)
        .width(16)
        .height(16)
        .center()
        .on_press(on_press)
        .style(move |status| {
            if done {
                Appearance::filled(theme::accent_color(), 4.0)
            } else {
                let edge = if status.hovered {
                    theme::body()
                } else {
                    theme::color(amity_ui::tokens::text::MUTED)
                };
                Appearance::clear(4.0).border(Color { a: 0.75, ..edge }, 1.5)
            }
        })
        .into()
}

/// Text runs in one style and colour, with their emphasis, code and links.
fn runs<'a, Message: Clone + 'a>(
    spans: &'a [Span],
    style: TypeStyle,
    color: Color,
    struck: bool,
    on_link: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let base = font(style);
    let parts: Vec<TextSpan<'a, String>> = spans
        .iter()
        .map(|part| {
            let mut face = if part.code { font(CODE) } else { base };
            if part.strong {
                face.weight = iced::font::Weight::Bold;
            }
            if part.emphasis {
                face.style = iced::font::Style::Italic;
            }
            let shade = if part.link.is_some() {
                theme::accent_soft()
            } else {
                color
            };
            span(part.text.as_str())
                .font(face)
                .color(shade)
                .strikethrough(struck || part.strike)
                .underline(part.link.is_some())
                .link_maybe(part.link.clone())
        })
        .collect();
    rich_text(parts)
        .size(style.size)
        .line_height(iced::widget::text::LineHeight::Absolute(style.line_height.into()))
        .font(base)
        .width(Length::Fill)
        .on_link_click(on_link)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_coloured_by_what_they_are() {
        assert_eq!(line_kind("# Plan", false).0, Kind::Title);
        assert_eq!(line_kind("## Bed 1", false).0, Kind::Heading);
        assert_eq!(line_kind("#hashtag", false).0, Kind::Text);
        assert_eq!(line_kind("- [ ] Water", false).0, Kind::Item);
        assert_eq!(line_kind("12. Twelfth", false).0, Kind::Item);
        assert_eq!(line_kind("> said", false).0, Kind::Quote);
        assert_eq!(line_kind("Plain words", false).0, Kind::Text);
        assert_eq!(line_kind("```rust", false), (Kind::Code, true));
        assert_eq!(line_kind("# not a heading", true), (Kind::Code, true));
        assert_eq!(line_kind("```", true), (Kind::Code, false));
    }

    #[test]
    fn selected_text_stands_out_and_fences_carry_over() {
        let mut source = Source::new(&Settings {
            markdown: true,
            selection: Some(((1, 6), (2, 3))),
        });
        assert_eq!(
            source.highlight_line("```").collect::<Vec<_>>(),
            vec![(0..3, Kind::Code)]
        );
        assert_eq!(
            source.highlight_line("inside code").collect::<Vec<_>>(),
            vec![(0..6, Kind::Code), (6..11, Kind::Selected)]
        );
        assert_eq!(
            source.highlight_line("```").collect::<Vec<_>>(),
            vec![(0..3, Kind::Selected)]
        );
        assert_eq!(
            source.highlight_line("words").collect::<Vec<_>>(),
            vec![(0..5, Kind::Text)]
        );
        // A change on line 1 colours from there again, knowing line 1 is inside the fence.
        source.change_line(1);
        assert_eq!(source.current_line(), 1);
        assert_eq!(source.highlight_line("# x").next().unwrap().1, Kind::Code);
    }
}
