//! The content of the design references, for the design verification.
//!
//! `AMITY_SHELL_FIXTURE=NN` makes the shell show the state of reference screenshot NN
//! instead of the system's state, so that a capture can be compared with the reference.
//! Nothing here is shown in a normal session.

use std::path::PathBuf;

use amity_ui::icon::Art;

use crate::model::{
    Agent, AgentKind, AmityLink, AppButton, CalendarState, DesktopItem, Dim, LauncherState, Mark,
    OfflineDialog, Picture, PowerChoice, PowerDialog, Press, Project, Sections, SheetState, Status, Taskbar,
    Toast, ToastAction, ToastKind, UnsavedApp, WorkspaceKind,
};

pub const FIXTURE_ENV: &str = "AMITY_SHELL_FIXTURE";

/// The shell state of one reference screenshot.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub taskbar: Taskbar,
    pub desktop: Vec<DesktopItem>,
    pub toasts: Vec<Toast>,
    /// How the wallpaper is veiled, as it is behind windows and dialogs.
    pub dim: Dim,
    /// The power dialog, open.
    pub power: Option<PowerDialog>,
    /// The launcher, open, and the text in its field.
    pub launcher: Option<(LauncherState, String)>,
    /// The dialog that says Amity cannot be reached, open.
    pub offline: Option<OfflineDialog>,
    /// The shortcut sheet, open.
    pub sheet: Option<SheetState>,
    /// The calendar above the clock, open.
    pub calendar: Option<CalendarState>,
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
        offline: false,
        calendar_open: false,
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
        dim: Dim::None,
        power: None,
        launcher: None,
        offline: None,
        sheet: None,
        calendar: None,
    }
}

/// The reduced taskbar over a dimmed wallpaper: the surroundings of an application
/// window in most references. `time` is the clock of that screenshot.
fn behind_a_window(time: &str) -> Fixture {
    Fixture {
        taskbar: taskbar(Sections::REDUCED, time),
        desktop: Vec::new(),
        toasts: Vec::new(),
        dim: Dim::Window,
        power: None,
        launcher: None,
        offline: None,
        sheet: None,
        calendar: None,
    }
}

/// Screenshot 02: the launcher over the bare desktop, with a request typed.
fn launcher() -> Fixture {
    let project = |name: &str, location: &str, kind: WorkspaceKind, when: &str| Project {
        name: name.to_owned(),
        path: PathBuf::from(location.replacen('~', "/home/amity", 1)),
        location: location.to_owned(),
        kind: Some(kind),
        when: when.to_owned(),
    };
    let state = LauncherState {
        workspace: Some(WorkspaceKind::Web),
        projects: vec![
            project("amity-web", "~/projects/amity-web", WorkspaceKind::Web, "2m"),
            project("skyline-platformer", "~/games/skyline", WorkspaceKind::Game, "1h"),
            project(
                "tidy-mobile",
                "~/projects/tidy-mobile",
                WorkspaceKind::Mobile,
                "Yesterday",
            ),
        ],
        link: AmityLink::Cloud,
        folder: "~/projects".to_owned(),
        folder_path: PathBuf::from("/home/amity/projects"),
        tools: vec!["Terminal", "Files", "Browser"],
        has_build: true,
        ..LauncherState::default()
    };
    Fixture {
        taskbar: taskbar(Sections::REDUCED, "22:58"),
        desktop: Vec::new(),
        toasts: Vec::new(),
        dim: Dim::None,
        power: None,
        launcher: Some((
            state,
            "Scaffold a Godot 2D platformer with a save system".to_owned(),
        )),
        offline: None,
        sheet: None,
        calendar: None,
    }
}

/// Screenshot 15: Amity cannot be reached. The dialog that says so stands on the veiled
/// desktop, two requests wait, and the taskbar shows the state.
fn amity_offline() -> Fixture {
    let mut bar = taskbar(
        Sections {
            agent: true,
            ..Sections::REDUCED
        },
        "23:40",
    );
    bar.agent = AmityLink::Offline.agent();
    bar.offline = true;
    Fixture {
        taskbar: bar,
        desktop: Vec::new(),
        toasts: Vec::new(),
        dim: Dim::Dialog,
        power: None,
        launcher: None,
        offline: Some(OfflineDialog {
            detail: "No internet connection · last connected 23:02".to_owned(),
            // The reference says how many wait, not what they are.
            waiting: vec![
                "Scaffold a Godot 2D platformer with a save system".to_owned(),
                "Explain the last build error".to_owned(),
            ],
            listed: false,
            trying: false,
        }),
        sheet: None,
        calendar: None,
    }
}

/// Screenshot 27: the shortcut sheet over the bare desktop, with every shortcut as the
/// design has it and nothing searched. The reference shows all of them alike, so none is
/// faint here.
fn shortcut_sheet() -> Fixture {
    let mut sheet = SheetState::of(&amity_config::shortcuts::Shortcuts::default());
    for group in sheet.groups.iter_mut().chain(sheet.shown.iter_mut()) {
        for row in &mut group.rows {
            row.available = true;
        }
    }
    Fixture {
        taskbar: taskbar(Sections::REDUCED, "23:52"),
        desktop: Vec::new(),
        toasts: Vec::new(),
        dim: Dim::None,
        power: None,
        launcher: None,
        offline: None,
        sheet: Some(sheet),
        calendar: None,
    }
}

/// Screenshot 25: the calendar above the clock on the bare desktop, at 23:49 on Friday
/// the 20th of November 2026, with the events and clocks of the reference.
fn calendar_popover() -> Fixture {
    let listed = |title: &str, when: &str, calendar: usize| crate::calendar::Listed {
        title: title.to_owned(),
        when: when.to_owned(),
        calendar,
    };
    let clock = |city: &str, time: &str| (city.to_owned(), time.to_owned());
    let mut bar = taskbar(Sections::REDUCED, "23:49");
    bar.calendar_open = true;
    Fixture {
        taskbar: bar,
        desktop: Vec::new(),
        toasts: Vec::new(),
        dim: Dim::None,
        power: None,
        launcher: None,
        offline: None,
        sheet: None,
        calendar: Some(CalendarState {
            weekday: "Friday".to_owned(),
            date: "20 November 2026".to_owned(),
            month: "November".to_owned(),
            weeks: crate::calendar::month_grid(2026, 11),
            today: Some(20),
            marked: [12, 18, 21, 25].into_iter().collect(),
            events: vec![
                listed("Sprint review", "10:00 – 10:45 · amity-web", 0),
                listed("Playtest skyline", "15:30 – 16:30 · build 0.4", 1),
                listed("Design handoff: tidy-mobile", "Tomorrow 11:00", 2),
            ],
            clocks: vec![
                clock("San Francisco", "15:49"),
                clock("New York", "18:49"),
                clock("Tokyo", "08:49"),
            ],
            focus: "25:00".to_owned(),
            focusing: false,
        }),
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
        dim: Dim::None,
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
        launcher: None,
        offline: None,
        sheet: None,
        calendar: None,
    }
}

/// The fixture of a reference screenshot, by its number.
pub fn load(name: &str) -> Option<Fixture> {
    Some(match name {
        "01" => desktop(),
        "02" => launcher(),
        "14" => power_dialog(),
        "15" => amity_offline(),
        "25" => calendar_popover(),
        "27" => shortcut_sheet(),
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
        assert_eq!(fixture.dim, Dim::None);
    }

    #[test]
    fn unknown_fixtures_are_refused() {
        assert!(load("99").is_none());
        assert!(load("").is_none());
    }
}
