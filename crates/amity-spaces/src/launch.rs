//! Applications in Spaces (decision 0011): each Space's applications run in its own
//! systemd user slice, `app-AmitySpace<id>.slice` inside `app.slice`. Switching Spaces
//! stops, freezes and moves nothing, so the applications of hidden Spaces go on running.
//!
//! A process's Space is read from its control group, never from what it says. A confined
//! application cannot write `/sys` (its Landlock rules), so it cannot move itself into
//! another Space's group; anything that is not in a Space's slice belongs to Personal.

use std::path::Path;

use amity_apps::Place;

use crate::{
    catalog::{Catalog, CatalogError, SpaceId},
    landlock,
    places::{Places, PERSONAL},
    Tool,
};

/// The wrapper that confines an application to its Space before it starts.
pub const WRAPPER: &str = "amity-space-run";

/// `app-AmitySpace<id>.slice`
pub fn slice(id: SpaceId) -> String {
    format!("app-AmitySpace{id}.slice")
}

/// Where an application started in Space `id` runs: the Space's slice, its folders and
/// its environment document's variables (`document`, already read and checked), and for
/// every Space but Personal the wrapper that confines it. `runtime` is the session's
/// runtime folder; `wrapper` the wrapper's program ([`WRAPPER`] on the search path).
pub fn place(
    catalog: &Catalog,
    places: &Places,
    id: SpaceId,
    document: &[(String, String)],
    runtime: Option<&Path>,
    wrapper: &str,
) -> Result<Place, CatalogError> {
    match catalog.space(id) {
        Some(space) if space.listed => {}
        _ => return Err(CatalogError::NoSuchSpace(id)),
    }
    let space = places.space(id);
    let mut environment = space.variables();
    // The document comes after the Space's folders, so its HOME wins.
    environment.extend(document.iter().cloned());
    let wrapper = landlock::rules(&space, catalog.shares_into(id), &places.home, runtime)
        .map(|rules| {
            let mut line = vec![wrapper.to_owned()];
            line.extend(rules.arguments());
            line
        })
        .unwrap_or_default();
    Ok(Place {
        slice: slice(id),
        environment,
        home: Some(space.home),
        wrapper,
    })
}

/// The Space of a process from the text of `/proc/<pid>/cgroup`: the slice right inside
/// `app.slice` of the user's service manager. Personal when it is not in a Space's slice.
pub fn space_of_cgroup(text: &str) -> SpaceId {
    let Some(path) = text.lines().find_map(|line| line.strip_prefix("0::")) else {
        return PERSONAL;
    };
    let parts: Vec<&str> = path.split('/').collect();
    parts
        .windows(3)
        .find(|window| {
            window[0].starts_with("user@") && window[0].ends_with(".service") && window[1] == "app.slice"
        })
        .and_then(|window| {
            window[2]
                .strip_prefix("app-AmitySpace")?
                .strip_suffix(".slice")?
                .parse()
                .ok()
        })
        .filter(|id| *id != 0)
        .unwrap_or(PERSONAL)
}

/// The Space of process `pid`; None when the process is gone.
pub fn space_of_process(pid: u32) -> Option<SpaceId> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    Some(space_of_cgroup(&text))
}

/// An application's service, as the user's service manager reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub name: String,
    pub slice: String,
    pub active: bool,
}

impl Unit {
    /// The Space its slice belongs to.
    pub fn space(&self) -> SpaceId {
        self.slice
            .strip_prefix("app-AmitySpace")
            .and_then(|rest| rest.strip_suffix(".slice"))
            .and_then(|id| id.parse().ok())
            .filter(|id| *id != 0)
            .unwrap_or(PERSONAL)
    }

    /// The application id part of `app-AmityOS-<id>-<n>.service`, as
    /// [`amity_apps::launch::unit_component`] made it.
    pub fn application(&self) -> Option<&str> {
        let inner = self.name.strip_prefix("app-AmityOS-")?.strip_suffix(".service")?;
        let (application, unique) = inner.rsplit_once('-')?;
        unique
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
            .then_some(application)
    }

    /// Whether it is application `id`.
    pub fn is_application(&self, id: &str) -> bool {
        self.application() == Some(amity_apps::launch::unit_component(id).as_str())
    }
}

/// The names in `systemctl --user list-units --plain --no-legend` output.
pub fn parse_unit_list(said: &str) -> Vec<String> {
    said.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.ends_with(".service"))
        .map(str::to_owned)
        .collect()
}

/// The units in `systemctl show --property=Id,Slice,ActiveState` output: one block per
/// unit, blocks apart by an empty line.
pub fn parse_units(said: &str) -> Vec<Unit> {
    let mut units = Vec::new();
    for block in said.split("\n\n") {
        let mut unit = Unit {
            name: String::new(),
            slice: String::new(),
            active: false,
        };
        for line in block.lines() {
            match line.split_once('=') {
                Some(("Id", name)) => unit.name = name.to_owned(),
                Some(("Slice", slice)) => unit.slice = slice.to_owned(),
                Some(("ActiveState", state)) => {
                    unit.active = matches!(state, "active" | "activating" | "reloading" | "deactivating")
                }
                _ => {}
            }
        }
        if !unit.name.is_empty() {
            units.push(unit);
        }
    }
    units
}

/// The applications' services that run now, with their slices.
pub fn running(tool: &dyn Tool) -> Result<Vec<Unit>, String> {
    let listed = tool.run(
        "systemctl",
        &[
            "--user",
            "list-units",
            "--type=service",
            "--state=active",
            "--plain",
            "--no-legend",
            "app-AmityOS-*",
        ],
    )?;
    let names = parse_unit_list(&listed);
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut arguments = vec!["--user", "show", "--property=Id,Slice,ActiveState"];
    arguments.extend(names.iter().map(String::as_str));
    let shown = tool.run("systemctl", &arguments)?;
    Ok(parse_units(&shown)
        .into_iter()
        .filter(|unit| unit.active)
        .collect())
}

