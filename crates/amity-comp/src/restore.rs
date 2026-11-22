//! Session restore (decision 0011, docs/specs/session-restore.md): once a second, and when
//! it stops, the compositor writes the records of each Space's windows (application, Space, place and
//! state) with `amity_spaces::session`, and a window that comes back after a restart (the
//! shell starts the applications of the records) is put where its record says.
//!
//! Records are written only for Spaces that restore their session (Settings > Desktops &
//! workspaces, "Restore windows when you sign in"), and only when they changed.

use std::collections::HashMap;

use amity_spaces::{
    session::{self, Record, ACTIVE, MAXIMIZED, MINIMIZED},
    Catalog, Places,
};
use smithay::utils::{IsAlive, Logical, Point, Rectangle, Size};
use tracing::warn;

use crate::{
    layout::Tiling,
    shell::WindowElement,
    state::{AmityState, Backend},
};

/// What was written and what is still to be taken up.
#[derive(Debug, Default)]
pub struct Restorer {
    started: bool,
    /// The records found at startup that no window has taken up yet.
    retained: Vec<Record>,
    /// The records' window ids, by the compositor's window id: given once from the
    /// catalogue's counter, so that a record keeps its id for as long as its window lives.
    ids: HashMap<u64, u64>,
    written: Option<Vec<Record>>,
}

/// A record's rectangle, fitted into `area`; `None` for one without a size.
pub fn fitted(record: &Record, area: Rectangle<i32, Logical>) -> Option<Rectangle<i32, Logical>> {
    if record.w <= 0 || record.h <= 0 {
        return None;
    }
    let size = Size::from((record.w.min(area.size.w).max(1), record.h.min(area.size.h).max(1)));
    let location = Point::from((
        record.x.clamp(area.loc.x, area.loc.x + area.size.w - size.w),
        record.y.clamp(area.loc.y, area.loc.y + area.size.h - size.h),
    ));
    Some(Rectangle::new(location, size))
}

impl<B: Backend> AmityState<B> {
    /// Reads the records once, at the start of the session.
    fn restore_start(&mut self) {
        self.restorer.started = true;
        let Some(places) = Places::detect() else {
            return;
        };
        let Ok(catalog) = Catalog::load(&places.catalog()) else {
            return;
        };
        let loaded = session::load(&places, &catalog);
        for (space, why) in &loaded.invalid {
            warn!(space, why, "the session of a Space could not be read");
        }
        self.restorer.retained = loaded.records;
        self.restorer.written = Some(self.restorer.retained.clone());
    }

    /// The record a new window of `app` in `space` takes up, if one waits for it.
    pub(crate) fn take_restored(&mut self, app: &str, space: u64) -> Option<Record> {
        if !self.restorer.started {
            self.restore_start();
        }
        let at = self
            .restorer
            .retained
            .iter()
            .position(|record| record.app == app && record.space == space)?;
        Some(self.restorer.retained.remove(at))
    }

    /// The records of the windows as they are now.
    fn live_records(&mut self, catalog: &mut Catalog, places: &Places) -> Vec<Record> {
        let active = self.active_window().and_then(|window| window.id());
        let windows: Vec<WindowElement> = self
            .wm
            .mru
            .iter()
            .filter(|window| window.alive())
            .cloned()
            .collect();
        let mut records = Vec::new();
        let mut allocated = false;
        for window in windows {
            let (Some(id), app) = (window.id(), window.app_id()) else {
                continue;
            };
            if app.is_empty() || app.chars().any(char::is_control) || app.len() > session::APPLICATION_BYTES {
                continue;
            }
            let record_id = match self.restorer.ids.get(&id) {
                Some(record_id) => *record_id,
                None => {
                    let record_id = catalog.next_window;
                    catalog.next_window += 1;
                    allocated = true;
                    self.restorer.ids.insert(id, record_id);
                    record_id
                }
            };
            let mut flags = 0;
            if window.is_minimized() && !window.is_hidden() {
                flags |= MINIMIZED;
            }
            if window.tiling() == Tiling::Maximized {
                flags |= MAXIMIZED;
            }
            if active == Some(id) {
                flags |= ACTIVE;
            }
            let rectangle = self.restore_rectangle(&window);
            records.push(Record {
                app,
                space: window.space(),
                window: record_id,
                flags,
                x: rectangle.map_or(0, |r| r.loc.x),
                y: rectangle.map_or(0, |r| r.loc.y),
                w: rectangle.map_or(0, |r| r.size.w),
                h: rectangle.map_or(0, |r| r.size.h),
                argument: String::new(),
            });
        }
        if allocated {
            // The ids given are counted in the catalogue before records with them exist.
            if let Err(error) = catalog.save(&places.catalog()) {
                warn!(%error, "the counter of window ids could not be kept");
            }
        }
        records
    }

    /// Writes the records when they changed.
    pub fn restore_tick(&mut self) {
        if !self.restorer.started {
            self.restore_start();
        }
        let Some(places) = Places::detect() else {
            return;
        };
        // Read now: Settings and the shell write it too.
        let Ok(mut catalog) = Catalog::load(&places.catalog()) else {
            return;
        };
        let live = self.live_records(&mut catalog, &places);
        let retained = self.restorer.retained.clone();
        let mut written: Vec<Record> = live.iter().chain(retained.iter()).cloned().collect();
        written.sort_by_key(|record| record.window);
        if self.restorer.written.as_ref() == Some(&written) {
            return;
        }
        match session::plan_save(&live, &[], &retained, &catalog) {
            Ok(saved) => match session::write(&places, &saved) {
                Ok(()) => self.restorer.written = Some(written),
                Err(error) => warn!(%error, "the session could not be written"),
            },
            Err(error) => warn!(%error, "the session has too many windows to keep"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(x: i32, y: i32, w: i32, h: i32) -> Record {
        Record {
            app: "org.test.Kept".into(),
            space: 1,
            window: 1,
            flags: 0,
            x,
            y,
            w,
            h,
            argument: String::new(),
        }
    }

    fn area() -> Rectangle<i32, Logical> {
        Rectangle::new(Point::from((0, 0)), Size::from((1440, 824)))
    }

    #[test]
    fn a_record_that_fits_comes_back_where_it_was() {
        assert_eq!(
            fitted(&record(300, 200, 500, 400), area()),
            Some(Rectangle::new(Point::from((300, 200)), Size::from((500, 400))))
        );
    }

    #[test]
    fn a_record_from_a_larger_screen_is_brought_onto_this_one() {
        assert_eq!(
            fitted(&record(2400, -50, 1900, 600), area()),
            Some(Rectangle::new(Point::from((0, 0)), Size::from((1440, 600))))
        );
        assert_eq!(
            fitted(&record(1200, 700, 500, 400), area()),
            Some(Rectangle::new(Point::from((940, 424)), Size::from((500, 400))))
        );
    }

    #[test]
    fn a_record_without_a_size_keeps_the_usual_place() {
        assert_eq!(fitted(&record(10, 10, 0, 300), area()), None);
        assert_eq!(fitted(&record(10, 10, 300, -1), area()), None);
    }
}
