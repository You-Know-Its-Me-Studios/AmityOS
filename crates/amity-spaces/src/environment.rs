//! A Space's environment document: variables given to every application and task started
//! in the Space (docs/specs/tasks.md §4.1). UTF-8 text, one `KEY=VALUE` per line, kept in
//! the Space's records (`records/environment`). A missing document is an empty one.
//!
//! The same rules check a task definition's own variables.

use std::{fmt, fs, io, path::Path};

/// The largest document, in bytes.
pub const DOCUMENT_BYTES: usize = 1536;
/// The most lines, blank ones included.
pub const LINES: usize = 24;
/// The longest key, in bytes.
pub const KEY_BYTES: usize = 64;
/// Keys the system sets itself for tasks; a document cannot set them.
pub const RESERVED: [&str; 4] = ["PWD", "AMITY_SPACE_ID", "TMPDIR", "BUILD_DIR"];

/// Why a document cannot be used. Lines count from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvironmentError {
    /// Longer than 1536 bytes.
    TooLong,
    /// It holds a NUL byte.
    Nul,
    /// It is not UTF-8 text.
    NotText,
    /// More than 24 lines.
    TooManyLines,
    /// A line without `=`.
    NoEquals(usize),
    /// A key that is not 1–64 bytes of ASCII letters, digits and `_`, starting with a letter
    /// or `_`.
    Key(usize),
    /// A value with a control character.
    Value(usize),
    /// A key set twice.
    Duplicate(usize, String),
    /// A key the system sets.
    Reserved(usize, String),
    /// The document changed since it was read: nothing was written.
    Changed,
    Io(String),
}

impl fmt::Display for EnvironmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EnvironmentError::TooLong => write!(f, "The environment is longer than {DOCUMENT_BYTES} bytes."),
            EnvironmentError::Nul => write!(f, "The environment holds a NUL character."),
            EnvironmentError::NotText => write!(f, "The environment is not UTF-8 text."),
            EnvironmentError::TooManyLines => write!(f, "The environment has more than {LINES} lines."),
            EnvironmentError::NoEquals(line) => write!(f, "Line {line} has no \"=\"."),
            EnvironmentError::Key(line) => write!(
                f,
                "Line {line}: a name is 1–{KEY_BYTES} letters, digits or \"_\" and does not start with a digit."
            ),
            EnvironmentError::Value(line) => write!(f, "Line {line}: the value holds a control character."),
            EnvironmentError::Duplicate(line, key) => write!(f, "Line {line}: {key} is set twice."),
            EnvironmentError::Reserved(line, key) => write!(f, "Line {line}: {key} is set by the system."),
            EnvironmentError::Changed => write!(f, "The environment was changed elsewhere. Nothing was saved."),
            EnvironmentError::Io(why) => write!(f, "The environment could not be read or written: {why}"),
        }
    }
}

impl std::error::Error for EnvironmentError {}

fn valid_key(key: &str) -> bool {
    let mut characters = key.chars();
    key.len() <= KEY_BYTES
        && characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// The variables of a document, in its order, when it follows the rules.
pub fn parse(text: &str) -> Result<Vec<(String, String)>, EnvironmentError> {
    if text.len() > DOCUMENT_BYTES {
        return Err(EnvironmentError::TooLong);
    }
    if text.contains('\0') {
        return Err(EnvironmentError::Nul);
    }
    // A final line break ends the last line; it does not start another.
    let body = text.strip_suffix('\n').unwrap_or(text);
    let lines: Vec<&str> = if body.is_empty() && text.is_empty() {
        Vec::new()
    } else {
        body.split('\n').collect()
    };
    if lines.len() > LINES {
        return Err(EnvironmentError::TooManyLines);
    }
    let mut variables: Vec<(String, String)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(EnvironmentError::NoEquals(number))?;
        if !valid_key(key) {
            return Err(EnvironmentError::Key(number));
        }
        if value.chars().any(char::is_control) {
            return Err(EnvironmentError::Value(number));
        }
        if RESERVED.contains(&key) {
            return Err(EnvironmentError::Reserved(number, key.to_owned()));
        }
        if variables.iter().any(|(seen, _)| seen == key) {
            return Err(EnvironmentError::Duplicate(number, key.to_owned()));
        }
        variables.push((key.to_owned(), value.to_owned()));
    }
    Ok(variables)
}

/// [`parse`] for bytes as they are stored.
pub fn parse_bytes(bytes: &[u8]) -> Result<Vec<(String, String)>, EnvironmentError> {
    if bytes.len() > DOCUMENT_BYTES {
        return Err(EnvironmentError::TooLong);
    }
    parse(std::str::from_utf8(bytes).map_err(|_| EnvironmentError::NotText)?)
}