/// The services that run in Space `id`: a Space with any cannot be taken off the list.
pub fn running_in(units: &[Unit], id: SpaceId) -> impl Iterator<Item = &Unit> {
    units.iter().filter(move |unit| unit.space() == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Fake;

    #[test]
    fn an_application_in_a_space_runs_confined_in_its_slice() {
        let places = Places::new("/home/ada".into(), "/home/ada/.local/share/amityos/spaces".into());
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let document = vec![
            ("CC".to_owned(), "clang".to_owned()),
            ("HOME".to_owned(), "/elsewhere".to_owned()),
        ];
        let place = place(
            &catalog,
            &places,
            work,
            &document,
            Some(Path::new("/run/user/1000")),
            WRAPPER,
        )
        .unwrap();
        assert_eq!(place.slice, "app-AmitySpace2.slice");
        let root = "/home/ada/.local/share/amityos/spaces/2";
        assert_eq!(place.home, Some(format!("{root}/home").into()));
        assert_eq!(place.environment[0], ("HOME".to_owned(), format!("{root}/home")));
        // The document comes last, so its HOME is the one an application sees.
        assert_eq!(
            place.environment.last().unwrap(),
            &("HOME".to_owned(), "/elsewhere".to_owned())
        );
        assert!(place
            .environment
            .contains(&("AMITY_SPACE".to_owned(), "2".to_owned())));
        assert_eq!(place.wrapper[0], "amity-space-run");
        assert_eq!(place.wrapper.last().unwrap(), "--");
        assert!(place
            .wrapper
            .windows(2)
            .any(|pair| pair == ["--write", &format!("{root}/home")]));
        // Personal: its own slice, the user's home, no wrapper.
        let personal = super::place(&catalog, &places, 1, &[], None, WRAPPER).unwrap();
        assert_eq!(personal.slice, "app-AmitySpace1.slice");
        assert!(personal.wrapper.is_empty());
        assert_eq!(personal.home, Some("/home/ada".into()));
        assert_eq!(
            super::place(&catalog, &places, 9, &[], None, WRAPPER),
            Err(CatalogError::NoSuchSpace(9))
        );
        catalog.unlist(work).unwrap();
        assert!(super::place(&catalog, &places, work, &[], None, WRAPPER).is_err());
    }

    #[test]
    fn a_process_belongs_to_the_space_of_its_control_group() {
        let base = "0::/user.slice/user-1000.slice/user@1000.service/app.slice";
        assert_eq!(
            space_of_cgroup(&format!(
                "{base}/app-AmitySpace4.slice/app-AmityOS-foot-1f.service\n"
            )),
            4
        );
        // A group it made inside its own does not move it.
        assert_eq!(
            space_of_cgroup(&format!(
                "{base}/app-AmitySpace4.slice/app-AmityOS-foot-1f.service/app-AmitySpace9.slice\n"
            )),
            4
        );
        assert_eq!(
            space_of_cgroup(&format!("{base}/app-AmityOS-foot-1f.service\n")),
            PERSONAL
        );
        assert_eq!(
            space_of_cgroup("0::/user.slice/user-1000.slice/session-2.scope\n"),
            PERSONAL
        );
        assert_eq!(
            space_of_cgroup(&format!("{base}/app-AmitySpace0.slice/x.service")),
            PERSONAL
        );
        assert_eq!(
            space_of_cgroup(&format!("{base}/app-AmitySpacefour.slice/x.service")),
            PERSONAL
        );
        assert_eq!(space_of_cgroup(""), PERSONAL);
        // This test's own process is somewhere: it has a Space.
        assert!(space_of_process(std::process::id()).is_some());
    }

    #[test]
    fn running_services_are_listed_with_their_spaces() {
        let fake = Fake::new(&[
            (
                "list-units",
                Ok("app-AmityOS-foot-1a.service loaded active running Foot\n\
                    app-AmityOS-org.gnome.TextEditor-2b.service loaded active running Text Editor\n"),
            ),
            (
                "show",
                Ok("Id=app-AmityOS-foot-1a.service\nSlice=app-AmitySpace3.slice\nActiveState=active\n\n\
                    Id=app-AmityOS-org.gnome.TextEditor-2b.service\nSlice=app.slice\nActiveState=deactivating\n"),
            ),
        ]);
        let units = running(&fake).unwrap();
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].space(), 3);
        assert_eq!(units[1].space(), PERSONAL);
        assert!(units[1].is_application("org.gnome.TextEditor"));
        assert!(!units[1].is_application("org.gnome.Text"));
        assert_eq!(running_in(&units, 3).count(), 1);
        assert_eq!(
            fake.asked()[1],
            "systemctl --user show --property=Id,Slice,ActiveState \
             app-AmityOS-foot-1a.service app-AmityOS-org.gnome.TextEditor-2b.service"
        );
        // Nothing runs: no second question.
        let idle = Fake::new(&[]);
        assert_eq!(running(&idle), Ok(vec![]));
        assert_eq!(idle.asked().len(), 1);
        let name = |name: &str| Unit {
            name: name.into(),
            slice: "app.slice".into(),
            active: true,
        };
        assert_eq!(
            name("app-AmityOS-google_chrome-ff.service").application(),
            Some("google_chrome")
        );
        assert_eq!(name("app-AmityOS-foot.service").application(), None);
        assert_eq!(name("app-AmityOS-foot-xyz.service").application(), None);
        assert_eq!(name("other.service").application(), None);
    }
}
