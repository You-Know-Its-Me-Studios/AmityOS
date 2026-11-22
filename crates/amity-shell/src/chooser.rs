//! Opening and saving files (design screenshot 21): what the desktop portal's file chooser
//! asks for (`org.freedesktop.impl.portal.FileChooser`, which the shell serves), the folder
//! shown, its files and folders, the places and workspaces beside them, and where a file
//! like the one being saved is usually kept.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

/// What is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Files to open, or a folder (`directory`).
    Open { directory: bool, multiple: bool },
    /// Where to save one file.
    Save,
    /// A folder to save several files in (their names are given).
    SaveFiles,
}

/// A kind of file the application can open or save: glob patterns ("*.md") and MIME types.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub name: String,
    pub globs: Vec<String>,
    pub mimes: Vec<String>,
}

impl Filter {
    /// Whether a file's name is of this kind. MIME types are known by their names' endings.
    pub fn matches(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        self.globs
            .iter()
            .any(|glob| glob_matches(&glob.to_lowercase(), &lower))
            || self.mimes.iter().any(|mime| mime_matches(mime, &lower))
    }

    /// The ending a file of this kind is given when it is saved: ".md" for "*.md".
    pub fn ending(&self) -> Option<String> {
        self.globs.iter().find_map(|glob| {
            let ending = glob.strip_prefix('*')?;
            (ending.starts_with('.') && ending.len() > 1 && !ending.contains(['*', '?', '[']))
                .then(|| ending.to_owned())
        })
    }
}

/// `*` and `?` patterns.
fn glob_matches(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[char], name: &[char]) -> bool {
        match (pattern.first(), name.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&pattern[1..], name) || (!name.is_empty() && go(pattern, &name[1..])),
            (Some('?'), Some(_)) => go(&pattern[1..], &name[1..]),
            (Some(a), Some(b)) if a == b => go(&pattern[1..], &name[1..]),
            _ => false,
        }
    }
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    go(&pattern, &name)
}

/// A MIME type by the endings of names that have it (the common ones); `type/*` by its kind.
fn mime_matches(mime: &str, name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending).unwrap_or("");
    let of = |endings: &[&str]| endings.contains(&ending);
    match mime {
        "text/plain" => of(&[
            "txt", "text", "log", "md", "markdown", "rs", "toml", "json", "yaml", "yml", "ini", "conf", "csv",
        ]),
        "text/markdown" | "text/x-markdown" => of(&["md", "markdown", "mdown", "mkd"]),
        "text/html" => of(&["html", "htm"]),
        "text/csv" => of(&["csv"]),
        "application/json" => of(&["json"]),
        "application/pdf" => of(&["pdf"]),
        "image/png" => of(&["png"]),
        "image/jpeg" => of(&["jpg", "jpeg"]),
        "image/svg+xml" => of(&["svg"]),
        "image/*" => of(&[
            "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "tif", "tiff",
        ]),
        "audio/*" => of(&["mp3", "ogg", "flac", "wav", "opus", "m4a"]),
        "video/*" => of(&["mp4", "webm", "mkv", "mov", "avi"]),
        "text/*" => of(&["txt", "md", "markdown", "html", "htm", "csv", "log"]),
        _ => false,
    }
}

/// What the application asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub mode: Mode,
    pub title: String,
    /// The words on the button that confirms ("Save", "Open").
    pub accept: Option<String>,
    /// The name it suggests for the file being saved.
    pub name: String,
    /// The folder to start in.
    pub folder: Option<PathBuf>,
    /// The kinds of file, and the one chosen first.
    pub filters: Vec<Filter>,
    pub filter: Option<usize>,
    /// For several files saved at once: their names.
    pub files: Vec<String>,
}

/// A file or folder in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    pub kind: String,
    pub modified: Option<SystemTime>,
}

/// A place in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

/// Where a file like this one is usually kept, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub folder: PathBuf,
    pub reason: String,
}

