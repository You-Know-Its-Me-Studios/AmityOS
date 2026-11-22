//! The windows each Space had, and how they come back after a reboot
//! (docs/specs/session-restore.md, decision 0011).
//!
//! Each Space's window records are kept in its records folder (`records/session.json`),
//! written whole by the compositor after changes and at shutdown. The counter of window
//! ids is in the catalogue (`next_window`), which is saved first: the counter only grows,
//! so a record never has an id at or past a counter that was saved.
//!
//! Ported rules: at most 64 records over all Spaces; flags are minimized (bit 0),
//! maximized (bit 1) and active (bit 2) and nothing else; geometry is logical, with the
//! restore rectangle of a maximized window, and a width of 0 or less is no geometry; the
//! argument is at most 1023 bytes without NUL. A Space's file that breaks a rule is left
//! as it is and reported; the other Spaces' records still come back.

use std::{
    collections::{BTreeMap, HashSet},
    fmt, fs, io,
};

use serde::{Deserialize, Serialize};

use crate::{
    catalog::{Catalog, SpaceId},
    places::Places,
};

/// At most this many records over all Spaces.
pub const RECORDS: usize = 64;
/// At most this many launches wait to be made at once.
pub const QUEUE: usize = 32;
/// The longest argument, in bytes.
pub const ARGUMENT_BYTES: usize = 1023;
/// The longest application id, in bytes.
pub const APPLICATION_BYTES: usize = 255;
/// A requested window id is taken if it is below the counter plus this.
pub const REQUEST_WINDOW: u64 = 64;
/// The largest session file.
pub const FILE_BYTES: u64 = 160 * 1024;
pub const MINIMIZED: u8 = 1 << 0;
pub const MAXIMIZED: u8 = 1 << 1;
pub const ACTIVE: u8 = 1 << 2;
const VERSION: u32 = 1;

/// One window as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Its application: the window's app id, which names its desktop entry (the entry's
    /// id without `.desktop`, or its `StartupWMClass`).
    pub app: String,
    pub space: SpaceId,
    /// Its window id; 0 until one is given (a launch that has no window yet).
    pub window: u64,
    pub flags: u8,
    /// Logical geometry; for a maximized window its restore rectangle. `w <= 0` is none.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The application's last reported state (a folder, a document, an address), or the
    /// argument it was started with.
    #[serde(default)]
    pub argument: String,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    space: SpaceId,
    records: Vec<Record>,
}

/// What is wrong with a record, given the counter of window ids.
pub fn check(record: &Record, counter: u64) -> Result<(), String> {
    if record.window == 0 || record.window >= counter {
        return Err(format!("window {} is not an id that was given", record.window));
    }
    if record.app.is_empty()
        || record.app.len() > APPLICATION_BYTES
        || record.app.chars().any(char::is_control)
    {
        return Err(format!("window {} has no valid application", record.window));
    }
    if record.flags & !(MINIMIZED | MAXIMIZED | ACTIVE) != 0 {
        return Err(format!("window {} has unknown flags", record.window));
    }
    if record.argument.len() > ARGUMENT_BYTES || record.argument.contains('\0') {
        return Err(format!("window {} has an argument that cannot be", record.window));
    }
    Ok(())
}

/// The records found at startup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The valid ones, Space by Space in the catalogue's order.
    pub records: Vec<Record>,
    /// Spaces whose file could not be used, and why. Their files are left as they are.
    pub invalid: Vec<(SpaceId, String)>,
}

/// Reads the records of every listed Space.
pub fn load(places: &Places, catalog: &Catalog) -> Loaded {
    let mut loaded = Loaded::default();
    let mut windows = HashSet::new();
    for space in catalog.listed() {
        let path = places.space(space.id).session();
        let read = (|| -> Result<Vec<Record>, String> {
            let bytes = match fs::metadata(&path) {
                Ok(metadata) if metadata.len() > FILE_BYTES => return Err("the file is too large".to_owned()),
                Ok(_) => fs::read(&path).map_err(|error| error.to_string())?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(error.to_string()),
            };
            let file: File = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
            if file.version != VERSION || file.space != space.id {
                return Err("the file is not this Space's session".to_owned());
            }
            if file.records.len() > RECORDS {
                return Err(format!("{} records", file.records.len()));
            }
            let mut own = HashSet::new();
            for record in &file.records {
                check(record, catalog.next_window)?;
                if record.space != space.id {
                    return Err(format!("window {} is another Space's", record.window));
                }
                if windows.contains(&record.window) || !own.insert(record.window) {
                    return Err(format!("window {} is kept twice", record.window));
                }
            }
            Ok(file.records)
        })();
        match read {
            Ok(records) => {
                windows.extend(records.iter().map(|record| record.window));
                loaded.records.extend(records);
            }
            Err(why) => loaded.invalid.push((space.id, why)),
        }
    }
    if loaded.records.len() > RECORDS {
        // Each file holds at most 64, but all of them together may not either: the first
        // 64 come back.
        loaded.records.truncate(RECORDS);
    }
    loaded
}

