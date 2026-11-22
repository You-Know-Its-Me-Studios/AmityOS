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

/// First row shown when `selected` is highlighted: the launcher's search goes on a page
/// at a time (§3.4).
pub fn page_start(selected: usize, rows: usize) -> usize {
    if rows == 0 {
        0
    } else {
        selected / rows * rows
    }
}

/// The installed application a window belongs to: the one with its desktop file ID or
/// window class.
pub fn entry_for<'a>(app_id: &str, catalogue: &'a [DesktopEntry]) -> Option<&'a DesktopEntry> {
    let wanted = app_id.to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    catalogue.iter().find(|entry| {
        entry.id.to_lowercase() == wanted
            || entry
                .startup_wm_class
                .as_ref()
                .is_some_and(|class| class.to_lowercase() == wanted)
    })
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

/// The command that carries out a choice of the power dialog; empty when it cannot be
/// carried out. `session` is the login session's id (`XDG_SESSION_ID`): signing out
/// ends that session and no other.
pub fn power_command(choice: crate::model::PowerChoice, session: Option<&str>) -> Vec<String> {
    use crate::model::PowerChoice;
    let words: &[&str] = match (choice, session.map(str::trim)) {
        (PowerChoice::ShutDown, _) => &["systemctl", "poweroff"],
        (PowerChoice::Restart, _) => &["systemctl", "reboot"],
        (PowerChoice::Sleep, _) => &["systemctl", "suspend"],
        (PowerChoice::SignOut, Some(session)) if !session.is_empty() && !session.starts_with('-') => {
            return vec![
                "loginctl".to_owned(),
                "terminate-session".to_owned(),
                session.to_owned(),
            ];
        }
        (PowerChoice::SignOut, _) => &[],
    };
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// What the dialog's confirming button says: the choice, after saving when there is
/// unsaved work.
/// The confirm button's words: "Save all and shut down" when applications can be asked to
/// save, "Shut down anyway" when others hold back what would be lost, else the action.
pub fn confirm_label(choice: crate::model::PowerChoice, saveable: usize, others: usize) -> String {
    let action = choice.label();
    if saveable == 0 {
        return if others == 0 {
            action.to_owned()
        } else {
            format!("{action} anyway")
        };
    }
    let mut letters = action.chars();
    let first = letters
        .next()
        .map(|c| c.to_lowercase().to_string())
        .unwrap_or_default();
    format!("Save all and {first}{}", letters.as_str())
}

/// The name people know a user by: the first part of the comment in the user's line of
/// `/etc/passwd`, or the user name when there is none.
pub fn real_name(passwd: &str, user: &str) -> String {
    passwd
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            (fields.next()? == user).then(|| fields.nth(3))?
        })
        .filter_map(|comment| comment.split(',').next())
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or(user)
        .to_owned()
}

/// How long ago something was, as the launcher says it: "now", "2m", "1h", "Yesterday",
/// "3d", "2w", "1y".
pub fn time_ago(seconds: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match seconds {
        s if s < MINUTE => "now".to_owned(),
        s if s < HOUR => format!("{}m", s / MINUTE),
        s if s < DAY => format!("{}h", s / HOUR),
        s if s < 2 * DAY => "Yesterday".to_owned(),
        s if s < 7 * DAY => format!("{}d", s / DAY),
        s if s < 365 * DAY => format!("{}w", s / (7 * DAY)),
        s => format!("{}y", s / (365 * DAY)),
    }
}

/// The address of a Git repository in `text`, when it is one that can be handed to Git:
/// a URL of a scheme Git fetches from, or `user@host:path`. Nothing that Git would read
/// as an option, and nothing with spaces in it.
pub fn repository_address(text: &str) -> Option<&str> {
    let text = text.trim();
    if text.starts_with('-') || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    // What names the computer: "user@host:port" of a URL, or "user@host" before the
    // colon of the short form.
    let url = ["https://", "http://", "ssh://", "git://"]
        .iter()
        .find_map(|scheme| text.strip_prefix(scheme));
    let authority = match url {
        Some(rest) => rest.split('/').next().unwrap_or(""),
        None if text.contains("://") => return None,
        None => {
            let (host, path) = text.split_once(':')?;
            if !host.contains('@') || host.contains('/') || path.is_empty() {
                return None;
            }
            host
        }
    };
    // The program that connects is handed the host: one that begins with "-" would be
    // read as an option there.
    let host = authority.rsplit('@').next().unwrap_or("");
    (!host.is_empty() && !host.starts_with('-') && !authority.starts_with('-')).then_some(text)
}

