//! Where a Space's files are, and the variables that point its applications there
//! (decision 0011).
//!
//! The Spaces live in one folder, `$XDG_DATA_HOME/amityos/spaces` (by default
//! `~/.local/share/amityos/spaces`), beside the catalogue `spaces.json`. Space `<id>` has
//! the folder `<id>/` with:
//!
//! - `home/`: the Space's home, which holds its projects and `Shared/`, the links to the
//!   folders shared into it;
//! - `state/`: its applications' settings, data, caches and state (`config/`, `data/`,
//!   `cache/`, `state/`), its temporary files (`temp/`) and build output (`build/`);
//! - `records/`: what the system keeps about the Space (its session, its task definitions
//!   and output, its environment document). Applications in the Space cannot reach it.
//!
//! Space 1, "Personal", is the user's own home and standard folders: what the user had
//! before Spaces existed stays where it is, and applications started outside any Space
//! belong to it. Its folder in the Spaces' folder holds only its records, temporary files
//! and build output. It is not confined.

use std::path::{Path, PathBuf};

use crate::SpaceId;

/// The Space that is the user's own home.
pub const PERSONAL: SpaceId = 1;
/// The name of a Space's home inside its folder.
pub const HOME: &str = "home";
/// The folder in a Space's home that holds the links to folders shared into it.
pub const SHARED: &str = "Shared";

/// Where the Spaces are, for one user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// The user's own home.
    pub home: PathBuf,
    /// The folder that holds every Space's folder and the catalogue.
    pub root: PathBuf,
    /// The user's standard folders for settings, data, caches and state.
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub state: PathBuf,
}

/// Where one Space's files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpacePlaces {
    pub id: SpaceId,
    /// The Space's folder in the Spaces' folder: a btrfs subvolume where it can be.
    pub folder: PathBuf,
    /// Its home: `HOME` of its applications.
    pub home: PathBuf,
    /// `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `XDG_STATE_HOME`.
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub state: PathBuf,
    /// `TMPDIR` of its applications and tasks.
    pub temp: PathBuf,
    /// `BUILD_DIR` of its tasks.
    pub build: PathBuf,
    /// What the system keeps about the Space.
    pub records: PathBuf,
    /// Whether its applications are confined to its folders (every Space but Personal).
    pub confined: bool,
}

impl Places {
    /// The places for a user whose home is `home` and whose Spaces are in `root`, with the
    /// standard folders at their usual places in the home.
    pub fn new(home: PathBuf, root: PathBuf) -> Places {
        Places {
            config: home.join(".config"),
            data: home.join(".local/share"),
            cache: home.join(".cache"),
            state: home.join(".local/state"),
            home,
            root,
        }
    }

    /// The places of the user running this program, from `HOME` and the `XDG_*_HOME`
    /// variables. None without a home.
    pub fn detect() -> Option<Places> {
        Places::from_variables(|name| std::env::var_os(name).map(PathBuf::from))
    }

    /// [`Places::detect`] with the variables from `variable`. A variable that is not a
    /// whole path is ignored, as the XDG base directory specification says.
    pub fn from_variables(variable: impl Fn(&str) -> Option<PathBuf>) -> Option<Places> {
        let home = variable("HOME").filter(|path| path.is_absolute())?;
        let mut places = Places::new(home.clone(), PathBuf::new());
        let pick = |name: &str, place: &mut PathBuf| {
            if let Some(path) = variable(name).filter(|path| path.is_absolute()) {
                *place = path;
            }
        };
        pick("XDG_CONFIG_HOME", &mut places.config);
        pick("XDG_DATA_HOME", &mut places.data);
        pick("XDG_CACHE_HOME", &mut places.cache);
        pick("XDG_STATE_HOME", &mut places.state);
        places.root = places.data.join("amityos/spaces");
        Some(places)
    }

    /// The catalogue of Spaces.
    pub fn catalog(&self) -> PathBuf {
        self.root.join("spaces.json")
    }

    /// Where Space `id`'s files are.
    pub fn space(&self, id: SpaceId) -> SpacePlaces {
        let folder = self.root.join(id.to_string());
        if id == PERSONAL {
            return SpacePlaces {
                id,
                home: self.home.clone(),
                config: self.config.clone(),
                data: self.data.clone(),
                cache: self.cache.clone(),
                state: self.state.clone(),
                temp: folder.join("temp"),
                build: folder.join("build"),
                records: folder.join("records"),
                folder,
                confined: false,
            };
        }
        let state = folder.join("state");
        SpacePlaces {
            id,
            home: folder.join(HOME),
            config: state.join("config"),
            data: state.join("data"),
            cache: state.join("cache"),
            state: state.join("state"),
            temp: state.join("temp"),
            build: state.join("build"),
            records: folder.join("records"),
            folder,
            confined: true,
        }
    }
}

impl SpacePlaces {
    /// The folders a Space needs, made when it is created and checked when it is used.
    pub fn folders(&self) -> Vec<&Path> {
        let mut folders = vec![self.temp.as_path(), &self.build, &self.records];
        if self.confined {
            folders.extend([
                self.home.as_path(),
                &self.config,
                &self.data,
                &self.cache,
                &self.state,
            ]);
        }
        folders
    }

