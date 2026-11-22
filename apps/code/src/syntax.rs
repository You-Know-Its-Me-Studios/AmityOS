//! The colours of source code in Amity Code (design screenshot 03): keywords, names of
//! types, called functions, strings, numbers and comments, a line at a time. A block
//! comment that runs on is carried from line to line.

use std::ops::Range;

use iced::{
    advanced::text::highlighter::{Format, Highlighter},
    Color,
};

/// The colours measured on screenshot 03.
pub mod colour {
    use iced::Color;
    pub const KEYWORD: Color = Color::from_rgb8(0xC0, 0x84, 0xFC);
    pub const NAME: Color = Color::from_rgb8(0xE4, 0xE1, 0xF7);
    pub const STRING: Color = Color::from_rgb8(0x86, 0xEF, 0xAC);
    pub const TYPE: Color = Color::from_rgb8(0x93, 0xC5, 0xFD);
    pub const CALL: Color = Color::from_rgb8(0xFC, 0xD3, 0x4D);
    pub const NUMBER: Color = Color::from_rgb8(0xFD, 0xBA, 0x74);
    /// Lighter than the design's #6B6890 (3.7:1), to meet WCAG AA.
    pub const COMMENT: Color = Color::from_rgb8(0x87, 0x85, 0xA5);
}

/// What a part of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    Name,
    String,
    Type,
    Call,
    Number,
    Comment,
}

impl Kind {
    pub fn color(self) -> Color {
        match self {
            Kind::Keyword => colour::KEYWORD,
            Kind::Name => colour::NAME,
            Kind::String => colour::STRING,
            Kind::Type => colour::TYPE,
            Kind::Call => colour::CALL,
            Kind::Number => colour::NUMBER,
            Kind::Comment => colour::COMMENT,
        }
    }
}

/// A family of languages that are coloured alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    Plain,
    Script,
    Rust,
    Python,
    Go,
    C,
    Shell,
    Json,
    Toml,
    Css,
    Markdown,
}

impl Language {
    /// The language of a file, by its name.
    pub fn of(name: &str) -> Language {
        let lower = name.to_lowercase();
        let extension = lower
            .rsplit_once('.')
            .map(|(_, extension)| extension)
            .unwrap_or("");
        match extension {
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" => Language::Script,
            "rs" => Language::Rust,
            "py" | "pyi" => Language::Python,
            "go" => Language::Go,
            "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" | "java" | "cs" | "kt" | "swift" | "dart" | "gd"
            | "glsl" | "wgsl" => Language::C,
            "sh" | "bash" | "zsh" => Language::Shell,
            "json" | "jsonc" => Language::Json,
            "toml" | "yaml" | "yml" | "ini" | "conf" | "cfg" => Language::Toml,
            "css" | "scss" => Language::Css,
            "md" | "markdown" => Language::Markdown,
            _ if lower == "makefile" || lower == "dockerfile" || lower.starts_with(".bash") => {
                Language::Shell
            }
            _ => Language::Plain,
        }
    }

