//! A document the Editor has open: its file, its text, what has not been saved, and the
//! recovery copy that keeps the changes until they are (design screenshot 19's
//! "Autosaved"): the file itself is only written when the user saves.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use chrono::{DateTime, Local};
use iced::widget::text_editor::{Content, Cursor, Position};

use crate::markdown;

/// The largest file the Editor opens.
const LARGEST: u64 = 16 * 1024 * 1024;
/// Above this many lines the preview follows the typing only when it pauses.
const LONG_PREVIEW: usize = 5000;
/// How many steps can be undone.
const UNDO_STEPS: usize = 200;
/// Edits closer together than this are undone together.
const UNDO_PAUSE: Duration = Duration::from_millis(900);

/// What an edit did, for grouping edits into steps that are undone together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Deleting,
    /// A paste, a new line, a change made by the Editor (a task ticked in the preview):
    /// always a step of its own.
    Other,
}

pub struct Document {
    pub path: Option<PathBuf>,
    /// The name an untitled document goes by ("Untitled", "Untitled 2").
    untitled: String,
    pub content: Content,
    /// The text as it is in the file: as opened or last saved.
    saved: String,
    pub modified: bool,
    /// When the changes were last kept in the recovery copy.
    pub autosaved: Option<DateTime<Local>>,
    /// When it was last saved in this session.
    pub saved_at: Option<DateTime<Local>>,
    /// When the text last changed, while the change is not in the recovery copy yet.
    pub unkept: Option<Instant>,
    /// Whether the shell was told it has unsaved work.
    pub told: bool,
    /// The preview of a Markdown document.
    pub preview: Vec<markdown::Block>,
    undo: Vec<(String, Cursor)>,
    redo: Vec<(String, Cursor)>,
    last_edit: Option<(Instant, EditKind)>,
}

impl Document {
    /// A new, empty document.
    pub fn untitled(name: String) -> Document {
        Document::with_text(None, name, String::new(), String::new())
    }

    fn with_text(path: Option<PathBuf>, untitled: String, saved: String, text: String) -> Document {
        let modified = saved != text;
        let mut document = Document {
            path,
            untitled,
            content: Content::with_text(&text),
            saved,
            modified,
            autosaved: None,
            saved_at: None,
            unkept: None,
            told: false,
            preview: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
        };
        document.refresh_preview();
        document
    }