    /// The folder of links to the folders shared into the Space.
    pub fn shared(&self) -> PathBuf {
        self.home.join(SHARED)
    }

    /// The record of the Space's windows (session restore).
    pub fn session(&self) -> PathBuf {
        self.records.join("session.json")
    }

    /// The Space's environment document (docs/specs/tasks.md §4.1).
    pub fn environment(&self) -> PathBuf {
        self.records.join("environment")
    }

    /// The Space's task definitions.
    pub fn task_definitions(&self) -> PathBuf {
        self.records.join("tasks/definitions")
    }

    /// The output of the Space's tasks, one file per job.
    pub fn task_output(&self) -> PathBuf {
        self.records.join("tasks/output")
    }

    /// The variables that point an application started in the Space at its folders.
    /// Personal keeps the user's own; every other Space gets its own home, settings,
    /// data, caches, state and temporary files (per-Space application profiles).
    pub fn variables(&self) -> Vec<(String, String)> {
        let mut variables = Vec::new();
        let mut set = |name: &str, path: &Path| variables.push((name.to_owned(), path.display().to_string()));
        if self.confined {
            set("HOME", &self.home);
            set("XDG_CONFIG_HOME", &self.config);
            set("XDG_DATA_HOME", &self.data);
            set("XDG_CACHE_HOME", &self.cache);
            set("XDG_STATE_HOME", &self.state);
            set("TMPDIR", &self.temp);
        }
        variables.push(("AMITY_SPACE".to_owned(), self.id.to_string()));
        variables
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<PathBuf> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| PathBuf::from(value))
        }
    }

    #[test]
    fn the_spaces_live_in_the_users_data_folder() {
        let places = Places::from_variables(variables(&[("HOME", "/home/ada")])).unwrap();
        assert_eq!(places.root, Path::new("/home/ada/.local/share/amityos/spaces"));
        assert_eq!(
            places.catalog(),
            Path::new("/home/ada/.local/share/amityos/spaces/spaces.json")
        );
        let places = Places::from_variables(variables(&[
            ("HOME", "/home/ada"),
            ("XDG_DATA_HOME", "/data/ada"),
            ("XDG_CONFIG_HOME", "relative/is/ignored"),
        ]))
        .unwrap();
        assert_eq!(places.root, Path::new("/data/ada/amityos/spaces"));
        assert_eq!(places.config, Path::new("/home/ada/.config"));
        assert_eq!(Places::from_variables(variables(&[])), None);
        assert_eq!(Places::from_variables(variables(&[("HOME", "ada")])), None);
    }

    #[test]
    fn a_space_has_its_own_home_state_and_records() {
        let places = Places::new("/home/ada".into(), "/home/ada/.local/share/amityos/spaces".into());
        let work = places.space(7);
        let root = Path::new("/home/ada/.local/share/amityos/spaces/7");
        assert_eq!(work.folder, root);
        assert_eq!(work.home, root.join("home"));
        assert_eq!(work.config, root.join("state/config"));
        assert_eq!(work.temp, root.join("state/temp"));
        assert_eq!(work.build, root.join("state/build"));
        assert_eq!(work.session(), root.join("records/session.json"));
        assert_eq!(work.task_definitions(), root.join("records/tasks/definitions"));
        assert_eq!(work.shared(), root.join("home/Shared"));
        assert!(work.confined);
        assert_eq!(work.folders().len(), 8);
        assert_eq!(
            work.variables(),
            [
                ("HOME".to_owned(), root.join("home").display().to_string()),
                (
                    "XDG_CONFIG_HOME".to_owned(),
                    root.join("state/config").display().to_string()
                ),
                (
                    "XDG_DATA_HOME".to_owned(),
                    root.join("state/data").display().to_string()
                ),
                (
                    "XDG_CACHE_HOME".to_owned(),
                    root.join("state/cache").display().to_string()
                ),
                (
                    "XDG_STATE_HOME".to_owned(),
                    root.join("state/state").display().to_string()
                ),
                ("TMPDIR".to_owned(), root.join("state/temp").display().to_string()),
                ("AMITY_SPACE".to_owned(), "7".to_owned()),
            ]
        );
    }

    #[test]
    fn personal_is_the_users_own_home() {
        let places = Places::new("/home/ada".into(), "/home/ada/.local/share/amityos/spaces".into());
        let personal = places.space(PERSONAL);
        assert_eq!(personal.home, Path::new("/home/ada"));
        assert_eq!(personal.config, Path::new("/home/ada/.config"));
        assert_eq!(
            personal.records,
            Path::new("/home/ada/.local/share/amityos/spaces/1/records")
        );
        assert!(!personal.confined);
        assert_eq!(personal.folders().len(), 3);
        assert_eq!(personal.variables(), [("AMITY_SPACE".to_owned(), "1".to_owned())]);
    }
}