    /// The language's name, as the status bar says it.
    pub fn name_of(name: &str) -> &'static str {
        let lower = name.to_lowercase();
        let extension = lower
            .rsplit_once('.')
            .map(|(_, extension)| extension)
            .unwrap_or("");
        match extension {
            "ts" | "mts" | "cts" => "TypeScript",
            "tsx" => "TypeScript JSX",
            "js" | "mjs" | "cjs" => "JavaScript",
            "jsx" => "JavaScript JSX",
            "rs" => "Rust",
            "py" | "pyi" => "Python",
            "go" => "Go",
            "c" | "h" => "C",
            "cc" | "cpp" | "hpp" | "cxx" => "C++",
            "java" => "Java",
            "cs" => "C#",
            "kt" => "Kotlin",
            "swift" => "Swift",
            "gd" => "GDScript",
            "sh" | "bash" | "zsh" => "Shell",
            "json" | "jsonc" => "JSON",
            "toml" => "TOML",
            "yaml" | "yml" => "YAML",
            "css" | "scss" => "CSS",
            "html" | "htm" => "HTML",
            "md" | "markdown" => "Markdown",
            _ => "Plain text",
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Language::Script => &[
                "import",
                "from",
                "export",
                "default",
                "const",
                "let",
                "var",
                "function",
                "async",
                "await",
                "return",
                "if",
                "else",
                "for",
                "while",
                "do",
                "switch",
                "case",
                "break",
                "continue",
                "new",
                "class",
                "extends",
                "implements",
                "interface",
                "type",
                "enum",
                "public",
                "private",
                "protected",
                "readonly",
                "static",
                "try",
                "catch",
                "finally",
                "throw",
                "typeof",
                "instanceof",
                "in",
                "of",
                "as",
                "void",
                "null",
                "undefined",
                "true",
                "false",
                "this",
                "super",
                "yield",
                "declare",
                "namespace",
                "keyof",
                "satisfies",
            ],
            Language::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
                "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
                "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
                "type", "unsafe", "use", "where", "while",
            ],
            Language::Python => &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
                "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
                "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while",
                "with", "yield", "self",
            ],
            Language::Go => &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "type",
                "var",
                "nil",
                "true",
                "false",
            ],
            Language::C => &[
                "auto",
                "break",
                "case",
                "char",
                "class",
                "const",
                "continue",
                "default",
                "do",
                "double",
                "else",
                "enum",
                "extern",
                "false",
                "final",
                "float",
                "for",
                "func",
                "if",
                "import",
                "int",
                "let",
                "long",
                "namespace",
                "new",
                "null",
                "nullptr",
                "override",
                "package",
                "private",
                "protected",
                "public",
                "return",
                "short",
                "signed",
                "static",
                "struct",
                "switch",
                "this",
                "true",
                "typedef",
                "union",
                "unsigned",
                "using",
                "var",
                "void",
                "while",
                "extends",
                "signal",
                "export",
            ],
            Language::Shell => &[
                "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
                "function", "in", "export", "local", "return", "set",
            ],
            Language::Json => &["true", "false", "null"],
            Language::Toml => &["true", "false"],
            Language::Css | Language::Markdown | Language::Plain => &[],
        }
    }

    fn line_comment(self) -> Option<&'static str> {
        match self {
            Language::Script | Language::Rust | Language::Go | Language::C | Language::Json => Some("//"),
            Language::Python | Language::Shell | Language::Toml => Some("#"),
            Language::Css | Language::Markdown | Language::Plain => None,
        }
    }

    fn block_comments(self) -> bool {
        matches!(
            self,
            Language::Script | Language::Rust | Language::Go | Language::C | Language::Css | Language::Json
        )
    }
}

/// The parts of one line and their kinds, and whether a block comment runs on after it.
pub fn line(text: &str, language: Language, in_comment: bool) -> (Vec<(Range<usize>, Kind)>, bool) {
    let mut parts = Vec::new();
    if matches!(language, Language::Plain | Language::Markdown) {
        if !text.is_empty() {
            parts.push((0..text.len(), Kind::Name));
        }
        return (parts, false);
    }
    let bytes = text.as_bytes();
    let keywords = language.keywords();
    let mut at = 0;
    let mut comment = in_comment;
    let push = |parts: &mut Vec<(Range<usize>, Kind)>, range: Range<usize>, kind: Kind| {
        if !range.is_empty() {
            parts.push((range, kind));
        }
    };
    while at < bytes.len() {
        if comment {
            match text[at..].find("*/") {
                Some(end) => {
                    push(&mut parts, at..at + end + 2, Kind::Comment);
                    at += end + 2;
                    comment = false;
                }
                None => {
                    push(&mut parts, at..bytes.len(), Kind::Comment);
                    return (parts, true);
                }
            }
            continue;
        }
        let rest = &text[at..];
        if language.block_comments() && rest.starts_with("/*") {
            comment = true;
            push(&mut parts, at..at + 2, Kind::Comment);
            at += 2;
            continue;
        }
        if let Some(marker) = language.line_comment() {
            // "#" in a shell word ("$#", "a#b") is not a comment.
            let starts_word = marker != "#" || at == 0 || bytes[at - 1].is_ascii_whitespace();
            if rest.starts_with(marker) && starts_word {
                push(&mut parts, at..bytes.len(), Kind::Comment);
                return (parts, false);
            }
        }
        let byte = bytes[at];
        if byte == b'"' || byte == b'\'' || byte == b'`' {
            // A Rust lifetime ('a) is not a string.
            if byte == b'\'' && language == Language::Rust {
                let tail = &bytes[at + 1..];
                let closing = tail.iter().take(3).position(|b| *b == b'\'');
                if closing.is_none() {
                    let end = at
                        + 1
                        + tail
                            .iter()
                            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                            .count();
                    push(&mut parts, at..end, Kind::Keyword);
                    at = end.max(at + 1);
                    continue;
                }
            }
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != byte {
                if bytes[end] == b'\\' {
                    end += 1;
                }
                end += 1;
            }
            let end = (end + 1).min(bytes.len());
            // A JSON key is a name, not a string.
            let kind = if language == Language::Json && text[end..].trim_start().starts_with(':') {
                Kind::Type
            } else {
                Kind::String
            };
            push(&mut parts, at..end, kind);
            at = end;
            continue;
        }
        if byte.is_ascii_digit() {
            let end = at
                + bytes[at..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'.')
                    .count();
            push(&mut parts, at..end, Kind::Number);
            at = end;
            continue;
        }
        if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' || byte >= 0x80 {
            let end = at
                + rest
                    .char_indices()
                    .find(|(_, c)| !(c.is_alphanumeric() || *c == '_' || *c == '$'))
                    .map_or(rest.len(), |(index, _)| index);
            let word = &text[at..end];
            let after = text[end..].trim_start();
            let kind = if keywords.contains(&word) {
                Kind::Keyword
            } else if after.starts_with('(') || (language == Language::Rust && after.starts_with('!')) {
                Kind::Call
            } else if word.chars().next().is_some_and(char::is_uppercase) {
                Kind::Type
            } else if language == Language::Toml && after.starts_with('=') {
                Kind::Type
            } else {
                Kind::Name
            };
            push(&mut parts, at..end, kind);
            at = end;
            continue;
        }
        // Anything else, up to the next thing that starts a part.
        let len = rest.chars().next().map_or(1, char::len_utf8);
        match parts.last_mut() {
            Some((range, Kind::Name)) if range.end == at => range.end = at + len,
            _ => parts.push((at..at + len, Kind::Name)),
        }
        at += len;
    }
    (parts, comment)
}