/// What a press on a row did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Selected,
    /// It was selected already: a folder is opened, a file chosen.
    Activated,
}

/// The dialog's state.
#[derive(Clone, Debug)]
pub struct Chooser {
    pub request: Request,
    /// The application's name, as the user knows it.
    pub app: String,
    pub home: PathBuf,
    pub folder: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    /// The name typed (saving), or of the file selected (opening).
    pub name: String,
    pub filter: Option<usize>,
    /// Whether the list of formats is open.
    pub formats_open: bool,
    pub places: Vec<Place>,
    pub workspaces: Vec<Place>,
    pub suggestion: Option<Suggestion>,
    survey: Survey,
    /// The name of a folder being made.
    pub new_folder: Option<String>,
    pub problem: Option<String>,
    /// A file that is already there, which saving again replaces.
    pub replacing: Option<PathBuf>,
}

/// The most entries a folder shows.
const MOST: usize = 2000;

impl Chooser {
    pub fn new(
        request: Request,
        app: String,
        home: PathBuf,
        workspaces: Vec<Place>,
        last: Option<PathBuf>,
    ) -> Chooser {
        let places = ["", "Desktop", "Documents", "Downloads"]
            .iter()
            .map(|name| Place {
                name: if name.is_empty() {
                    "Home".to_owned()
                } else {
                    (*name).to_owned()
                },
                path: if name.is_empty() {
                    home.clone()
                } else {
                    home.join(name)
                },
            })
            .filter(|place| place.path.is_dir())
            .collect();
        let start = request
            .folder
            .clone()
            .filter(|folder| folder.is_dir())
            .or(last.filter(|folder| folder.is_dir()))
            .or_else(|| Some(home.join("Documents")).filter(|folder| folder.is_dir()))
            .unwrap_or_else(|| home.clone());
        let filter = request
            .filter
            .filter(|index| *index < request.filters.len())
            .or_else(|| (!request.filters.is_empty()).then_some(0));
        let survey = if request.mode == Mode::Save {
            survey(&workspaces, &home)
        } else {
            Survey::default()
        };
        let suggestion = suggest(&request.name, &survey);
        let mut chooser = Chooser {
            name: request.name.clone(),
            request,
            app,
            home,
            folder: start.clone(),
            entries: Vec::new(),
            selected: None,
            filter,
            formats_open: false,
            places,
            workspaces,
            suggestion,
            survey,
            new_folder: None,
            problem: None,
            replacing: None,
        };
        chooser.go(start);
        chooser
    }

    /// Whether files are shown (not when a folder is chosen).
    fn shows_files(&self) -> bool {
        !matches!(
            self.request.mode,
            Mode::Open { directory: true, .. } | Mode::SaveFiles
        )
    }

    /// The name typed: the suggestion follows it.
    pub fn rename(&mut self, name: String) {
        if self.request.mode == Mode::Save {
            self.suggestion = suggest(&name, &self.survey);
        }
        self.name = name;
        self.replacing = None;
        self.problem = None;
    }

