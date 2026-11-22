//! The files an application used last, for its menu on the taskbar (design screenshot
//! 20): from the list of recently used files that applications keep for the session
//! (`~/.local/share/recently-used.xbel`, the freedesktop.org bookmark format that GTK and
//! KDE applications write), each file with the applications that used it.

use std::path::{Path, PathBuf};

/// A file in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    pub path: PathBuf,
    /// When it was last used, as the list writes it (an ISO 8601 time, which sorts).
    pub when: String,
    /// The applications that used it, by the names they give themselves.
    pub applications: Vec<String>,
}

/// The value of `name="…"` in a tag's text.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

/// A `file://` address as a path: `%20` and the like read.
fn path_of(href: &str) -> Option<PathBuf> {
    let rest = href.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&rest[at + 1..at + 3], 16) {
                out.push(byte);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at]);
        at += 1;
    }
    let text = String::from_utf8(out).ok()?;
    text.starts_with('/').then(|| PathBuf::from(text))
}

/// The entities XML writes in attributes.
fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The files of a `recently-used.xbel` text, the most recently used first.
pub fn list(text: &str) -> Vec<Used> {
    let mut found = Vec::new();
    for part in text.split("<bookmark ").skip(1).take(5000) {
        let end = part.find("</bookmark>").unwrap_or(part.len());
        let bookmark = &part[..end];
        let Some(head_end) = bookmark.find('>') else {
            continue;
        };
        let head = &bookmark[..head_end];
        let Some(path) = attribute(head, "href")
            .map(unescape)
            .and_then(|href| path_of(&href))
        else {
            continue;
        };
        let when = attribute(head, "modified")
            .or_else(|| attribute(head, "visited"))
            .unwrap_or("")
            .to_owned();
        let applications = bookmark
            .split("<bookmark:application ")
            .skip(1)
            .filter_map(|application| attribute(application, "name").map(unescape))
            .collect();
        found.push(Used {
            path,
            when,
            applications,
        });
    }
    found.sort_by(|a, b| b.when.cmp(&a.when));
    found
}

/// The list of the session's user, at `home`.
pub fn read(home: &Path) -> Vec<Used> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let file = data.join("recently-used.xbel");
    // A list that is too big to be one is not read.
    match std::fs::metadata(&file) {
        Ok(metadata) if metadata.len() <= 8 * 1024 * 1024 => std::fs::read_to_string(&file)
            .map(|text| list(&text))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The files an application used last that are still there, at most `limit`: those
/// whose list names it by one of `names` (its name, its program), compared without
/// regard to case.
pub fn of_application(used: &[Used], names: &[&str], limit: usize) -> Vec<PathBuf> {
    let names: Vec<String> = names
        .iter()
        .filter(|name| !name.is_empty())
        .map(|name| name.to_lowercase())
        .collect();
    used.iter()
        .filter(|file| {
            file.applications
                .iter()
                .any(|application| names.contains(&application.to_lowercase()))
        })
        .filter(|file| file.path.is_file())
        .map(|file| file.path.clone())
        .take(limit)
        .collect()
}

/// Where a file is, for its row in a menu: the name of the project it is in (the nearest
/// folder above it that holds a Git repository, below the home folder), else the name of
/// its folder, "Home" for the home folder itself.
pub fn place_of(path: &Path, home: Option<&Path>) -> String {
    let parent = path.parent();
    let mut folder = parent;
    while let Some(here) = folder {
        if Some(here) == home || here.parent().is_none() {
            break;
        }
        if here.join(".git").exists() {
            return name_of(here);
        }
        folder = here.parent();
    }
    match parent {
        Some(parent) if Some(parent) == home => "Home".to_owned(),
        Some(parent) => name_of(parent),
        None => String::new(),
    }
}

fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks">
  <bookmark href="file:///home/u/projects/web/src/route.ts" added="2026-11-20T10:00:00Z" modified="2026-11-21T09:00:00Z" visited="2026-11-21T09:00:00Z">
    <info><metadata owner="http://freedesktop.org">
      <bookmark:applications>
        <bookmark:application name="Text Editor" exec="&apos;gnome-text-editor %u&apos;" modified="2026-11-21T09:00:00Z" count="3"/>
      </bookmark:applications>
    </metadata></info>
  </bookmark>
  <bookmark href="file:///home/u/My%20Notes/plan.md" added="2026-11-19T10:00:00Z" modified="2026-11-21T11:00:00Z" visited="2026-11-21T11:00:00Z">
    <info><metadata owner="http://freedesktop.org">
      <bookmark:applications>
        <bookmark:application name="Text Editor" exec="x" modified="x" count="1"/>
        <bookmark:application name="Files" exec="y" modified="y" count="1"/>
      </bookmark:applications>
    </metadata></info>
  </bookmark>
  <bookmark href="https://example.org/" modified="2026-11-22T00:00:00Z"></bookmark>
</xbel>"#;

    #[test]
    fn the_list_is_read_most_recent_first() {
        let used = list(LIST);
        assert_eq!(used.len(), 2);
        assert_eq!(used[0].path, PathBuf::from("/home/u/My Notes/plan.md"));
        assert_eq!(used[0].applications, ["Text Editor", "Files"]);
        assert_eq!(used[1].path, PathBuf::from("/home/u/projects/web/src/route.ts"));
        assert!(list("not a list").is_empty());
    }

    #[test]
    fn an_applications_files_are_those_that_are_still_there() {
        let folder = std::env::temp_dir().join(format!("amity-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let there = folder.join("there.txt");
        std::fs::write(&there, "x").unwrap();
        let used = vec![
            Used {
                path: folder.join("gone.txt"),
                when: "2".into(),
                applications: vec!["Text Editor".into()],
            },
            Used {
                path: there.clone(),
                when: "1".into(),
                applications: vec!["text editor".into()],
            },
        ];
        assert_eq!(of_application(&used, &["Text Editor"], 3), [there.clone()]);
        assert!(of_application(&used, &["Files"], 3).is_empty());
        // A file in a project is shown with the project's name; one elsewhere with its
        // folder's; one in the home folder with "Home".
        let project = folder.join("game");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::create_dir_all(project.join("src")).unwrap();
        assert_eq!(place_of(&project.join("src/main.rs"), Some(&folder)), "game");
        assert_eq!(place_of(&there, Some(&folder)), "Home");
        assert_eq!(
            place_of(&there, None),
            folder.file_name().unwrap().to_string_lossy()
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