    /// Opens a file. Changes kept in a recovery copy that were never saved come back,
    /// unsaved, with the time they were kept.
    pub fn open(path: &Path) -> Result<Document, String> {
        let name = display_name(path);
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let saved = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => return Err(format!("{name} is a folder.")),
            Ok(metadata) if metadata.len() > LARGEST => {
                return Err(format!("{name} is too large to open here."))
            }
            Ok(_) => {
                let bytes = std::fs::read(&path)
                    .map_err(|error| format!("{name} could not be read: {}", reason(&error)))?;
                String::from_utf8(bytes).map_err(|_| format!("{name} is not text."))?
            }
            // A file that does not exist yet is created when it is saved.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("{name} could not be read: {}", reason(&error))),
        };
        let recovered = recovery_path(&path).and_then(|recovery| {
            let text = std::fs::read_to_string(&recovery).ok()?;
            let kept: DateTime<Local> = std::fs::metadata(&recovery).ok()?.modified().ok()?.into();
            Some((text, kept))
        });
        let (text, autosaved) = match recovered {
            Some((text, kept)) if text != saved => (text, Some(kept)),
            Some(_) => {
                // The same as the file: nothing to bring back.
                discard_recovery(&path);
                (saved.clone(), None)
            }
            None => (saved.clone(), None),
        };
        let mut document = Document::with_text(Some(path), String::new(), saved, text);
        document.autosaved = autosaved;
        Ok(document)
    }

    /// The name on its tab and in the shell's list of unsaved work.
    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .map(display_name)
            .unwrap_or_else(|| self.untitled.clone())
    }

    pub fn text(&self) -> String {
        self.content.text()
    }

    /// The language its name says it is in.
    pub fn language(&self) -> &'static str {
        language(self.path.as_deref())
    }

    pub fn is_markdown(&self) -> bool {
        self.language() == "Markdown"
    }

    /// Before an edit: keeps the text as it was, to be undone to, unless the edit
    /// continues the one before it.
    pub fn before_edit(&mut self, kind: EditKind) {
        let now = Instant::now();
        let continues = matches!(self.last_edit, Some((at, last)) if last == kind && kind != EditKind::Other && now - at < UNDO_PAUSE);
        if !continues {
            self.undo.push((self.text(), self.content.cursor()));
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_edit = Some((now, kind));
    }

    /// After the text changed: whether it differs from the file, and the preview.
    pub fn changed(&mut self) {
        self.modified = self.text() != self.saved;
        self.unkept = Some(Instant::now());
        self.refresh_preview();
    }

    fn refresh_preview(&mut self) {
        // A very long document is read again when its changes are kept, not on every key.
        if self.unkept.is_some() && self.content.line_count() > LONG_PREVIEW {
            return;
        }
        self.preview = if self.is_markdown() {
            markdown::parse(&self.text())
        } else {
            Vec::new()
        };
    }

    pub fn undo(&mut self) -> bool {
        let Some((text, cursor)) = self.undo.pop() else {
            return false;
        };
        self.redo.push((self.text(), self.content.cursor()));
        self.replace(&text, cursor);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some((text, cursor)) = self.redo.pop() else {
            return false;
        };
        self.undo.push((self.text(), self.content.cursor()));
        self.replace(&text, cursor);
        true
    }

    fn replace(&mut self, text: &str, cursor: Cursor) {
        self.content = Content::with_text(text);
        self.content.move_to(cursor);
        self.last_edit = None;
        self.changed();
    }

    /// Replaces `length` bytes at `at` (line, byte column) with `with`, as one step that
    /// can be undone; the cursor stays where it was.
    pub fn replace_at(&mut self, at: Position, length: usize, with: &str) {
        let cursor = self.content.cursor();
        self.before_edit(EditKind::Other);
        self.content.move_to(Cursor {
            position: Position {
                line: at.line,
                column: at.column + length,
            },
            selection: Some(at),
        });
        self.content.perform(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(with.to_owned())),
        ));
        self.content.move_to(cursor);
        self.last_edit = None;
        self.changed();
    }

    /// Writes the text to its file: in one step, so that the file is never half written.
    pub fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Err("It has no file yet.".to_owned());
        };
        let text = self.text();
        write_whole(&path, text.as_bytes())
            .map_err(|error| format!("{} could not be saved: {}", self.name(), reason(&error)))?;
        self.saved = text;
        self.modified = false;
        self.unkept = None;
        self.autosaved = None;
        self.saved_at = Some(Local::now());
        discard_recovery(&path);
        Ok(())
    }

    /// Gives an untitled document its file (where it is saved).
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.refresh_preview();
    }

    /// Keeps the changes in the recovery copy (screenshot 19's "Autosaved").
    pub fn keep(&mut self) {
        self.unkept = None;
        self.refresh_preview();
        let Some(path) = self.path.clone() else {
            return;
        };
        let Some(recovery) = recovery_path(&path) else {
            return;
        };
        if !self.modified {
            discard_recovery(&path);
            return;
        }
        if let Some(folder) = recovery.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if write_whole(&recovery, self.text().as_bytes()).is_ok() {
            self.autosaved = Some(Local::now());
        }
    }

    /// Lets the changes go: the recovery copy is removed.
    pub fn forget_changes(&self) {
        if let Some(path) = &self.path {
            discard_recovery(path);
        }
    }
}

/// A file's name as shown.
fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// What went wrong, in words (without Rust's error codes).
fn reason(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => "it is not yours to change".to_owned(),
        std::io::ErrorKind::NotFound => "its folder does not exist".to_owned(),
        std::io::ErrorKind::StorageFull => "the disk is full".to_owned(),
        _ => {
            let text = error.to_string();
            text.split(" (os error").next().unwrap_or(&text).to_lowercase()
        }
    }
}

/// The language of a file, by its name.
pub fn language(path: Option<&Path>) -> &'static str {
    let extension = path
        .and_then(|path| path.extension())
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "md" | "markdown" | "mdown" | "mkd" => "Markdown",
        "rs" => "Rust",
        "toml" => "TOML",
        "json" => "JSON",
        "yaml" | "yml" => "YAML",
        "py" => "Python",
        "js" | "mjs" | "cjs" => "JavaScript",
        "ts" => "TypeScript",
        "sh" | "bash" => "Shell",
        "c" | "h" => "C",
        "cpp" | "hpp" | "cc" => "C++",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "ini" | "conf" | "desktop" => "Settings file",
        _ => "Plain text",
    }
}

/// The words in some text: runs of letters or digits between spaces ("-", "#" and "[ ]"
/// are not words).
pub fn words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| !matches!(*word, "[x]" | "[X]") && word.chars().any(char::is_alphanumeric))
        .count()
}