    /// Shows a folder.
    pub fn go(&mut self, folder: PathBuf) {
        let filter = self
            .filter
            .and_then(|index| self.request.filters.get(index))
            .cloned();
        match list(&folder, filter.as_ref(), self.shows_files()) {
            Ok(entries) => {
                self.entries = entries;
                self.folder = folder;
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        self.selected = None;
        self.replacing = None;
        self.new_folder = None;
    }

    /// The folder's path as steps from the home folder ("projects", "garden-app", "docs"),
    /// or from the root outside it.
    pub fn crumbs(&self) -> Vec<(String, PathBuf)> {
        let (start, rest) = match self.folder.strip_prefix(&self.home) {
            Ok(rest) => (("Home".to_owned(), self.home.clone()), rest.to_owned()),
            Err(_) => (
                ("/".to_owned(), PathBuf::from("/")),
                self.folder.strip_prefix("/").unwrap_or(&self.folder).to_owned(),
            ),
        };
        let mut path = start.1.clone();
        let mut crumbs: Vec<(String, PathBuf)> = rest
            .components()
            .map(|part| {
                path.push(part);
                (part.as_os_str().to_string_lossy().into_owned(), path.clone())
            })
            .collect();
        if crumbs.is_empty() {
            crumbs.push(start);
        }
        crumbs
    }

    /// The place or workspace the folder is in (the closest), shown selected.
    pub fn current_place(&self) -> Option<PathBuf> {
        self.places
            .iter()
            .chain(&self.workspaces)
            .filter(|place| self.folder.starts_with(&place.path))
            .max_by_key(|place| place.path.components().count())
            .map(|place| place.path.clone())
    }

    /// A press on a row: selects it, or, when it was selected, opens the folder or chooses
    /// the file.
    pub fn press(&mut self, index: usize) -> Pressed {
        let Some(entry) = self.entries.get(index).cloned() else {
            return Pressed::Selected;
        };
        if self.selected == Some(index) {
            if entry.folder {
                self.go(entry.path);
            }
            return Pressed::Activated;
        }
        self.selected = Some(index);
        self.replacing = None;
        self.problem = None;
        if !entry.folder && matches!(self.request.mode, Mode::Save | Mode::Open { .. }) {
            self.name = entry.name;
        }
        Pressed::Selected
    }

    /// Moves the selection by `step` rows.
    pub fn step(&mut self, step: i32) {
        if self.entries.is_empty() {
            return;
        }
        let last = self.entries.len() as i32 - 1;
        let next = match self.selected {
            Some(index) => (index as i32 + step).clamp(0, last),
            None if step > 0 => 0,
            None => last,
        } as usize;
        self.selected = Some(next);
        if !self.entries[next].folder && self.request.mode != Mode::SaveFiles {
            self.name = self.entries[next].name.clone();
        }
    }

    /// Chooses another format: the name being saved takes its ending.
    pub fn set_filter(&mut self, index: usize) {
        if index >= self.request.filters.len() {
            return;
        }
        self.filter = Some(index);
        self.formats_open = false;
        if self.request.mode == Mode::Save {
            if let Some(ending) = self.request.filters[index].ending() {
                let stem = match self.name.rsplit_once('.') {
                    Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
                    _ => self.name.clone(),
                };
                if !stem.is_empty() {
                    self.name = format!("{stem}{ending}");
                }
            }
        }
        let folder = self.folder.clone();
        self.go(folder);
    }

    /// Makes the folder whose name was typed, and shows it.
    pub fn make_folder(&mut self) {
        let Some(name) = self.new_folder.clone() else {
            return;
        };
        let name = name.trim().to_owned();
        if let Err(problem) = check_name(&name) {
            self.problem = Some(problem);
            return;
        }
        let path = self.folder.join(&name);
        match std::fs::create_dir(&path) {
            Ok(()) => self.go(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.problem = Some(format!("{name} is already there."));
            }
            Err(error) => self.problem = Some(format!("{name} could not be made: {}", reason(&error))),
        }
    }

    /// The confirm button: the files chosen, or what stands in the way (said in
    /// `problem`; a file that is already there is replaced on the second press).
    pub fn confirm(&mut self) -> Option<Vec<PathBuf>> {
        self.problem = None;
        match self.request.mode {
            Mode::Save => {
                let name = self.name.trim().to_owned();
                if let Err(problem) = check_name(&name) {
                    self.problem = Some(problem);
                    return None;
                }
                let path = self.folder.join(&name);
                if path.is_dir() {
                    self.go(path);
                    self.name.clear();
                    return None;
                }
                if path.exists() && self.replacing.as_deref() != Some(path.as_path()) {
                    self.problem = Some(format!("{name} is already there. Save again to replace it."));
                    self.replacing = Some(path);
                    return None;
                }
                Some(vec![path])
            }
            Mode::SaveFiles | Mode::Open { directory: true, .. } => {
                let folder = self
                    .selected
                    .and_then(|index| self.entries.get(index))
                    .filter(|entry| entry.folder)
                    .map(|entry| entry.path.clone())
                    .unwrap_or_else(|| self.folder.clone());
                if self.request.mode == Mode::SaveFiles {
                    Some(self.request.files.iter().map(|name| folder.join(name)).collect())
                } else {
                    Some(vec![folder])
                }
            }
            Mode::Open { .. } => {
                let typed = self.name.trim();
                let chosen = match self.selected.and_then(|index| self.entries.get(index)) {
                    Some(entry) if entry.name == typed || typed.is_empty() => Some(entry.path.clone()),
                    _ if !typed.is_empty() => {
                        let path = if typed.starts_with('/') {
                            PathBuf::from(typed)
                        } else if let Some(rest) = typed.strip_prefix("~/") {
                            self.home.join(rest)
                        } else {
                            self.folder.join(typed)
                        };
                        Some(path)
                    }
                    _ => None,
                };
                match chosen {
                    None => {
                        self.problem = Some("Choose a file to open.".to_owned());
                        None
                    }
                    Some(path) if path.is_dir() => {
                        self.go(path);
                        self.name.clear();
                        None
                    }
                    Some(path) if path.is_file() => Some(vec![path]),
                    Some(path) => {
                        let shown = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        self.problem = Some(format!("There is no {shown} here."));
                        None
                    }
                }
            }
        }
    }

    /// The words on the confirm button.
    pub fn accept_label(&self) -> String {
        if self.replacing.is_some() {
            return "Replace".to_owned();
        }
        if let Some(accept) = self.request.accept.as_ref().filter(|accept| !accept.is_empty()) {
            return accept.replace('_', "");
        }
        match self.request.mode {
            Mode::Save => "Save",
            Mode::SaveFiles => "Save here",
            Mode::Open { directory: true, .. } => "Choose",
            Mode::Open { .. } => "Open",
        }
        .to_owned()
    }
}

/// Whether a name can be given to a file or folder.
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Type a name first.".to_owned());
    }
    if name.contains('/') {
        return Err("A name cannot have \"/\" in it.".to_owned());
    }
    if name == "." || name == ".." {
        return Err(format!("\"{name}\" cannot be a name."));
    }
    if name.len() > 255 {
        return Err("That name is too long.".to_owned());
    }
    Ok(())
}