/// Whether the computer has a way to the internet: a default route, for IPv4 or IPv6,
/// that is in use. `ipv4` and `ipv6` are the kernel's tables as `/proc/net/route` and
/// `/proc/net/ipv6_route` give them. Without one, Amity cannot be reached because
/// nothing can be ("No internet connection", design screenshot 15).
pub fn has_default_route(ipv4: &str, ipv6: &str) -> bool {
    const UP: u32 = 0x1;
    const REJECT: u32 = 0x200;
    let flags = |text: &str| u32::from_str_radix(text, 16).unwrap_or(0);
    // Iface Destination Gateway Flags RefCnt Use Metric Mask ...
    let by_ipv4 = ipv4.lines().skip(1).any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.len() >= 8 && fields[1] == "00000000" && fields[7] == "00000000" && flags(fields[3]) & UP != 0
    });
    // destination prefix source prefix next-hop metric refcount use flags device
    let by_ipv6 = ipv6.lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.len() >= 10
            && fields[0].chars().all(|digit| digit == '0')
            && fields[1] == "00"
            && fields[9] != "lo"
            && flags(fields[8]) & UP != 0
            && flags(fields[8]) & REJECT == 0
    });
    by_ipv4 || by_ipv6
}

/// The name of the folder a clone of `address` gets: what the address ends in, without
/// ".git". `None` when that is not a name a folder can safely have.
pub fn clone_folder_name(address: &str) -> Option<&str> {
    let last = address.trim_end_matches('/').rsplit(['/', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty() && !name.starts_with(['-', '.'])).then_some(name)
}

/// `text` without the names and passwords that addresses in it carry
/// ("https://name:password@host/"): for showing what Git said.
pub fn without_credentials(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        clean.push_str(before);
        // Up to the end of what names the computer.
        let end = after
            .find(|c: char| c == '/' || c == '\'' || c == '"' || c.is_whitespace())
            .unwrap_or(after.len());
        let authority = &after[..end];
        clean.push_str(authority.rsplit('@').next().unwrap_or(authority));
        rest = &after[end..];
    }
    clean.push_str(rest);
    clean
}

/// The kinds of application Amity can use that are installed, by the categories of
/// their desktop entries.
pub fn tools(catalogue: &[DesktopEntry]) -> Vec<&'static str> {
    [
        ("Terminal", "TerminalEmulator"),
        ("Files", "FileManager"),
        ("Browser", "WebBrowser"),
    ]
    .into_iter()
    .filter(|(_, category)| terminal_like(catalogue, category).is_some())
    .map(|(name, _)| name)
    .collect()
}

/// The first installed application of a category.
fn terminal_like<'a>(catalogue: &'a [DesktopEntry], category: &str) -> Option<&'a DesktopEntry> {
    catalogue
        .iter()
        .find(|entry| entry.categories.iter().any(|found| found == category))
}

/// The terminal among the installed applications.
pub fn terminal(catalogue: &[DesktopEntry]) -> Option<&DesktopEntry> {
    terminal_like(catalogue, "TerminalEmulator")
}