/// Writes a whole file through a file beside it that then takes its place, keeping the
/// file's permissions.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = folder.join(format!(".{name}.amity-saving"));
    let result = (|| {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if let Ok(metadata) = std::fs::metadata(path) {
            std::fs::set_permissions(&temporary, metadata.permissions())?;
        }
        std::fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// Where the Editor keeps its state: `$AMITY_STATE_DIR/editor`, else
/// `$XDG_STATE_HOME/amity/editor`, else `~/.local/state/amity/editor`.
fn state_folder() -> Option<PathBuf> {
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    from("AMITY_STATE_DIR")
        .or_else(|| from("XDG_STATE_HOME").map(|folder| folder.join("amity")))
        .or_else(|| from("HOME").map(|home| home.join(".local/state/amity")))
        .map(|folder| folder.join("editor"))
}

/// The recovery copy of a file: named by a hash of the file's path.
fn recovery_path(path: &Path) -> Option<PathBuf> {
    // FNV-1a: the same name in every build, unlike the standard library's hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(state_folder()?.join("recovery").join(format!("{hash:016x}")))
}

fn discard_recovery(path: &Path) {
    if let Some(recovery) = recovery_path(path) {
        let _ = std::fs::remove_file(recovery);
    }
}

/// A folder as people write it: the home folder as "~".
pub fn tilde(folder: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.as_deref().and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

/// A file name from what a document starts with: its first heading or line, in small
/// letters joined by hyphens ("# Planting notes" gives "planting-notes.md").
pub fn name_from_text(text: &str) -> Option<String> {
    let first = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let words: Vec<String> = first
        .trim_start_matches('#')
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(6)
        .map(str::to_lowercase)
        .collect();
    (!words.is_empty()).then(|| format!("{}.md", words.join("-")))
}

/// Where an untitled document is saved: the first free "Untitled.md" in ~/Documents (the
/// Open and Save dialog, screenshot 21, is not built yet).
pub fn untitled_path(name: &str) -> Option<PathBuf> {
    let documents = std::env::var_os("HOME").map(PathBuf::from)?.join("Documents");
    std::fs::create_dir_all(&documents).ok()?;
    (1..1000).find_map(|number| {
        let file = if number == 1 {
            format!("{name}.md")
        } else {
            format!("{name} {number}.md")
        };
        let path = documents.join(file);
        (!path.exists()).then_some(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_runs_with_letters_or_digits() {
        assert_eq!(words("# Plan — spring\n\n- [ ] Water the basil (daily)\n"), 6);
        assert_eq!(words(""), 0);
        assert_eq!(words("  -  #  [x] "), 0);
    }

    #[test]
    fn untitled_documents_are_named_after_their_heading() {
        assert_eq!(
            name_from_text("\n# Planting notes\n\nbody").as_deref(),
            Some("planting-notes.md")
        );
        assert_eq!(
            name_from_text("Shopping: eggs, flour").as_deref(),
            Some("shopping-eggs-flour.md")
        );
        assert_eq!(name_from_text("  \n ## \n"), None);
    }

    #[test]
    fn languages_by_name() {
        assert_eq!(language(Some(Path::new("/a/notes.md"))), "Markdown");
        assert_eq!(language(Some(Path::new("todo.txt"))), "Plain text");
        assert_eq!(language(Some(Path::new("main.RS"))), "Rust");
        assert_eq!(language(None), "Plain text");
    }

    #[test]
    fn edits_are_undone_in_steps() {
        let mut document = Document::untitled("Untitled".into());
        for letter in ['a', 'b'] {
            document.before_edit(EditKind::Typing);
            document.content.perform(iced::widget::text_editor::Action::Edit(
                iced::widget::text_editor::Edit::Insert(letter),
            ));
            document.changed();
        }
        document.before_edit(EditKind::Other);
        document.content.perform(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Enter,
        ));
        document.changed();
        assert_eq!(document.text(), "ab\n");
        assert!(document.undo());
        assert_eq!(document.text(), "ab");
        assert!(document.undo());
        assert_eq!(document.text(), "");
        assert!(!document.modified);
        assert!(document.redo());
        assert_eq!(document.text(), "ab");
    }

    #[test]
    fn saving_writes_the_whole_file_and_recovery_brings_changes_back() {
        let folder = std::env::temp_dir().join(format!("amity-editor-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // SAFETY: the tests of this module that read the environment run in this one test.
        unsafe { std::env::set_var("AMITY_STATE_DIR", folder.join("state")) };
        let file = folder.join("plan.md");
        std::fs::write(&file, "# Plan\n").unwrap();

        let mut document = Document::open(&file).unwrap();
        assert!(!document.modified && document.is_markdown());
        document.replace_at(Position { line: 0, column: 2 }, 4, "Spring plan");
        assert!(document.modified);
        assert_eq!(document.text(), "# Spring plan\n");
        document.keep();
        assert!(document.autosaved.is_some());
        // The file is untouched until it is saved; opened again, the changes come back.
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Plan\n");
        let again = Document::open(&file).unwrap();
        assert!(again.modified && again.autosaved.is_some());
        assert_eq!(again.text(), "# Spring plan\n");

        document.save().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Spring plan\n");
        assert!(!document.modified);
        let saved = Document::open(&file).unwrap();
        assert!(!saved.modified && saved.autosaved.is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