/// Window ids: new ones from the counter, or the one a restored window had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowIds {
    pub next: u64,
}

/// "Window identity capacity exhausted."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exhausted;

impl fmt::Display for Exhausted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Window identity capacity exhausted.")
    }
}

impl WindowIds {
    /// The id of a new window. A `requested` id (from the record it is restored from) is
    /// taken if it is not 0, below the counter plus 64 and no live window has it;
    /// otherwise the counter's. The counter then passes the id.
    pub fn allocate(&mut self, requested: Option<u64>, live: impl Fn(u64) -> bool) -> Result<u64, Exhausted> {
        let id = requested
            .filter(|id| *id != 0 && *id < self.next.saturating_add(REQUEST_WINDOW) && !live(*id))
            .unwrap_or(self.next);
        let after = id.checked_add(1).ok_or(Exhausted)?;
        self.next = self.next.max(after);
        Ok(id)
    }
}

/// "Saved session capacity is unavailable. …": more than 64 records would be kept. The
/// files are left as they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Saved session capacity is unavailable. Close applications or turn off session restore for a \
             Desktop; previous saved references are retained."
        )
    }
}

/// What a save writes: the records of each listed Space (none for a Space whose records
/// are dropped) and the counter, which is saved in the catalogue first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub spaces: BTreeMap<SpaceId, Vec<Record>>,
    pub next_window: u64,
}

/// Builds what is saved: the `live` windows, then the `launched` applications that have
/// no window yet, then the `retained` records from startup that no window took up. Only
/// Spaces that are listed and restore their session keep records; a retained record is
/// kept only if its id is not 0 and not taken. Records without an id get new ones from
/// the counter.
pub fn plan_save(
    live: &[Record],
    launched: &[Record],
    retained: &[Record],
    catalog: &Catalog,
) -> Result<Saved, Full> {
    let restores = |id: SpaceId| {
        catalog
            .space(id)
            .is_some_and(|space| space.listed && space.restore_session)
    };
    let mut records: Vec<Record> = live
        .iter()
        .chain(launched)
        .filter(|record| restores(record.space) && !record.app.is_empty())
        .cloned()
        .collect();
    for record in retained {
        if record.window != 0
            && restores(record.space)
            && !records.iter().any(|kept| kept.window == record.window)
        {
            records.push(record.clone());
        }
    }
    if records.len() > RECORDS {
        return Err(Full);
    }
    let highest = records.iter().map(|record| record.window).max().unwrap_or(0);
    let mut next = catalog.next_window.max(highest.saturating_add(1));
    for record in records.iter_mut().filter(|record| record.window == 0) {
        record.window = next;
        next = next.checked_add(1).ok_or(Full)?;
    }
    let mut spaces: BTreeMap<SpaceId, Vec<Record>> =
        catalog.listed().map(|space| (space.id, Vec::new())).collect();
    for record in records {
        if let Some(list) = spaces.get_mut(&record.space) {
            list.push(record);
        }
    }
    Ok(Saved {
        spaces,
        next_window: next,
    })
}