fn reason(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => "this folder is not yours to change".to_owned(),
        _ => {
            let text = error.to_string();
            text.split(" (os error").next().unwrap_or(&text).to_lowercase()
        }
    }
}

/// The folders and files of a folder (not hidden ones), folders first, the most recently
/// changed first; files of the chosen kind only.
pub fn list(folder: &Path, filter: Option<&Filter>, files: bool) -> Result<Vec<Entry>, String> {
    let read = std::fs::read_dir(folder).map_err(|error| {
        let name = folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| folder.display().to_string());
        format!("{name} could not be read: {}", reason(&error))
    })?;
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let path = item.path();
            let metadata = std::fs::metadata(&path).ok()?;
            let folder = metadata.is_dir();
            if !folder && (!files || filter.is_some_and(|filter| !filter.matches(&name))) {
                return None;
            }
            Some(Entry {
                kind: if folder {
                    "Folder".to_owned()
                } else {
                    kind_of(&name)
                },
                modified: metadata.modified().ok(),
                name,
                path,
                folder,
            })
        })
        .take(MOST)
        .collect();
    entries.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| b.modified.cmp(&a.modified))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

/// What kind of file a name says it is.
pub fn kind_of(name: &str) -> String {
    let ending = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => ending.to_lowercase(),
        _ => return "File".to_owned(),
    };
    match ending.as_str() {
        "md" | "markdown" | "mdown" | "mkd" => "Markdown",
        "txt" | "text" => "Text",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif" | "tif" | "tiff" => "Image",
        "pdf" => "PDF",
        "mp3" | "ogg" | "flac" | "wav" | "opus" | "m4a" => "Audio",
        "mp4" | "webm" | "mkv" | "mov" | "avi" => "Video",
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "bz2" => "Archive",
        "rs" => "Rust",
        "js" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "py" => "Python",
        "json" => "JSON",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "sh" => "Shell script",
        "csv" => "Spreadsheet",
        _ => return format!("{} file", ending.to_uppercase()),
    }
    .to_owned()
}