/// Colours a file a line at a time for the editor.
pub struct Code {
    language: Language,
    line: usize,
    /// Whether each line starts inside a block comment.
    comments: Vec<bool>,
}

impl Highlighter for Code {
    type Settings = Language;
    type Highlight = Kind;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Kind)>;

    fn new(language: &Language) -> Code {
        Code {
            language: *language,
            line: 0,
            comments: vec![false],
        }
    }

    fn update(&mut self, language: &Language) {
        self.language = *language;
        self.line = 0;
        self.comments.truncate(1);
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
        self.comments.truncate(self.line + 1);
    }

    fn highlight_line(&mut self, text: &str) -> Self::Iterator<'_> {
        let line = self.line;
        while self.comments.len() <= line {
            self.comments.push(false);
        }
        let (parts, after) = self::line(text, self.language, self.comments[line]);
        self.comments.truncate(line + 1);
        self.comments.push(after);
        self.line += 1;
        parts.into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

pub fn format(kind: &Kind, _theme: &iced::Theme) -> Format<iced::Font> {
    Format {
        color: Some(kind.color()),
        font: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, language: Language) -> Vec<(&str, Kind)> {
        line(text, language, false)
            .0
            .into_iter()
            .filter(|(range, _)| !text[range.clone()].trim().is_empty())
            .map(|(range, kind)| (&text[range], kind))
            .collect()
    }

    #[test]
    fn script_is_coloured_as_on_the_screenshot() {
        let parts = kinds(
            "const parsed = Project.safeParse(await req.json(), 422); // check",
            Language::Script,
        );
        assert!(parts.contains(&("const", Kind::Keyword)));
        assert!(parts.contains(&("Project", Kind::Type)));
        assert!(parts.contains(&("safeParse", Kind::Call)));
        assert!(parts.contains(&("await", Kind::Keyword)));
        assert!(parts.contains(&("json", Kind::Call)));
        assert!(parts.contains(&("422", Kind::Number)));
        assert!(parts.contains(&("// check", Kind::Comment)));
        assert!(kinds(r#"import { z } from "zod";"#, Language::Script).contains(&("\"zod\"", Kind::String)));
    }

    #[test]
    fn block_comments_run_on_and_rust_lifetimes_are_not_strings() {
        let (_, open) = line("let a = 1; /* starts", Language::Rust, false);
        assert!(open);
        let (parts, open) = line("still */ let b", Language::Rust, true);
        assert!(!open);
        assert_eq!(parts[0].1, Kind::Comment);
        let parts = kinds("fn get<'a>(name: &'a str) -> char { 'x' }", Language::Rust);
        assert!(parts.contains(&("'a", Kind::Keyword)));
        assert!(parts.contains(&("'x'", Kind::String)));
        assert!(kinds("println!(\"hi\")", Language::Rust).contains(&("println", Kind::Call)));
    }
}