/// What the launcher says about Amity running commands (Settings > Amity).
pub fn commands_chip(allowance: amity_config::Allowance) -> &'static str {
    match allowance {
        amity_config::Allowance::Ask => "Ask before running commands",
        amity_config::Allowance::Allowed => "Runs commands without asking",
        amity_config::Allowance::Never => "Never runs commands",
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn times_are_said_the_short_way() {
        let said: Vec<String> = [
            0,
            59,
            120,
            3_599,
            3_600,
            86_399,
            86_400,
            2 * 86_400,
            6 * 86_400,
            20 * 86_400,
            400 * 86_400,
        ]
        .into_iter()
        .map(time_ago)
        .collect();
        assert_eq!(
            said,
            [
                "now",
                "now",
                "2m",
                "59m",
                "1h",
                "23h",
                "Yesterday",
                "2d",
                "6d",
                "2w",
                "1y"
            ]
        );
    }

    #[test]
    fn only_addresses_git_fetches_from_are_cloned() {
        for address in [
            "https://example.org/team/project.git",
            " git@example.org:team/project.git ",
            "ssh://git@example.org/team/project",
            "git://example.org/project",
        ] {
            assert_eq!(repository_address(address), Some(address.trim()), "{address}");
        }
        for not_one in [
            "",
            "https://",
            "project",
            "--upload-pack=touch /tmp/x",
            "-u https://example.org/x",
            "https://example.org/a b",
            "file:///etc",
            "ext::sh -c touch% /tmp/x",
            "C:/Users/x",
            "host:path",
            "a/b@c:d",
            // A host that the connecting program would read as an option.
            "ssh://-oProxyCommand=touch/x",
            "ssh://git@-oProxyCommand=touch/x",
            "git@-oProxyCommand=touch:x",
            "-oProxyCommand=touch@host:x",
        ] {
            assert_eq!(repository_address(not_one), None, "{not_one}");
        }
        // A name and password in the address are Git's to use.
        let with_password = "https://name:secret@example.org/team/project.git";
        assert_eq!(repository_address(with_password), Some(with_password));
        assert_eq!(
            repository_address("ssh://[::1]:22/x.git"),
            Some("ssh://[::1]:22/x.git")
        );
    }

    #[test]
    fn a_clone_goes_to_a_folder_named_after_the_repository() {
        for (address, name) in [
            ("https://example.org/team/project.git", "project"),
            ("https://example.org/team/project/", "project"),
            ("git@example.org:team/project.git", "project"),
            ("git@example.org:project.git", "project"),
            ("ssh://example.org:22/tools", "tools"),
        ] {
            assert_eq!(clone_folder_name(address), Some(name), "{address}");
        }
        for address in [
            "https://example.org/.git",
            "https://example.org/team/..",
            "https://example.org/team/.hidden.git",
            "https://example.org/team/-rf",
        ] {
            assert_eq!(clone_folder_name(address), None, "{address}");
        }
    }

    #[test]
    fn a_default_route_is_a_way_to_the_internet() {
        let header = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n";
        let local = "eth0\t0000A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        let default = "eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n";
        assert!(has_default_route(&format!("{header}{default}{local}"), ""));
        // Only the local network, or nothing at all.
        assert!(!has_default_route(&format!("{header}{local}"), ""));
        assert!(!has_default_route(header, ""));
        assert!(!has_default_route("", ""));

        let zeros = "00000000000000000000000000000000";
        let hop = "fe800000000000000000000000000001";
        let v6 = |flags: &str, device: &str| {
            format!("{zeros} 00 {zeros} 00 {hop} 00000064 00000001 00000000 {flags} {device}\n")
        };
        assert!(has_default_route(header, &v6("00000003", "eth0")));
        // The kernel's "no route" entry and the loopback are no way out.
        assert!(!has_default_route(header, &v6("00200200", "lo")));
        assert!(!has_default_route(header, &v6("00000201", "eth0")));
        let link_local = format!("fe800000000000000000000000000000 40 {zeros} 00 {zeros} 00000100 00000001 00000000 00000001 eth0\n");
        assert!(!has_default_route(header, &link_local));
    }

    #[test]
    fn what_git_said_is_shown_without_passwords() {
        assert_eq!(
            without_credentials(
                "fatal: unable to access 'https://name:secret@example.org/x.git/': Could not resolve host"
            ),
            "fatal: unable to access 'https://example.org/x.git/': Could not resolve host"
        );
        assert_eq!(
            without_credentials("https://a:b@one.example/x and ssh://git@two.example:22/y"),
            "https://one.example/x and ssh://two.example:22/y"
        );
        assert_eq!(
            without_credentials("destination path 'demo' already exists"),
            "destination path 'demo' already exists"
        );
    }

    // §3.4: the search goes on page by page
    #[test]
    fn launcher_results_scroll_by_page() {
        assert_eq!(page_start(0, 9), 0);
        assert_eq!(page_start(8, 9), 0);
        assert_eq!(page_start(9, 9), 9);
        assert_eq!(page_start(20, 9), 18);
        assert_eq!(page_start(3, 0), 0);
    }

    #[test]
    fn the_launcher_names_the_installed_kinds_of_tools() {
        let with = |id: &str, categories: &[&str]| DesktopEntry {
            categories: categories.iter().map(|c| (*c).to_owned()).collect(),
            ..entry(id, id, None)
        };
        let catalogue = [
            with("foot", &["System", "TerminalEmulator"]),
            with("firefox", &["Network", "WebBrowser"]),
            with("gimp", &["Graphics"]),
        ];
        assert_eq!(tools(&catalogue), ["Terminal", "Browser"]);
        assert_eq!(terminal(&catalogue).map(|entry| entry.id.as_str()), Some("foot"));
        assert!(tools(&[]).is_empty() && terminal(&[]).is_none());
        assert_eq!(
            commands_chip(amity_config::Allowance::Ask),
            "Ask before running commands"
        );
    }

    fn window(id: u64, minimized: bool) -> WindowInfo {
        WindowInfo {
            id,
            title: format!("Window {id}"),
            app_id: "foot".into(),
            minimized,
            maximized: false,
            fullscreen: false,
            output: None,
            space: 1,
            place: None,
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

    #[test]
    fn the_power_dialog_runs_one_command_per_choice() {
        use crate::model::PowerChoice;
        let command = |choice, session| power_command(choice, session).join(" ");
        assert_eq!(command(PowerChoice::ShutDown, Some("3")), "systemctl poweroff");
        assert_eq!(command(PowerChoice::Restart, None), "systemctl reboot");
        assert_eq!(command(PowerChoice::Sleep, None), "systemctl suspend");
        assert_eq!(
            command(PowerChoice::SignOut, Some(" c2 ")),
            "loginctl terminate-session c2"
        );
        // Without a session there is nothing to sign out of, and nothing else is ended.
        assert!(power_command(PowerChoice::SignOut, None).is_empty());
        assert!(power_command(PowerChoice::SignOut, Some("")).is_empty());
        assert!(power_command(PowerChoice::SignOut, Some("--all")).is_empty());
    }

    #[test]
    fn the_confirming_button_names_the_choice() {
        use crate::model::PowerChoice;
        assert_eq!(confirm_label(PowerChoice::ShutDown, 0, 0), "Shut down");
        assert_eq!(
            confirm_label(PowerChoice::ShutDown, 2, 1),
            "Save all and shut down"
        );
        assert_eq!(confirm_label(PowerChoice::SignOut, 1, 0), "Save all and sign out");
        assert_eq!(confirm_label(PowerChoice::Restart, 0, 0), "Restart");
        assert_eq!(confirm_label(PowerChoice::Restart, 0, 1), "Restart anyway");
    }

    #[test]
    fn a_user_is_called_by_the_name_in_the_passwd_file() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nada:x:1000:1000:Ada Lovelace,,,:/home/ada:/bin/bash\nbob:x:1001:1001::/home/bob:/bin/sh\nadaline:x:1002:1002:Someone Else:/home/adaline:/bin/sh\n";
        assert_eq!(real_name(passwd, "ada"), "Ada Lovelace");
        assert_eq!(real_name(passwd, "bob"), "bob");
        assert_eq!(real_name(passwd, "nobody-here"), "nobody-here");
        assert_eq!(real_name("", "ada"), "ada");
    }
}
