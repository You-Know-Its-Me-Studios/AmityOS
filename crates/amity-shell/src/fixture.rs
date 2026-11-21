//! The content of the design references, for the design verification.
//!
//! `AMITY_SHELL_FIXTURE=NN` makes the shell show the state of reference screenshot NN
//! instead of the system's state, so that a capture can be compared with the reference.
//! Nothing here is shown in a normal session.

use amity_ui::icon::Art;

use crate::model::{
    Agent, AgentKind, AppButton, DesktopItem, Mark, Picture, PowerChoice, PowerDialog, Press, Sections,
    Status, Taskbar, Toast, ToastAction, ToastKind, UnsavedApp,
};

pub const FIXTURE_ENV: &str = "AMITY_SHELL_FIXTURE";

/// The shell state of one reference screenshot.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub taskbar: Taskbar,
    pub desktop: Vec<DesktopItem>,
    pub toasts: Vec<Toast>,
    /// Whether the wallpaper is dimmed, as it is behind windows and dialogs.
    pub dimmed: bool,
    /// The power dialog, open.
    pub power: Option<PowerDialog>,
}

fn app(name: &str, art: Art, mark: Mark) -> AppButton {
    AppButton {
        name: name.to_owned(),
        picture: Picture::Art(art),
        mark,
        press: Press::Nothing,
    }
}

fn item(name: &str, art: Art, selected: bool) -> DesktopItem {
    DesktopItem {
        name: name.to_owned(),
        picture: Picture::Art(art),
        selected,
        path: None,
    }
}

fn taskbar(sections: Sections, time: &str) -> Taskbar {
    Taskbar {
        sections,
        apps: Vec::new(),
        agent: Agent {
            kind: AgentKind::Ready,
            detail: "cloud".to_owned(),
        },
        status: Status::default(),
        workspace: "Personal".to_owned(),
        time: time.to_owned(),
        date: "Fri 20 Nov".to_owned(),
        icon_scale: 1.0,
    }
}

/// 01 - Desktop.
fn desktop() -> Fixture {
    let mut bar = taskbar(Sections::FULL, "23:09");
    bar.apps = vec![
        app("Files", Art::Files, Mark::Active),
        app("Amity Code", Art::Code, Mark::Running),
        app("Terminal", Art::Terminal, Mark::Running),
        app("Browser", Art::Browser, Mark::None),
        app("Images", Art::Images, Mark::None),
        app("Notes", Art::Notes, Mark::None),
        app("Settings", Art::Settings, Mark::None),
    ];
    bar.status = Status {
        wifi: Some(true),
        volume: Some(0.7),
        battery: Some((0.86, false)),
    };
    Fixture {
        taskbar: bar,
        // Column by column, as the desktop fills.
        desktop: vec![
            item("Home", Art::Home, false),
            item("PROJECT", Art::Project, true),
            item("README.txt", Art::Document, false),
            item("IQ202035", Art::Folder, false),
            item("IQ202745", Art::Folder, false),
            item("IQ203432", Art::Folder, false),
            item("Modern review 000427", Art::Folder, false),
            item("Modern review 002037", Art::Folder, false),
            item("Modern review 012816", Art::Folder, false),
        ],
        toasts: vec![Toast {
            id: 1,
            kind: ToastKind::Success,
            title: "Build passed".to_owned(),
            detail: "amity-web · main · 48s".to_owned(),
            age: "2 min ago".to_owned(),
            actions: vec![
                ToastAction {
                    label: "Open preview".to_owned(),
                    key: "preview".to_owned(),
                },
                ToastAction {
                    label: "View log".to_owned(),
                    key: "log".to_owned(),
                },
            ],
        }],
        dimmed: false,
        power: None,
    }
}

/// The reduced taskbar over a dimmed wallpaper: the surroundings of an application
/// window in most references. `time` is the clock of that screenshot.
fn behind_a_window(time: &str) -> Fixture {
    Fixture {
        taskbar: taskbar(Sections::REDUCED, time),
        desktop: Vec::new(),
        toasts: Vec::new(),
        dimmed: true,
        power: None,
    }
}

/// Screenshot 14: the power dialog over the bare desktop, with unsaved work.
fn power_dialog() -> Fixture {
    let unsaved = |app: &str, art: Art, file: &str| UnsavedApp {
        app: app.to_owned(),
        picture: Picture::Art(art),
        file: file.to_owned(),
    };
    Fixture {
        taskbar: taskbar(Sections::REDUCED, "23:20"),
        desktop: Vec::new(),
        toasts: Vec::new(),
        dimmed: false,
        power: Some(PowerDialog {
            choice: PowerChoice::ShutDown,
            user: "Amity User".to_owned(),
            since: "09:12".to_owned(),
            unsaved: vec![
                unsaved("Amity Code", Art::Code, "route.ts"),
                unsaved("Editor", Art::Document, "notes.md"),
            ],
            amity_tasks: 1,
            error: None,
        }),
    }
}

/// The fixture of a reference screenshot, by its number.
pub fn load(name: &str) -> Option<Fixture> {
    Some(match name {
        "01" => desktop(),
        "14" => power_dialog(),
        "07" => behind_a_window("23:20"),
        "08" => behind_a_window("23:24"),
        "11" => behind_a_window("23:31"),
        "12" => behind_a_window("23:35"),
        "16" => behind_a_window("23:42"),
        "17" => behind_a_window("23:44"),
        "18" => behind_a_window("23:46"),
        "19" => behind_a_window("23:47"),
        "21" => behind_a_window("23:42"),
        "28" => behind_a_window("23:40"),
        "29" => behind_a_window("23:41"),
        "30" => behind_a_window("23:42"),
        "31" => behind_a_window("23:43"),
        "32" => behind_a_window("23:44"),
        "33" => behind_a_window("23:40"),
        "34" => behind_a_window("23:41"),
        "35" => behind_a_window("23:42"),
        "36" => behind_a_window("23:43"),
        "37" => behind_a_window("23:44"),
        "38" => behind_a_window("23:45"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_fixture_has_the_content_of_screenshot_01() {
        let fixture = load("01").expect("fixture 01");
        assert_eq!(fixture.taskbar.apps.len(), 7);
        assert_eq!(fixture.desktop.len(), 9);
        assert_eq!(fixture.desktop.iter().filter(|item| item.selected).count(), 1);
        assert_eq!(fixture.toasts[0].actions.len(), 2);
        assert!(!fixture.dimmed);
    }

    #[test]
    fn unknown_fixtures_are_refused() {
        assert!(load("99").is_none());
        assert!(load("").is_none());
    }
}
