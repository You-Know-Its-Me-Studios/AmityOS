//! Development-only: what the shell shows, written to a file for tests.
//!
//! When `AMITY_SHELL_STATE_FILE` names a file, the shell writes a JSON description of
//! what it shows there after every change, replacing the file in one step. Tests on the
//! headless compositor read it to see what a key or a press did (`tooling/shell_test.sh`).
//! The variable is not set in a session.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::{
    app::{SearchRow, Shell},
    model::{AmityLink, LauncherMode, PowerChoice, WorkspaceKind},
};

pub const STATE_FILE_ENV: &str = "AMITY_SHELL_STATE_FILE";

/// The file to write to, when the environment names one.
pub fn state_file() -> Option<PathBuf> {
    std::env::var_os(STATE_FILE_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn launcher(shell: &Shell) -> Value {
    let state = &shell.prompt;
    let rows: Vec<String> = shell
        .search_rows()
        .iter()
        .map(|row| match row {
            SearchRow::App(entry) => entry.name.clone(),
            SearchRow::File(file) => file.name.clone(),
        })
        .collect();
    json!({
        "mode": match state.mode {
            LauncherMode::Amity => "amity",
            LauncherMode::Search => "search",
            LauncherMode::Clone => "clone",
        },
        "query": shell.query,
        "workspace": state.workspace.map(|kind| match kind {
            WorkspaceKind::Web => "web",
            WorkspaceKind::Game => "game",
            WorkspaceKind::Mobile => "mobile",
            WorkspaceKind::Design => "design",
        }),
        "projects": state.projects.iter().map(|project| project.name.clone()).collect::<Vec<_>>(),
        "project": state.project,
        "link": match state.link {
            AmityLink::Cloud => "cloud",
            AmityLink::StandIn => "stand_in",
            AmityLink::Offline => "offline",
            AmityLink::SignedOut => "signed_out",
        },
        "folder": state.folder,
        "tools": state.tools,
        "notice": state.notice.as_ref().map(|notice| json!({ "text": notice.text, "failed": notice.failed })),
        "error": shell.launch_error,
        "busy": state.busy,
        "rows": rows,
        "selected": shell.selected,
    })
}

/// What the shell shows.
pub fn state(shell: &Shell) -> Value {
    json!({
        "launcher": shell.launcher_open().then(|| launcher(shell)),
        "chooser": shell.chooser().map(|chooser| json!({
            "mode": format!("{:?}", chooser.request.mode),
            "title": chooser.request.title,
            "app": chooser.app,
            "folder": chooser.folder,
            "entries": chooser.entries.iter().map(|entry| (entry.name.clone(), entry.kind.clone(), entry.folder)).collect::<Vec<_>>(),
            "selected": chooser.selected,
            "name": chooser.name,
            "filter": chooser.filter,
            "formats": chooser.request.filters.iter().map(|filter| filter.name.clone()).collect::<Vec<_>>(),
            "formats_open": chooser.formats_open,
            "places": chooser.places.iter().map(|place| place.name.clone()).collect::<Vec<_>>(),
            "workspaces": chooser.workspaces.iter().map(|place| place.name.clone()).collect::<Vec<_>>(),
            "current_place": chooser.current_place(),
            "crumbs": chooser.crumbs().into_iter().map(|(name, _)| name).collect::<Vec<_>>(),
            "suggestion": chooser.suggestion.as_ref().map(|suggestion| (suggestion.folder.clone(), suggestion.reason.clone())),
            "new_folder": chooser.new_folder,
            "problem": chooser.problem,
            "accept": chooser.accept_label(),
        })),
        "power": shell.power_dialog().map(|dialog| json!({
            "choice": match dialog.choice {
                PowerChoice::ShutDown => "shut_down",
                PowerChoice::Restart => "restart",
                PowerChoice::Sleep => "sleep",
                PowerChoice::SignOut => "sign_out",
            },
            "user": dialog.user,
            "unsaved": dialog.unsaved.len(),
            "unsaved_apps": dialog.unsaved.iter().map(|app| (app.app.clone(), app.file.clone(), app.saveable)).collect::<Vec<_>>(),
            "confirm": crate::logic::confirm_label(
                dialog.choice,
                dialog.unsaved.iter().filter(|app| app.saveable).count(),
                dialog.unsaved.iter().filter(|app| !app.saveable).count(),
            ),
            "error": dialog.error,
        })),
        "sheet": shell.sheet_state().map(|sheet| json!({
            "query": sheet.query,
            "rows": sheet
                .shown
                .iter()
                .flat_map(|group| group.rows.iter().map(|row| row.label.clone()))
                .collect::<Vec<_>>(),
            "keys": sheet
                .shown
                .iter()
                .flat_map(|group| group.rows.iter().map(|row| row.caps.join(" ")))
                .collect::<Vec<_>>(),
        })),
        "calendar": shell.calendar_state().map(|calendar| json!({
            "weekday": calendar.weekday,
            "date": calendar.date,
            "month": calendar.month,
            "days": calendar.weeks.iter().flatten().flatten().count(),
            "first_week": calendar.weeks[0],
            "today": calendar.today,
            "marked": calendar.marked,
            "events": calendar
                .events
                .iter()
                .map(|event| format!("{} | {}", event.title, event.when))
                .collect::<Vec<_>>(),
            "clocks": calendar
                .clocks
                .iter()
                .map(|(city, time)| format!("{city} {time}"))
                .collect::<Vec<_>>(),
            "focus": calendar.focus,
            "focusing": calendar.focusing,
        })),
        "offline": shell.offline_dialog().map(|dialog| json!({
            "detail": dialog.detail,
            "waiting": dialog.waiting,
            "listed": dialog.listed,
            "trying": dialog.trying,
        })),
        "taskbar": {
            "apps": shell.taskbar().apps.iter().map(|app| app.name.clone()).collect::<Vec<_>>(),
            "prompt": shell.taskbar().sections.prompt,
            "time": shell.taskbar().time,
            "amity": shell.taskbar().agent.detail,
            "offline": shell.taskbar().offline,
            "calendar_open": shell.taskbar().calendar_open,
            "wifi_open": shell.taskbar().wifi_open,
            "status": {
                "wifi": shell.taskbar().status.wifi,
                "volume": shell.taskbar().status.volume,
                "battery": shell.taskbar().status.battery.map(|(charge, charging)| json!([charge, charging])),
            },
        },
        "wifi": shell.wifi_picker().map(|picker| {
            let wifi = picker.wifi.as_ref();
            json!({
                "read": wifi.is_some(),
                "panel": shell.wifi_panel().map(|(left, top, width, height)| json!([left, top, width, height])),
                "button": picker.button,
                "device": wifi.and_then(|wifi| wifi.device.clone()),
                "enabled": wifi.is_some_and(|wifi| wifi.enabled),
                "connected": wifi.and_then(|wifi| wifi.connected.as_ref()).map(|network| network.ssid.clone()),
                "address": wifi.and_then(|wifi| wifi.address.clone()),
                "others": wifi
                    .map(|wifi| wifi.others.iter().map(|network| network.ssid.clone()).collect::<Vec<_>>())
                    .unwrap_or_default(),
                "kept": wifi.map(|wifi| wifi.kept.clone()).unwrap_or_default(),
                "says": wifi.and_then(|wifi| wifi.problem.clone()),
                "chosen": picker.chosen,
                "naming": picker.naming,
                // What was typed is not written anywhere: only how much of it there is.
                "password_length": picker.password.chars().count(),
                "shown": picker.shown,
                "busy": picker.busy,
                "problem": picker.problem,
            })
        }),
        "control": shell.control_centre().map(|centre| json!({
            "wifi": centre.wifi.as_ref().map(|wifi| json!({
                "enabled": wifi.enabled,
                "connected": wifi.connected.as_ref().map(|network| network.ssid.clone()),
            })),
            "bluetooth": centre.bluetooth,
            "brightness": centre.backlight.as_ref().map(|light| light.level),
            "cpu": centre.cpu,
            "memory": centre.memory,
            "battery": centre.battery.as_ref().map(crate::machine::battery_line),
            "focus_until": shell.focus_end(),
            "busy": centre.busy,
            "problem": centre.problem,
        })),
        "notifications": shell.kept_titles(),
        "serving": shell.serving(),
        "menu": shell.menu_rows().map(|(rows, highlighted, place)| json!({
            "rows": rows,
            "highlighted": highlighted,
            "place": place,
        })),
        "pinned": shell.taskbar_apps().0,
        "buttons": shell.taskbar_apps().1,
        "identified": shell.identified(),
        "workspace": shell.workspace_titles(),
        "overview": shell.overview_state(),
        "capture": shell.capture_state(),
        "install": shell.install_state(),
        "lock": shell.lock_state(),
        "snap": shell.snap_state(),
        "crash": shell.crash_dialog().map(|dialog| json!({
            "name": dialog.name,
            "body": dialog.body,
            "amity": dialog.amity_title,
            "details_open": dialog.details_open,
            "lines": dialog.lines,
            "include": dialog.include,
            "sent": dialog.sent,
            "reopen": dialog.reopen,
        })),
        "desktop": shell.desktop_items().iter().map(|(name, selected)| json!({
            "name": name,
            "selected": selected,
        })).collect::<Vec<_>>(),
        "kept_back": shell.kept_back(),
        "toasts": shell.toast_titles(),
    })
}

/// Writes the state, replacing the file in one step. A test tool: failures are not
/// reported.
pub fn write(path: &Path, shell: &Shell) {
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, state(shell).to_string()).is_ok() {
        let _ = std::fs::rename(&partial, path);
    }
}