/// Writes each Space's records, each file in one step. The catalogue with
/// `saved.next_window` must be saved before.
pub fn write(places: &Places, saved: &Saved) -> Result<(), String> {
    for (id, records) in &saved.spaces {
        let file = File {
            version: VERSION,
            space: *id,
            records: records.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
        let path = places.space(*id).session();
        crate::write_atomically(&path, &bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

/// What happens at startup with the records loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Kept until a window takes them up, so that what fails to come back now can on a
    /// later start.
    pub retained: Vec<Record>,
    /// Started one after another, in this order, each once: the application in the
    /// record's Space, which may be hidden, with the record's argument.
    pub launches: Vec<Record>,
}

/// Decides, record by record in saved order: a Space that is gone or not listed loses its
/// records; a Space that does not restore its session keeps none; every other record is
/// retained, and launched unless the application already runs in that Space (it is
/// expected to come back to its windows itself) or 32 launches already wait.
pub fn plan_restore(records: &[Record], catalog: &Catalog, runs: impl Fn(SpaceId, &str) -> bool) -> Plan {
    let mut plan = Plan::default();
    for record in records {
        let Some(space) = catalog.space(record.space).filter(|space| space.listed) else {
            continue;
        };
        if !space.restore_session {
            continue;
        }
        plan.retained.push(record.clone());
        if !runs(record.space, &record.app) && plan.launches.len() < QUEUE {
            plan.launches.push(record.clone());
        }
    }
    plan
}

/// The record that matches a window: the same window id, application and Space.
pub fn matching<'a>(retained: &'a [Record], window: u64, app: &str, space: SpaceId) -> Option<&'a Record> {
    retained
        .iter()
        .find(|record| record.window == window && record.app == app && record.space == space)
}

/// The screen a window comes back on, in physical pixels, and the logical heights the
/// title bar and the taskbar take from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: i32,
    pub height: i32,
    /// Logical pixels above and below the area for windows: the original's title bar (36)
    /// and taskbar (52).
    pub reserved: i32,
}

/// Where a restored window goes, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Where it goes when it is no longer maximized.
    pub restore: (i32, i32, i32, i32),
    pub minimized: bool,
    pub maximized: bool,
}

