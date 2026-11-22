//! Which application opens a file: the user's and the system's choices
//! (`mimeapps.list`), else the first installed application that says it opens files of
//! that type (`MimeType=` in its desktop entry). Types are known by the names' endings.

use std::path::{Path, PathBuf};

use amity_apps::DesktopEntry;

/// A file's type by its name.
pub fn mime_type(path: &Path, folder: bool) -> &'static str {
    if folder {
        return "inode/directory";
    }
    let ending = path
        .extension()
        .map(|ending| ending.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ending.as_str() {
        "md" | "markdown" => "text/markdown",
        "txt" | "log" | "cfg" | "ini" | "conf" | "gd" | "godot" | "tscn" | "tres" => "text/plain",
        "rs" => "text/rust",
        "js" | "mjs" => "text/javascript",
        "ts" | "tsx" => "text/x-typescript",
        "py" => "text/x-python",
        "json" => "application/json",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "sh" => "application/x-shellscript",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The types a desktop entry says it opens.
fn types_of(entry: &DesktopEntry) -> Vec<String> {
    std::fs::read_to_string(&entry.source)
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("MimeType=").map(str::to_owned))
        })
        .map(|line| {
            line.split(';')
                .filter(|kind| !kind.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The `mimeapps.list` files, the user's first.
fn lists() -> Vec<PathBuf> {
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = from("HOME").unwrap_or_default();
    let config = from("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let data = from("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let mut lists = vec![
        config.join("mimeapps.list"),
        data.join("applications/mimeapps.list"),
    ];
    for folder in std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned())
        .split(':')
    {
        if !folder.is_empty() {
            lists.push(Path::new(folder).join("applications/mimeapps.list"));
        }
    }
    lists
}

/// The default of a type in a `mimeapps.list`'s text.
pub fn default_in(text: &str, kind: &str) -> Option<String> {
    let mut in_defaults = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_defaults = line == "[Default Applications]";
            continue;
        }
        if in_defaults {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == kind {
                    return value
                        .split(';')
                        .map(str::trim)
                        .find(|id| !id.is_empty())
                        .map(|id| id.trim_end_matches(".desktop").to_owned());
                }
            }
        }
    }
    None
}

/// The application that opens files of a type.
pub fn opener<'a>(kind: &str, catalogue: &'a [DesktopEntry]) -> Option<&'a DesktopEntry> {
    for list in lists() {
        if let Some(id) = std::fs::read_to_string(list)
            .ok()
            .and_then(|text| default_in(&text, kind))
        {
            if let Some(entry) = catalogue.iter().find(|entry| entry.id == id) {
                return Some(entry);
            }
        }
    }
    let family = kind.split('/').next().unwrap_or("");
    catalogue
        .iter()
        .find(|entry| types_of(entry).iter().any(|known| known == kind))
        .or_else(|| {
            // A text file of a type no one names: whoever opens plain text.
            (family == "text")
                .then(|| {
                    catalogue
                        .iter()
                        .find(|entry| types_of(entry).iter().any(|known| known == "text/plain"))
                })
                .flatten()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_read_from_their_section() {
        let text = "[Added Associations]\ntext/plain=other.desktop\n[Default Applications]\ntext/plain=org.amityos.Editor.desktop;gedit.desktop\n";
        assert_eq!(
            default_in(text, "text/plain").as_deref(),
            Some("org.amityos.Editor")
        );
        assert_eq!(default_in(text, "image/png"), None);
        assert_eq!(mime_type(Path::new("a/player.gd"), false), "text/plain");
        assert_eq!(mime_type(Path::new("a"), true), "inode/directory");
    }
}