/// When a file was last changed, as the list shows it: the time today, the day this week,
/// the date this year, the date with its year before.
pub fn modified_label(modified: Option<SystemTime>, now: chrono::DateTime<chrono::Local>) -> String {
    let Some(modified) = modified else {
        return String::new();
    };
    let when: chrono::DateTime<chrono::Local> = modified.into();
    let days = (now.date_naive() - when.date_naive()).num_days();
    if days == 0 {
        when.format("%H:%M").to_string()
    } else if (1..7).contains(&days) {
        when.format("%a").to_string()
    } else if when.format("%Y").to_string() == now.format("%Y").to_string() {
        when.format("%b %-d").to_string()
    } else {
        when.format("%b %-d, %Y").to_string()
    }
}

/// The folders where files might go, with the names of their files: read once when the
/// dialog opens, so that the suggestion follows the name as it is typed.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    folders: Vec<(PathBuf, bool, Vec<String>)>,
}

/// Reads the user's workspaces (and Documents) three folders deep, skipping hidden folders
/// and those of build output, at most 3000 folders.
pub fn survey(workspaces: &[Place], home: &Path) -> Survey {
    let mut roots: Vec<(PathBuf, bool)> = workspaces
        .iter()
        .map(|place| (place.path.clone(), true))
        .collect();
    roots.push((home.join("Documents"), false));
    let mut folders = Vec::new();
    let mut looked = 0usize;
    for (root, workspace) in roots {
        let mut waiting = vec![(root, 0usize)];
        while let Some((folder, depth)) = waiting.pop() {
            looked += 1;
            if looked > 3000 {
                break;
            }
            let Ok(read) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut names = Vec::new();
            for item in read.flatten() {
                let name = item.file_name().to_string_lossy().to_lowercase();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(kind) = item.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    let skipped =
                        ["node_modules", "target", "build", "dist", "vendor"].contains(&name.as_str());
                    if depth < 3 && !skipped {
                        waiting.push((item.path(), depth + 1));
                    }
                } else if names.len() < 500 {
                    names.push(name);
                }
            }
            folders.push((folder, workspace, names));
        }
    }
    Survey { folders }
}

/// Where a file named so is usually kept: the surveyed folder with the most files of the
/// same kind of name ("onboarding-spec.md" goes where the other "-spec.md" files are), and
/// why. A rule on this computer, not Amity Cloud: nothing is sent anywhere.
pub fn suggest(name: &str, survey: &Survey) -> Option<Suggestion> {
    let (stem, ending) = name
        .trim()
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())?;
    let ending = ending.to_lowercase();
    let word = stem
        .rsplit(['-', '_', ' ', '.'])
        .next()
        .filter(|word| word.len() >= 3 && word.chars().all(char::is_alphabetic))
        .map(str::to_lowercase);
    let mut best: Option<(usize, usize, &PathBuf, bool)> = None;
    for (folder, workspace, names) in &survey.folders {
        let (mut same_kind, mut same_word) = (0usize, 0usize);
        for file in names {
            let Some((file_stem, file_ending)) = file.rsplit_once('.') else {
                continue;
            };
            if file_ending != ending {
                continue;
            }
            same_kind += 1;
            if word
                .as_deref()
                .is_some_and(|word| file_stem.rsplit(['-', '_', ' ', '.']).next() == Some(word))
            {
                same_word += 1;
            }
        }
        let better = best
            .is_none_or(|(word_count, kind_count, _, _)| (same_word, same_kind) > (word_count, kind_count));
        if better && (same_word >= 2 || same_kind >= 3) {
            best = Some((same_word, same_kind, folder, *workspace));
        }
    }
    let (same_word, _, folder, workspace) = best?;
    let place = if workspace { "this project" } else { "Documents" };
    let reason = match word.filter(|_| same_word >= 2) {
        Some(word) => {
            let many = if word.ends_with('s') {
                word
            } else {
                format!("{word}s")
            };
            format!("Matches the other {many} in {place}")
        }
        None => format!("Where the other {} files in {place} are", kind_of(name)),
    };
    Some(Suggestion {
        folder: folder.clone(),
        reason,
    })
}