fn physical(value: i32, scale: i32) -> i32 {
    let scaled = i64::from(value) * i64::from(scale) / 100;
    scaled.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A physical length in logical pixels at `scale` percent, as it is saved.
pub fn logical(value: i32, scale: i32) -> i32 {
    if scale <= 0 {
        return value;
    }
    (i64::from(value) * 100 / i64::from(scale)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `clamp(requested, min(max(minimum, 1), max(available, 1)), max(available, 1))`: never
/// 0, never more than there is room for.
pub fn fit(requested: i32, minimum: i32, available: i32) -> i32 {
    let most = available.max(1);
    requested.clamp(minimum.max(1).min(most), most)
}

/// Where a record's window goes on `screen` at `scale` percent, given the application's
/// logical minimum size. None when the record has no geometry: the window is placed as a
/// new one. Malformed values (huge, negative, zero) never put a window off the screen.
pub fn restore_geometry(
    record: &Record,
    scale: i32,
    screen: Screen,
    minimum: (i32, i32),
) -> Option<Geometry> {
    if record.w <= 0 {
        return None;
    }
    let available_width = screen.width;
    let available_height = screen.height.saturating_sub(physical(screen.reserved, scale));
    let width = fit(
        physical(record.w, scale).max(1),
        physical(minimum.0, scale),
        available_width.saturating_sub(16),
    );
    let height = fit(
        physical(record.h, scale).max(1),
        physical(minimum.1, scale),
        available_height.saturating_sub(16),
    );
    let x = physical(record.x, scale).clamp(0, available_width.saturating_sub(width).max(0));
    let y = physical(record.y, scale).clamp(0, available_height.saturating_sub(height).max(0));
    let maximized = record.flags & MAXIMIZED != 0;
    let (x_now, y_now, width_now, height_now) = if maximized {
        (0, 0, available_width.max(1), available_height.max(1))
    } else {
        (x, y, width, height)
    };
    Some(Geometry {
        x: x_now,
        y: y_now,
        width: width_now,
        height: height_now,
        restore: (x, y, width, height),
        minimized: record.flags & MINIMIZED != 0,
        maximized,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::scratch;

    fn record(app: &str, space: SpaceId, window: u64) -> Record {
        Record {
            app: app.into(),
            space,
            window,
            flags: 0,
            x: 10,
            y: 20,
            w: 800,
            h: 600,
            argument: String::new(),
        }
    }

    #[test]
    fn window_ids_are_given_once() {
        let mut ids = WindowIds { next: 10 };
        let none = |_| false;
        assert_eq!(ids.allocate(None, none), Ok(10));
        assert_eq!(ids.next, 11);
        // A restored window keeps its id when it is free and in reach.
        assert_eq!(ids.allocate(Some(5), none), Ok(5));
        assert_eq!(ids.next, 11);
        assert_eq!(ids.allocate(Some(74), none), Ok(74));
        assert_eq!(ids.next, 75);
        // Too far ahead, 0, or taken: the counter's.
        assert_eq!(ids.allocate(Some(75 + 64), none), Ok(75));
        assert_eq!(ids.allocate(Some(0), none), Ok(76));
        assert_eq!(ids.allocate(Some(5), |id| id == 5), Ok(77));
        let mut last = WindowIds { next: u64::MAX };
        assert_eq!(last.allocate(None, none), Err(Exhausted));
        assert_eq!(Exhausted.to_string(), "Window identity capacity exhausted.");
    }

    #[test]
    fn a_save_keeps_live_launched_and_retained_windows() {
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let quiet = catalog.create("Quiet", 0).unwrap();
        catalog.set_restore_session(quiet, false).unwrap();
        catalog.next_window = 20;
        let live = [
            record("foot", 1, 12),
            record("files", quiet, 13),
            record("editor", work, 14),
        ];
        let mut launching = record("browser", work, 0);
        launching.w = 0;
        let retained = [
            record("foot", 1, 12),
            record("music", work, 3),
            record("gone", 9, 4),
            record("old", 1, 0),
        ];
        let saved = plan_save(&live, &[launching], &retained, &catalog).unwrap();
        let windows = |space| {
            saved.spaces[&space]
                .iter()
                .map(|record| record.window)
                .collect::<Vec<_>>()
        };
        assert_eq!(windows(1), [12]);
        assert_eq!(windows(work), [14, 20, 3]);
        // Quiet keeps nothing, so what it had is dropped.
        assert_eq!(windows(quiet), Vec::<u64>::new());
        assert_eq!(saved.next_window, 21);
        let many: Vec<Record> = (1..=65).map(|n| record("foot", 1, n)).collect();
        assert_eq!(plan_save(&many, &[], &[], &catalog), Err(Full));
        assert_eq!(
            plan_save(&many[..64], &[], &[], &catalog).unwrap().next_window,
            65
        );
    }

    #[test]
    fn records_come_back_after_a_reboot() {
        let home = scratch("session");
        let places = Places::new(home.clone(), home.join("spaces"));
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        catalog.next_window = 1;
        let mut ids = WindowIds {
            next: catalog.next_window,
        };
        let mut foot = record("foot", 1, ids.allocate(None, |_| false).unwrap());
        foot.flags = ACTIVE;
        foot.argument = "/home/ada/projects".into();
        let editor = record("editor", work, ids.allocate(None, |_| false).unwrap());
        catalog.next_window = ids.next;
        let saved = plan_save(&[foot.clone(), editor.clone()], &[], &[], &catalog).unwrap();
        catalog.next_window = saved.next_window;
        write(&places, &saved).unwrap();
        // The reboot.
        let loaded = load(&places, &catalog);
        assert_eq!(loaded.invalid, vec![]);
        assert_eq!(loaded.records, [foot.clone(), editor.clone()]);
        // Foot already runs in Personal; the editor is started in Work, which is hidden.
        let plan = plan_restore(&loaded.records, &catalog, |space, app| {
            space == 1 && app == "foot"
        });
        assert_eq!(plan.retained.len(), 2);
        assert_eq!(plan.launches, [editor.clone()]);
        assert_eq!(
            matching(&plan.retained, editor.window, "editor", work),
            Some(&editor)
        );
        assert_eq!(matching(&plan.retained, editor.window, "editor", 1), None);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_broken_file_is_left_alone_and_the_others_still_come_back() {
        let home = scratch("session-broken");
        let places = Places::new(home.clone(), home.join("spaces"));
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let school = catalog.create("School", 0).unwrap();
        catalog.next_window = 10;
        let saved = Saved {
            spaces: [
                (1, vec![record("foot", 1, 1)]),
                (work, vec![record("editor", work, 2)]),
                (school, vec![record("files", school, 3)]),
            ]
            .into(),
            next_window: 10,
        };
        write(&places, &saved).unwrap();
        fs::write(places.space(work).session(), b"{ broken").unwrap();
        let loaded = load(&places, &catalog);
        assert_eq!(loaded.records.len(), 2);
        assert_eq!(loaded.invalid.len(), 1);
        assert_eq!(loaded.invalid[0].0, work);
        assert_eq!(fs::read(places.space(work).session()).unwrap(), b"{ broken");
        // An id at or past the counter, a duplicate, an unknown flag: the file is not used.
        for broken in [
            record("editor", work, 10),
            record("editor", work, 1),
            Record {
                flags: 8,
                ..record("editor", work, 4)
            },
            Record {
                app: String::new(),
                ..record("editor", work, 4)
            },
            Record {
                argument: "x".repeat(1024),
                ..record("editor", work, 4)
            },
            record("editor", school, 4),
        ] {
            let single = Saved {
                spaces: [(work, vec![broken.clone()])].into(),
                next_window: 10,
            };
            write(&places, &single).unwrap();
            let loaded = load(&places, &catalog);
            assert_eq!(
                loaded.invalid.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                [work],
                "{broken:?}"
            );
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn restore_skips_spaces_that_are_gone_or_do_not_restore() {
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let quiet = catalog.create("Quiet", 0).unwrap();
        let retired = catalog.create("Retired", 0).unwrap();
        catalog.set_restore_session(quiet, false).unwrap();
        catalog.unlist(retired).unwrap();
        let records = [
            record("a", work, 1),
            record("b", quiet, 2),
            record("c", 99, 3),
            record("d", retired, 4),
        ];
        let plan = plan_restore(&records, &catalog, |_, _| false);
        assert_eq!(plan.retained, [records[0].clone()]);
        assert_eq!(plan.launches, [records[0].clone()]);
        // At most 32 launches wait; the rest stay retained.
        let many: Vec<Record> = (1..=40).map(|n| record("a", work, n)).collect();
        let plan = plan_restore(&many, &catalog, |_, _| false);
        assert_eq!((plan.retained.len(), plan.launches.len()), (40, 32));
    }

    #[test]
    fn a_window_always_comes_back_on_the_screen() {
        let screen = Screen {
            width: 1920,
            height: 1080,
            reserved: 36 + 52,
        };
        let minimum = (600, 360);
        // At 100 %: as saved.
        let at = restore_geometry(&record("a", 1, 1), 100, screen, minimum).unwrap();
        assert_eq!((at.x, at.y, at.width, at.height), (10, 20, 800, 600));
        // At 150 %: proportionally; the area loses trunc(88 × 1.5) = 132.
        let at = restore_geometry(&record("a", 1, 1), 150, screen, minimum).unwrap();
        assert_eq!((at.x, at.y, at.width, at.height), (15, 30, 1200, 900));
        // Larger than the screen: fitted, inside.
        let huge = Record {
            x: -500,
            y: 5000,
            w: 9000,
            h: 9000,
            ..record("a", 1, 1)
        };
        let at = restore_geometry(&huge, 100, screen, minimum).unwrap();
        assert_eq!((at.width, at.height), (1904, 1080 - 88 - 16));
        assert_eq!((at.x, at.y), (0, 1080 - 88 - at.height));
        // Smaller than the application allows: its minimum.
        let tiny = Record {
            w: 3,
            h: 3,
            ..record("a", 1, 1)
        };
        let at = restore_geometry(&tiny, 100, screen, minimum).unwrap();
        assert_eq!((at.width, at.height), (600, 360));
        // Maximized: the whole area now, the fitted rectangle afterwards.
        let maximized = Record {
            flags: MAXIMIZED | MINIMIZED,
            ..record("a", 1, 1)
        };
        let at = restore_geometry(&maximized, 100, screen, minimum).unwrap();
        assert_eq!((at.x, at.y, at.width, at.height), (0, 0, 1920, 992));
        assert_eq!(at.restore, (10, 20, 800, 600));
        assert!(at.minimized && at.maximized);
        // No geometry: placed as a new window.
        assert_eq!(
            restore_geometry(
                &Record {
                    w: 0,
                    ..record("a", 1, 1)
                },
                100,
                screen,
                minimum
            ),
            None
        );
        // Extremes never overflow.
        let extreme = Record {
            x: i32::MAX,
            y: i32::MIN,
            w: i32::MAX,
            h: i32::MAX,
            ..record("a", 1, 1)
        };
        let at = restore_geometry(
            &extreme,
            150,
            Screen {
                width: 100,
                height: 50,
                reserved: 88,
            },
            minimum,
        )
        .unwrap();
        assert!(at.width >= 1 && at.height >= 1 && at.x >= 0 && at.y >= 0);
        assert_eq!(fit(500, 600, 900), 600);
        assert_eq!(fit(1000, 600, 900), 900);
        assert_eq!(fit(5, 0, -3), 1);
        assert_eq!(logical(1200, 150), 800);
    }
}
