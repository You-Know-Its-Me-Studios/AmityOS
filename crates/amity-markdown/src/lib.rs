//! Markdown for AmityOS's applications: CommonMark with task lists and strikethrough, read
//! with pulldown-cmark (MIT) into blocks the applications draw their own way (the Editor's
//! preview, screenshot 19; Amity's answers, screenshot 16).

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// A run of text and how it looks.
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

/// A block of a document.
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
    /// A code block: its info string ("tsx screens/Welcome.tsx") and its text.
    Code {
        info: String,
        text: String,
    },
    Quote(Vec<Span>),
    Rule,
}

/// Reads Markdown into blocks.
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
    let mut code_info = String::new();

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
            Event::Start(Tag::CodeBlock(kind)) => {
                code_info = match kind {
                    CodeBlockKind::Fenced(info) => info.trim().chars().take(200).collect(),
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some(String::new());
            }
            Event::End(TagEnd::CodeBlock) => {
                let text = code.take().unwrap_or_default();
                blocks.push(Block::Code {
                    info: std::mem::take(&mut code_info),
                    text: text.trim_end_matches('\n').to_owned(),
                });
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

/// A code block's file name: the info string's word with a "." or a "/" in it
/// ("tsx screens/Welcome.tsx" names screens/Welcome.tsx).
pub fn file_name(info: &str) -> Option<&str> {
    info.split_whitespace()
        .skip(1)
        .chain(info.split_whitespace().take(1))
        .find(|word| word.contains('/') || (word.contains('.') && !word.starts_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            blocks[8],
            Block::Code {
                info: String::new(),
                text: "code".into()
            }
        );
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

    #[test]
    fn code_blocks_keep_their_info_and_name_their_file() {
        let blocks = parse("```tsx screens/Welcome.tsx\nexport {}\n```\n");
        assert_eq!(
            blocks,
            vec![Block::Code {
                info: "tsx screens/Welcome.tsx".into(),
                text: "export {}".into()
            }]
        );
        assert_eq!(file_name("tsx screens/Welcome.tsx"), Some("screens/Welcome.tsx"));
        assert_eq!(file_name("main.rs"), Some("main.rs"));
        assert_eq!(file_name("rust"), None);
    }
}