/// A file's address for the portal: `file://` and its path, with what is not allowed in
/// an address written as `%XX`.
pub fn uri(path: &Path) -> String {
    let mut text = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        let keep = byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(byte);
        if keep {
            text.push(char::from(*byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

/// A folder or file as the portal sends it: bytes, ending in a zero.
pub fn path_from_bytes(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    (!bytes.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("amity-chooser-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn save(name: &str) -> Request {
        Request {
            mode: Mode::Save,
            title: "Save as".into(),
            accept: None,
            name: name.into(),
            folder: None,
            filters: vec![
                Filter {
                    name: "Markdown (.md)".into(),
                    globs: vec!["*.md".into()],
                    mimes: vec![],
                },
                Filter {
                    name: "Text (.txt)".into(),
                    globs: vec!["*.txt".into()],
                    mimes: vec![],
                },
            ],
            filter: None,
            files: vec![],
        }
    }

    #[test]
    fn filters_match_names_and_give_endings() {
        let markdown = Filter {
            name: "Markdown".into(),
            globs: vec!["*.md".into(), "*.MARKDOWN".into()],
            mimes: vec![],
        };
        assert!(markdown.matches("notes.md") && markdown.matches("Notes.Markdown"));
        assert!(!markdown.matches("notes.txt"));
        assert_eq!(markdown.ending().as_deref(), Some(".md"));
        let images = Filter {
            name: "Images".into(),
            globs: vec![],
            mimes: vec!["image/*".into()],
        };
        assert!(images.matches("a.PNG") && !images.matches("a.md"));
        assert_eq!(images.ending(), None);
        assert!(glob_matches("img_??.png", "img_01.png") && !glob_matches("img_??.png", "img_1.png"));
    }

    #[test]
    fn kinds_and_dates() {
        assert_eq!(kind_of("auth-spec.md"), "Markdown");
        assert_eq!(kind_of("archive.tar"), "Archive");
        assert_eq!(kind_of("Makefile"), "File");
        assert_eq!(kind_of(".bashrc"), "File");
        assert_eq!(kind_of("data.xyz"), "XYZ file");
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 11, 20, 23, 0, 0).unwrap();
        let at = |y, m, d| {
            Some(SystemTime::from(
                chrono::Local.with_ymd_and_hms(y, m, d, 10, 5, 0).unwrap(),
            ))
        };
        assert_eq!(modified_label(at(2026, 11, 20), now), "10:05");
        assert_eq!(modified_label(at(2026, 11, 17), now), "Tue");
        assert_eq!(modified_label(at(2026, 11, 12), now), "Nov 12");
        assert_eq!(modified_label(at(2025, 10, 30), now), "Oct 30, 2025");
    }

    #[test]
    fn addresses_and_paths() {
        assert_eq!(
            uri(Path::new("/home/a/My notes/ünï.md")),
            "file:///home/a/My%20notes/%C3%BCn%C3%AF.md"
        );
        assert_eq!(path_from_bytes(b"/home/a\0"), Some(PathBuf::from("/home/a")));
        assert_eq!(path_from_bytes(b"\0"), None);
    }

    #[test]
    fn a_name_like_others_is_suggested_where_they_are() {
        let home = folder("suggest");
        let docs = home.join("projects/garden-app/docs");
        std::fs::create_dir_all(docs.join("designs")).unwrap();
        for file in ["watering-notes.md", "layout-notes.md", "roadmap.md"] {
            std::fs::write(docs.join(file), "x").unwrap();
        }
        std::fs::create_dir_all(home.join("projects/garden-app/src")).unwrap();
        std::fs::write(home.join("projects/garden-app/src/main.rs"), "x").unwrap();
        let workspaces = vec![Place {
            name: "garden-app".into(),
            path: home.join("projects/garden-app"),
        }];
        let surveyed = survey(&workspaces, &home);
        let suggestion = suggest("planting-notes.md", &surveyed).unwrap();
        assert_eq!(suggestion.folder, docs);
        assert_eq!(suggestion.reason, "Matches the other notes in this project");
        // Nothing like it anywhere: nothing is suggested.
        assert_eq!(suggest("budget.ods", &surveyed), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn saving_asks_before_replacing_and_takes_the_formats_ending() {
        let home = folder("save");
        std::fs::create_dir_all(home.join("Documents/old")).unwrap();
        std::fs::write(home.join("Documents/plan.md"), "x").unwrap();
        std::fs::write(home.join("Documents/list.txt"), "x").unwrap();
        let mut chooser = Chooser::new(save("plan.md"), "Editor".into(), home.clone(), vec![], None);
        assert_eq!(chooser.folder, home.join("Documents"));
        // Markdown is chosen first: the text file is not listed.
        assert_eq!(
            chooser
                .entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["old", "plan.md"]
        );
        assert_eq!(chooser.confirm(), None);
        assert!(chooser.problem.as_deref().unwrap().contains("already there"));
        assert_eq!(chooser.accept_label(), "Replace");
        assert_eq!(chooser.confirm(), Some(vec![home.join("Documents/plan.md")]));
        chooser.set_filter(1);
        assert_eq!(chooser.name, "plan.txt");
        assert_eq!(
            chooser
                .entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["old", "list.txt"]
        );
        // A press selects a row, a second press opens the folder.
        assert_eq!(chooser.press(0), Pressed::Selected);
        assert_eq!(chooser.press(0), Pressed::Activated);
        assert_eq!(chooser.folder, home.join("Documents/old"));
        assert_eq!(
            chooser
                .crumbs()
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["Documents", "old"]
        );
        chooser.new_folder = Some("drafts".into());
        chooser.make_folder();
        assert_eq!(chooser.folder, home.join("Documents/old/drafts"));
        chooser.name = "a/b".into();
        assert_eq!(chooser.confirm(), None);
        assert!(chooser.problem.is_some());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn opening_chooses_a_file_or_goes_into_a_folder() {
        let home = folder("open");
        std::fs::create_dir_all(home.join("Documents/inner")).unwrap();
        std::fs::write(home.join("Documents/a.md"), "x").unwrap();
        let request = Request {
            mode: Mode::Open {
                directory: false,
                multiple: false,
            },
            filters: vec![],
            ..save("")
        };
        let mut chooser = Chooser::new(request, "Editor".into(), home.clone(), vec![], None);
        assert_eq!(chooser.confirm(), None);
        chooser.step(1);
        chooser.step(1);
        assert_eq!(chooser.name, "a.md");
        assert_eq!(chooser.confirm(), Some(vec![home.join("Documents/a.md")]));
        chooser.name = "inner".into();
        chooser.selected = None;
        assert_eq!(chooser.confirm(), None);
        assert_eq!(chooser.folder, home.join("Documents/inner"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
