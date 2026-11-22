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
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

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

/// A run of text in the preview and how it looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub strong: bool,
    pub emphasis: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// What a list item starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u64),
    /// A task: whether it is done, and the line of the source its "[ ]" is on.
    Task {
        done: bool,
        line: usize,
    },
}

/// A block of the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    Item {
        depth: usize,
        marker: Marker,
        spans: Vec<Span>,
    },
    Code(String),
    Quote(Vec<Span>),
    Rule,
}

/// Reads Markdown into the blocks of the preview.
pub fn parse(text: &str) -> Vec<Block> {
    let line_of = |offset: usize| text[..offset.min(text.len())].matches('\n').count();
    let options = Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut blocks = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let mut look = Span::default();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut item: Option<(usize, Marker)> = None;
    let mut heading: Option<u8> = None;
    let mut quote = 0usize;
    let mut code: Option<String> = None;

    fn finish(spans: &mut Vec<Span>) -> Vec<Span> {
        while spans.last().is_some_and(|span| span.text.trim().is_empty()) {
            spans.pop();
        }
        std::mem::take(spans)
    }

    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => heading = Some(level as u8),
            Event::End(TagEnd::Heading(_)) => {
                let level = heading.take().unwrap_or(1);
                blocks.push(Block::Heading {
                    level,
                    spans: finish(&mut spans),
                });
            }
            Event::End(TagEnd::Paragraph) => {
                if item.is_some() {
                    // A paragraph of a list item: the item's text goes on.
                    spans.push(Span {
                        text: " ".into(),
                        ..Span::default()
                    });
                } else if !spans.is_empty() {
                    let spans = finish(&mut spans);
                    blocks.push(if quote > 0 {
                        Block::Quote(spans)
                    } else {
                        Block::Paragraph(spans)
                    });
                }
            }
            Event::Start(Tag::List(first)) => {
                if let Some((depth, marker)) = item.take() {
                    blocks.push(Block::Item {
                        depth,
                        marker,
                        spans: finish(&mut spans),
                    });
                }
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                let depth = lists.len().saturating_sub(1);
                let marker = match lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        Marker::Number(*number - 1)
                    }
                    _ => Marker::Bullet,
                };
                item = Some((depth, marker));
            }
            Event::TaskListMarker(done) => {
                if let Some((_, marker)) = &mut item {
                    *marker = Marker::Task {
                        done,
                        line: line_of(range.start),
                    };
                }
            }
            Event::End(TagEnd::Item) => {
                if let Some((depth, marker)) = item.take() {
                    blocks.push(Block::Item {
                        depth,
                        marker,
                        spans: finish(&mut spans),
                    });
                } else if !spans.is_empty() {
                    blocks.push(Block::Paragraph(finish(&mut spans)));
                }
            }
            Event::Start(Tag::CodeBlock(_)) => code = Some(String::new()),
            Event::End(TagEnd::CodeBlock) => {
                let text = code.take().unwrap_or_default();
                blocks.push(Block::Code(text.trim_end_matches('\n').to_owned()));
            }
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote = quote.saturating_sub(1),
            Event::Start(Tag::Emphasis) => look.emphasis = true,
            Event::End(TagEnd::Emphasis) => look.emphasis = false,
            Event::Start(Tag::Strong) => look.strong = true,
            Event::End(TagEnd::Strong) => look.strong = false,
            Event::Start(Tag::Strikethrough) => look.strike = true,
            Event::End(TagEnd::Strikethrough) => look.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => look.link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link) => look.link = None,
            Event::Text(words) => match &mut code {
                Some(code) => code.push_str(&words),
                None => spans.push(Span {
                    text: words.into_string(),
                    ..look.clone()
                }),
            },
            Event::Code(words) => spans.push(Span {
                text: words.into_string(),
                code: true,
                ..look.clone()
            }),
            Event::SoftBreak => spans.push(Span {
                text: " ".into(),
                ..look.clone()
            }),
            Event::HardBreak => spans.push(Span {
                text: "\n".into(),
                ..look.clone()
            }),
            Event::Rule => blocks.push(Block::Rule),
            Event::InlineHtml(words) => spans.push(Span {
                text: words.into_string(),
                ..look.clone()
            }),
            _ => {}
        }
    }
    blocks
}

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
            Block::Code(text) => container(amity_ui::text::label(text.clone(), CODE).color(colour::BRIGHT))
                .width(Length::Fill)
                .padding(12)
                .style(|_| container::Style {
                    background: Some(Background::Color(theme::ground())),
                    border: Border::default().rounded(8),
                    ..container::Style::default()
                })
                .into(),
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

    #[test]
    fn markdown_becomes_blocks() {
        let text = "# Plan\n\n## Bed 1\nBasil and *thyme*\nnear the wall.\n\n- [ ] Water\n- [x] ~~Sow~~\n\n1. One\n2. Two\n\n---\n\n```\ncode\n```\n";
        let blocks = parse(text);
        assert_eq!(
            blocks[0],
            Block::Heading {
                level: 1,
                spans: vec![Span {
                    text: "Plan".into(),
                    ..Span::default()
                }]
            }
        );
        assert!(matches!(&blocks[1], Block::Heading { level: 2, .. }));
        let Block::Paragraph(spans) = &blocks[2] else {
            panic!("{:?}", blocks[2])
        };
        assert_eq!(
            spans.iter().map(|span| span.text.as_str()).collect::<String>(),
            "Basil and thyme near the wall."
        );
        assert!(spans[1].emphasis);
        assert_eq!(
            blocks[3],
            Block::Item {
                depth: 0,
                marker: Marker::Task { done: false, line: 6 },
                spans: vec![Span {
                    text: "Water".into(),
                    ..Span::default()
                }]
            }
        );
        let Block::Item {
            marker: Marker::Task { done: true, line: 7 },
            spans,
            ..
        } = &blocks[4]
        else {
            panic!("{:?}", blocks[4])
        };
        assert!(spans[0].strike);
        assert!(matches!(
            blocks[5],
            Block::Item {
                marker: Marker::Number(1),
                ..
            }
        ));
        assert!(matches!(
            blocks[6],
            Block::Item {
                marker: Marker::Number(2),
                ..
            }
        ));
        assert_eq!(blocks[7], Block::Rule);
        assert_eq!(blocks[8], Block::Code("code".into()));
    }

    #[test]
    fn nested_and_loose_lists() {
        let blocks = parse("- outer\n  - inner\n- loose\n\n  more\n");
        assert!(matches!(&blocks[0], Block::Item { depth: 0, .. }));
        assert!(matches!(&blocks[1], Block::Item { depth: 1, .. }));
        let Block::Item { depth: 0, spans, .. } = &blocks[2] else {
            panic!("{blocks:?}")
        };
        assert_eq!(
            spans.iter().map(|span| span.text.as_str()).collect::<String>(),
            "loose more"
        );
    }
}