/// The text of the document at `path` after checking it; empty when there is none.
pub fn read(path: &Path) -> Result<String, EnvironmentError> {
    match fs::read(path) {
        Ok(bytes) => {
            parse_bytes(&bytes)?;
            Ok(String::from_utf8(bytes).map_err(|_| EnvironmentError::NotText)?)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(EnvironmentError::Io(error.to_string())),
    }
}

/// The variables of the document at `path`.
pub fn load(path: &Path) -> Result<Vec<(String, String)>, EnvironmentError> {
    parse(&read(path)?)
}

/// Replaces the document with `text` after checking it. This is the only way to replace
/// a document that breaks the rules (for example with an empty one).
pub fn replace(path: &Path, text: &str) -> Result<(), EnvironmentError> {
    parse(text)?;
    crate::write_atomically(path, text.as_bytes()).map_err(|error| EnvironmentError::Io(error.to_string()))
}

/// Replaces the document with `text` if it is still `read_before`, the text the editor
/// started from; otherwise nothing is written ([`EnvironmentError::Changed`]). A document
/// that breaks the rules cannot be read, so it cannot be changed this way.
pub fn change(path: &Path, read_before: &str, text: &str) -> Result<(), EnvironmentError> {
    if read(path)? != read_before {
        return Err(EnvironmentError::Changed);
    }
    replace(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn a_document_is_lines_of_key_and_value() {
        assert_eq!(parse(""), Ok(vec![]));
        assert_eq!(
            parse("CC=clang\n\nFLAGS=-O2 -g=3\nHOME=/elsewhere\nEMPTY=\nNAME=Zoë\n"),
            Ok(pairs(&[
                ("CC", "clang"),
                ("FLAGS", "-O2 -g=3"),
                ("HOME", "/elsewhere"),
                ("EMPTY", ""),
                ("NAME", "Zoë"),
            ]))
        );
        assert_eq!(parse("_x9=1"), Ok(pairs(&[("_x9", "1")])));
    }

    #[test]
    fn a_document_that_breaks_a_rule_is_refused() {
        assert_eq!(parse("A=1\nB"), Err(EnvironmentError::NoEquals(2)));
        assert_eq!(parse("9A=1"), Err(EnvironmentError::Key(1)));
        assert_eq!(parse("=1"), Err(EnvironmentError::Key(1)));
        assert_eq!(parse("A-B=1"), Err(EnvironmentError::Key(1)));
        assert_eq!(parse(" A=1"), Err(EnvironmentError::Key(1)));
        assert_eq!(
            parse(&format!("{}=1", "K".repeat(65))),
            Err(EnvironmentError::Key(1))
        );
        assert!(parse(&format!("{}=1", "K".repeat(64))).is_ok());
        assert_eq!(parse("A=x\ty"), Err(EnvironmentError::Value(1)));
        assert_eq!(parse("A=x\r"), Err(EnvironmentError::Value(1)));
        assert_eq!(parse("A=1\nA=2"), Err(EnvironmentError::Duplicate(2, "A".into())));
        for key in RESERVED {
            assert_eq!(
                parse(&format!("{key}=x")),
                Err(EnvironmentError::Reserved(1, key.into()))
            );
        }
        assert_eq!(parse("A=\0"), Err(EnvironmentError::Nul));
        assert_eq!(parse_bytes(b"A=\xff"), Err(EnvironmentError::NotText));
        assert_eq!(
            parse(&format!("A={}", "x".repeat(1535))),
            Err(EnvironmentError::TooLong)
        );
        assert!(parse(&format!("A={}", "x".repeat(1534))).is_ok());
        // Blank lines count towards the 24.
        assert!(parse(&"\n".repeat(24)).is_ok());
        assert_eq!(parse(&"\n".repeat(25)), Err(EnvironmentError::TooManyLines));
        let lines: Vec<String> = (0..25).map(|n| format!("K{n}=v")).collect();
        assert_eq!(parse(&lines.join("\n")), Err(EnvironmentError::TooManyLines));
        assert!(parse(&lines[..24].join("\n")).is_ok());
    }

    #[test]
    fn a_document_is_changed_only_from_what_was_read() {
        let folder = scratch("environment");
        let path = folder.join("records/environment");
        assert_eq!(read(&path), Ok(String::new()));
        change(&path, "", "A=1\n").unwrap();
        assert_eq!(load(&path), Ok(pairs(&[("A", "1")])));
        // Someone else changed it in between: nothing is written.
        assert_eq!(change(&path, "", "B=2\n"), Err(EnvironmentError::Changed));
        assert_eq!(read(&path).unwrap(), "A=1\n");
        assert_eq!(
            change(&path, "A=1\n", "PWD=/"),
            Err(EnvironmentError::Reserved(1, "PWD".into()))
        );
        // A broken document can only be replaced.
        fs::write(&path, "broken").unwrap();
        assert_eq!(read(&path), Err(EnvironmentError::NoEquals(1)));
        assert_eq!(change(&path, "broken", ""), Err(EnvironmentError::NoEquals(1)));
        replace(&path, "").unwrap();
        assert_eq!(load(&path), Ok(vec![]));
        let _ = fs::remove_dir_all(&folder);
    }
}
