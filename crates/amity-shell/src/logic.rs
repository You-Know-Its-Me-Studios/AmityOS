//! Rules of the shell that do not depend on how anything is drawn.

use amity_apps::DesktopEntry;
use amity_ipc::{ShellMessage, WindowInfo};

/// What a press on a taskbar entry does (§2.6, one window per entry): the
/// focused window is minimized, any other is focused, which also restores it.
pub fn task_action(window: &WindowInfo, focused: Option<u64>) -> ShellMessage {
    if focused == Some(window.id) && !window.minimized {
        ShellMessage::Minimize { id: window.id }
    } else {
        ShellMessage::Activate { id: window.id }
    }
}

/// Taskbar order: by window id, which is creation order. Unlike the use
/// order, it does not change when focus moves, so entries stay put.
pub fn task_order(windows: &[WindowInfo]) -> Vec<&WindowInfo> {
    let mut ordered: Vec<&WindowInfo> = windows.iter().collect();
    ordered.sort_by_key(|window| window.id);
    ordered
}

/// Moves the launcher selection without wrapping (§3.3).
pub fn move_selection(selected: usize, count: usize, down: bool) -> usize {
    if count == 0 {
        0
    } else if down {
        (selected + 1).min(count - 1)
    } else {
        selected.saturating_sub(1).min(count - 1)
    }
}

/// First result shown when `selected` is highlighted: results scroll a page
/// at a time (§3.4).
pub fn page_start(selected: usize, rows: usize) -> usize {
    if rows == 0 {
        0
    } else {
        selected / rows * rows
    }
}

/// The name to show for a window's application: the installed application
/// with that desktop file ID or window class, otherwise a readable form of
/// the identifier.
pub fn application_name(app_id: &str, catalogue: &[DesktopEntry]) -> String {
    let wanted = app_id.to_lowercase();
    if !wanted.is_empty() {
        let known = catalogue.iter().find(|entry| {
            entry.id.to_lowercase() == wanted
                || entry
                    .startup_wm_class
                    .as_ref()
                    .is_some_and(|class| class.to_lowercase() == wanted)
        });
        if let Some(entry) = known {
            return entry.name.clone();
        }
    }
    // "org.example.TextEditor" -> "TextEditor", "foot" -> "Foot".
    let last = app_id.rsplit('.').next().unwrap_or(app_id).trim();
    let mut chars = last.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Application".to_owned(),
    }
}

/// Up to two initials for the tile that stands in for an application icon.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let letters: String = match words.as_slice() {
        [] => "?".to_owned(),
        [single] => single.chars().take(2).collect(),
        [first, .., last] => first.chars().take(1).chain(last.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// Shortens text to `limit` characters, ending in an ellipsis when cut.
pub fn ellipsize(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_owned()
    } else {
        let mut cut: String = text.chars().take(limit.saturating_sub(1)).collect();
        cut.truncate(cut.trim_end().len());
        cut.push('…');
        cut
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn window(id: u64, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: "foot".into(),
            minimized,
            maximized: false,
            fullscreen: false,
            output: None,
        }
    }

    fn entry(id: &str, name: &str, class: Option<&str>) -> DesktopEntry {
        DesktopEntry {
            id: id.into(),
            name: name.into(),
            generic_name: None,
            comment: None,
            exec: "x".into(),
            icon: None,
            terminal: false,
            path: None,
            startup_wm_class: class.map(str::to_owned),
            categories: vec![],
            keywords: vec![],
            source: PathBuf::new(),
        }
    }

    // shell-behaviour.md §2.6, entries with one window
    #[test]
    fn a_taskbar_press_minimizes_the_focused_window_and_focuses_any_other() {
        assert_eq!(
            task_action(&window(1, false), Some(1)),
            ShellMessage::Minimize { id: 1 }
        );
        assert_eq!(
            task_action(&window(1, false), Some(2)),
            ShellMessage::Activate { id: 1 }
        );
        assert_eq!(
            task_action(&window(1, false), None),
            ShellMessage::Activate { id: 1 }
        );
        // A minimized window is restored by focusing it.
        assert_eq!(
            task_action(&window(1, true), None),
            ShellMessage::Activate { id: 1 }
        );
        assert_eq!(
            task_action(&window(1, true), Some(1)),
            ShellMessage::Activate { id: 1 }
        );
    }

    #[test]
    fn taskbar_entries_keep_creation_order() {
        let windows = [window(3, false), window(1, true), window(2, false)];
        let ids: Vec<u64> = task_order(&windows).iter().map(|window| window.id).collect();
        assert_eq!(ids, [1, 2, 3]);
    }

    // §3.3: Up and Down clamp, no wrap
    #[test]
    fn launcher_selection_is_clamped() {
        assert_eq!(move_selection(0, 3, true), 1);
        assert_eq!(move_selection(2, 3, true), 2);
        assert_eq!(move_selection(0, 3, false), 0);
        assert_eq!(move_selection(2, 3, false), 1);
        assert_eq!(move_selection(5, 0, true), 0);
        assert_eq!(move_selection(9, 3, false), 2);
    }

    // §3.4: page-wise scrolling
    #[test]
    fn launcher_results_scroll_by_page() {
        assert_eq!(page_start(0, 8), 0);
        assert_eq!(page_start(7, 8), 0);
        assert_eq!(page_start(8, 8), 8);
        assert_eq!(page_start(17, 8), 16);
        assert_eq!(page_start(3, 0), 0);
    }

    #[test]
    fn application_names_come_from_installed_applications() {
        let catalogue = [
            entry("code", "Visual Studio Code", Some("Code")),
            entry("google-chrome", "Google Chrome", Some("Google-chrome")),
            entry("org.blender.Blender", "Blender", None),
        ];
        assert_eq!(application_name("Code", &catalogue), "Visual Studio Code");
        assert_eq!(application_name("code", &catalogue), "Visual Studio Code");
        assert_eq!(application_name("google-chrome", &catalogue), "Google Chrome");
        assert_eq!(application_name("org.blender.Blender", &catalogue), "Blender");
        // Unknown applications get a readable form of their identifier.
        assert_eq!(application_name("foot", &catalogue), "Foot");
        assert_eq!(
            application_name("org.example.TextEditor", &catalogue),
            "TextEditor"
        );
        assert_eq!(application_name("", &catalogue), "Application");
    }

    #[test]
    fn initials_and_ellipsis() {
        assert_eq!(initials("Visual Studio Code"), "VC");
        assert_eq!(initials("Blender"), "BL");
        assert_eq!(initials("foot"), "FO");
        assert_eq!(initials("amity-web"), "AW");
        assert_eq!(initials("  "), "?");
        assert_eq!(ellipsize("short", 10), "short");
        assert_eq!(ellipsize("exactly ten", 11), "exactly ten");
        assert_eq!(ellipsize("a rather long window title", 12), "a rather lo…");
        assert_eq!(ellipsize("cut after space here", 11), "cut after…");
    }
}
