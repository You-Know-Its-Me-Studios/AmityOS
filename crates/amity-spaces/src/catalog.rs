//! The catalogue of Spaces: each Space's id, name and quota, the folders shared into
//! Spaces, which Space is visible, and the counter of window ids for session restore.
//!
//! Ported from the original's rules (docs/specs/spaces.md): ids start at 1, only grow
//! and are never reused; names are 1–127 bytes without control characters and need not
//! be unique; a quota of 0 is no limit and a quota cannot be set below what the Space
//! uses; shares are folders, named by an alias that is unique in its target Space; there
//! are at most 32 Spaces and 128 shares. A catalogue that does not follow these rules is
//! corrupt: it is reported, never repaired or overwritten by itself.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// A Space's id: never 0, never reused.
pub type SpaceId = u64;

/// At most this many Spaces, kept or retained.
pub const SPACES: usize = 32;
/// At most this many shares, over all Spaces.
pub const SHARES: usize = 128;
/// The longest name, in bytes.
pub const NAME_BYTES: usize = 127;
/// The longest share alias, in bytes.
pub const ALIAS_BYTES: usize = 63;
/// The catalogue's format.
const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub name: String,
    /// The most its files may take, in bytes; 0 is no limit.
    pub quota: u64,
    /// Whether its windows are recorded and come back after a reboot.
    #[serde(default = "yes")]
    pub restore_session: bool,
    /// Whether it has a Desktop entry: one without is kept as retained storage.
    #[serde(default = "yes")]
    pub listed: bool,
    /// What kind of workspace it is ("web", "game", "mobile", "design"); `None` for a
    /// plain Space such as Personal.
    #[serde(default)]
    pub kind: Option<String>,
    /// The project folder it is for: shared into it (its alias is the folder's name).
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// The applications it opens with, by their desktop file's id.
    #[serde(default)]
    pub apps: Vec<String>,
}

/// The kinds of workspace.
pub const KINDS: [&str; 4] = ["web", "game", "mobile", "design"];
/// At most this many applications a workspace opens with.
pub const APPS: usize = 8;

fn yes() -> bool {
    true
}

/// A folder made reachable in another Space.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    /// The Space it is shared into.
    pub target: SpaceId,
    /// The Space whose folder it is, which its files count against.
    pub from: SpaceId,
    /// The folder shared.
    pub source: PathBuf,
    /// Its name in the target Space: `Shared/<alias>` in its home.
    pub alias: String,
    pub writable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub version: u32,
    /// The id the next Space gets.
    pub next_id: SpaceId,
    pub spaces: Vec<Space>,
    #[serde(default)]
    pub shares: Vec<Share>,
    /// The Space that is shown.
    pub visible: SpaceId,
    /// The id the next window gets (session restore, docs/specs/session-restore.md §3.3).
    #[serde(default = "first_window")]
    pub next_window: u64,
}

fn first_window() -> u64 {
    1
}

/// Why a change to the catalogue was refused, or why a catalogue cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogError {
    /// A name of 1–127 bytes without control characters is needed.
    Name,
    /// No Space has this id.
    NoSuchSpace(SpaceId),
    /// The catalogue holds as many Spaces as it can.
    TooManySpaces,
    /// The quota is below what the Space already uses (its usage, in bytes).
    BelowUsage(u64),
    /// The alias cannot name a folder.
    Alias,
    /// The target Space already has a share of this name.
    AliasTaken,
    TooManyShares,
    /// The folder to share is not a folder the user may share.
    Source(String),
    /// The target Space has no share of this name.
    NoSuchShare,
    /// The last listed Space cannot be removed from the list.
    LastSpace,
    /// A workspace's kind is one of [`KINDS`].
    Kind,
    /// The catalogue on disk breaks its rules: what is wrong.
    Corrupt(String),
    /// It could not be read or written.
    Io(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogError::Name => write!(f, "Enter a name of 1–127 bytes without control characters."),
            CatalogError::Kind => write!(f, "A workspace is for the web, a game, a mobile app or a design."),
            CatalogError::NoSuchSpace(id) => write!(f, "There is no Space {id}."),
            CatalogError::TooManySpaces => write!(f, "The Space limit has been reached."),
            CatalogError::BelowUsage(used) => {
                write!(
                    f,
                    "The quota is below what the Space uses now ({used} bytes). Quota unchanged."
                )
            }
            CatalogError::Alias => write!(f, "That name cannot name a shared folder."),
            CatalogError::AliasTaken => write!(f, "This Space already has a shared folder of that name."),
            CatalogError::TooManyShares => write!(f, "The share limit has been reached."),
            CatalogError::Source(why) => write!(f, "That folder cannot be shared: {why}"),
            CatalogError::NoSuchShare => write!(f, "This Space has no shared folder of that name."),
            CatalogError::LastSpace => write!(f, "The last Space cannot be removed from the list."),
            CatalogError::Corrupt(why) => write!(
                f,
                "The list of Spaces needs recovery: {why}. It was left as it is."
            ),
            CatalogError::Io(why) => write!(f, "The list of Spaces could not be read or written: {why}"),
        }
    }
}

impl std::error::Error for CatalogError {}

/// A name as the user typed it, trimmed, when it can name a Space.
pub fn valid_name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name.len() <= NAME_BYTES && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

/// Whether `alias` can name a folder in `Shared/` (the original's file-name rules).
pub fn valid_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias.len() <= ALIAS_BYTES
        && alias != "."
        && alias != ".."
        && !alias.starts_with(' ')
        && !alias.ends_with(' ')
        && !alias.ends_with('.')
        && !alias
            .chars()
            .any(|character| character.is_control() || "\"*/:<>?\\|".contains(character))
}

impl Default for Catalog {
    /// A new catalogue: one Space, "Personal", visible.
    fn default() -> Self {
        Catalog {
            version: VERSION,
            next_id: 2,
            spaces: vec![Space {
                id: 1,
                name: "Personal".to_owned(),
                quota: 0,
                restore_session: true,
                listed: true,
                kind: None,
                folder: None,
                apps: Vec::new(),
            }],
            shares: Vec::new(),
            visible: 1,
            next_window: 1,
        }
    }
}

impl Catalog {
    pub fn space(&self, id: SpaceId) -> Option<&Space> {
        self.spaces.iter().find(|space| space.id == id)
    }

    fn space_mut(&mut self, id: SpaceId) -> Result<&mut Space, CatalogError> {
        self.spaces
            .iter_mut()
            .find(|space| space.id == id)
            .ok_or(CatalogError::NoSuchSpace(id))
    }

    /// The Spaces with a Desktop entry, in their order.
    pub fn listed(&self) -> impl Iterator<Item = &Space> {
        self.spaces.iter().filter(|space| space.listed)
    }

    /// The Spaces without a Desktop entry: retained storage.
    pub fn retained(&self) -> impl Iterator<Item = &Space> {
        self.spaces.iter().filter(|space| !space.listed)
    }

    /// Creates a Space and returns its id. Its folder is made by [`crate::storage`].
    pub fn create(&mut self, name: &str, quota: u64) -> Result<SpaceId, CatalogError> {
        let name = valid_name(name).ok_or(CatalogError::Name)?;
        if self.spaces.len() >= SPACES {
            return Err(CatalogError::TooManySpaces);
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(CatalogError::TooManySpaces)?;
        self.spaces.push(Space {
            id,
            name,
            quota,
            restore_session: true,
            listed: true,
            kind: None,
            folder: None,
            apps: Vec::new(),
        });
        Ok(id)
    }

    /// Makes Space `id` a workspace: its kind, the project folder it is for and the
    /// applications it opens with. The folder is shared into the Space (writable, its
    /// alias the folder's name), and the one it was for before is no longer; Personal's
    /// folder is in the user's own home and needs no share.
    pub fn set_workspace(
        &mut self,
        id: SpaceId,
        kind: Option<&str>,
        folder: Option<&Path>,
        apps: &[String],
        places: &crate::Places,
    ) -> Result<(), CatalogError> {
        if kind.is_some_and(|kind| !KINDS.contains(&kind)) {
            return Err(CatalogError::Kind);
        }
        let before = self
            .space(id)
            .ok_or(CatalogError::NoSuchSpace(id))?
            .folder
            .clone();
        if before.as_deref() != folder && id != crate::places::PERSONAL {
            if let Some(old) = &before {
                let alias = self
                    .shares_into(id)
                    .find(|share| &share.source == old)
                    .map(|share| share.alias.clone());
                if let Some(alias) = alias {
                    self.unshare(id, &alias)?;
                }
            }
            if let Some(folder) = folder {
                let alias = folder
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.share(id, folder, &alias, true, places)?;
            }
        }
        let mut apps: Vec<String> = apps.iter().filter(|app| !app.is_empty()).cloned().collect();
        apps.dedup();
        apps.truncate(APPS);
        let space = self.space_mut(id)?;
        space.kind = kind.map(str::to_owned);
        space.folder = folder.map(Path::to_path_buf);
        space.apps = apps;
        Ok(())
    }

    /// What a workspace is called: "Web · amity-web", or its name alone.
    pub fn title(space: &Space) -> String {
        match space.kind.as_deref() {
            Some(kind) => {
                let mut letters = kind.chars();
                let kind: String = letters
                    .next()
                    .map(|c| c.to_uppercase().chain(letters).collect())
                    .unwrap_or_default();
                format!("{kind} · {}", space.name)
            }
            None => space.name.clone(),
        }
    }

    pub fn rename(&mut self, id: SpaceId, name: &str) -> Result<(), CatalogError> {
        let name = valid_name(name).ok_or(CatalogError::Name)?;
        self.space_mut(id)?.name = name;
        Ok(())
    }

    /// Sets a Space's quota. `used` is what it uses now: a quota below it is refused, one
    /// equal to it is taken, and 0 removes the limit. A quota limits; it reserves nothing.
    pub fn set_quota(&mut self, id: SpaceId, quota: u64, used: u64) -> Result<(), CatalogError> {
        let space = self.space_mut(id)?;
        if quota != 0 && quota < used {
            return Err(CatalogError::BelowUsage(used));
        }
        space.quota = quota;
        Ok(())
    }

    pub fn set_restore_session(&mut self, id: SpaceId, on: bool) -> Result<(), CatalogError> {
        self.space_mut(id)?.restore_session = on;
        Ok(())
    }

    /// Takes a Space off the list of Desktops. Its files, quota and shares stay
    /// (retained storage). The caller checks first that nothing runs in it.
    pub fn unlist(&mut self, id: SpaceId) -> Result<(), CatalogError> {
        if self.space(id).is_none() {
            return Err(CatalogError::NoSuchSpace(id));
        }
        if self.listed().filter(|space| space.id != id).count() == 0 {
            return Err(CatalogError::LastSpace);
        }
        self.space_mut(id)?.listed = false;
        if self.visible == id {
            let first = self.listed().next().map_or(id, |space| space.id);
            self.visible = first;
        }
        Ok(())
    }

    /// Puts a retained Space back on the list.
    pub fn relist(&mut self, id: SpaceId) -> Result<(), CatalogError> {
        self.space_mut(id)?.listed = true;
        Ok(())
    }

    /// Shows another Space. Nothing that runs is stopped, frozen or moved: switching
    /// only changes which Space is visible.
    pub fn switch_to(&mut self, id: SpaceId) -> Result<(), CatalogError> {
        match self.space(id) {
            Some(space) if space.listed => {
                self.visible = id;
                Ok(())
            }
            _ => Err(CatalogError::NoSuchSpace(id)),
        }
    }

    /// Shares `source`, a folder, into Space `target` as `alias`. `places` says where the
    /// Spaces' folders are and where the user's home is: a folder outside the home and
    /// the Spaces' homes, a hidden folder (applications' settings), a Space's state or
    /// records, or a folder already in the target Space cannot be shared.
    pub fn share(
        &mut self,
        target: SpaceId,
        source: &Path,
        alias: &str,
        writable: bool,
        places: &crate::Places,
    ) -> Result<(), CatalogError> {
        if self.space(target).is_none() {
            return Err(CatalogError::NoSuchSpace(target));
        }
        if !valid_alias(alias) {
            return Err(CatalogError::Alias);
        }
        if self.shares.len() >= SHARES {
            return Err(CatalogError::TooManyShares);
        }
        let folded = alias.to_uppercase();
        if self
            .shares
            .iter()
            .any(|share| share.target == target && share.alias.to_uppercase() == folded)
        {
            return Err(CatalogError::AliasTaken);
        }
        let (source, from) = shareable(source, target, places)?;
        if self.space(from).is_none() {
            return Err(CatalogError::NoSuchSpace(from));
        }
        self.shares.push(Share {
            target,
            from,
            source,
            alias: alias.to_owned(),
            writable,
        });
        Ok(())
    }

    /// Takes a share away. The folder shared is not touched.
    pub fn unshare(&mut self, target: SpaceId, alias: &str) -> Result<Share, CatalogError> {
        let folded = alias.to_uppercase();
        let at = self
            .shares
            .iter()
            .position(|share| share.target == target && share.alias.to_uppercase() == folded)
            .ok_or(CatalogError::NoSuchShare)?;
        Ok(self.shares.remove(at))
    }

    /// The shares into Space `target`.
    pub fn shares_into(&self, target: SpaceId) -> impl Iterator<Item = &Share> {
        self.shares.iter().filter(move |share| share.target == target)
    }

    /// Whether the catalogue follows its rules; what is wrong when it does not.
    pub fn check(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!("format {} is not known", self.version));
        }
        if self.spaces.is_empty() || self.spaces.len() > SPACES {
            return Err(format!("{} Spaces", self.spaces.len()));
        }
        let mut seen = std::collections::HashSet::new();
        for space in &self.spaces {
            if space.id == 0 || space.id >= self.next_id {
                return Err(format!("Space {} is beyond the ids given so far", space.id));
            }
            if !seen.insert(space.id) {
                return Err(format!("two Spaces have the id {}", space.id));
            }
            if valid_name(&space.name).as_deref() != Some(space.name.as_str()) {
                return Err(format!("Space {} has a name that cannot be", space.id));
            }
        }
        if !self.spaces.iter().any(|space| space.listed) {
            return Err("no Space is listed".to_owned());
        }
        if !self
            .spaces
            .iter()
            .any(|space| space.id == self.visible && space.listed)
        {
            return Err(format!("the visible Space {} is not listed", self.visible));
        }
        if self.shares.len() > SHARES {
            return Err(format!("{} shares", self.shares.len()));
        }
        for (index, share) in self.shares.iter().enumerate() {
            if !seen.contains(&share.target) || !seen.contains(&share.from) {
                return Err(format!(
                    "the share {:?} names a Space that does not exist",
                    share.alias
                ));
            }
            if !valid_alias(&share.alias) || !share.source.is_absolute() {
                return Err(format!("the share {:?} cannot be", share.alias));
            }
            let folded = share.alias.to_uppercase();
            if self.shares[..index]
                .iter()
                .any(|other| other.target == share.target && other.alias.to_uppercase() == folded)
            {
                return Err(format!(
                    "two shares into Space {} are called {:?}",
                    share.target, share.alias
                ));
            }
        }
        if self.next_window == 0 {
            return Err("the window counter is 0".to_owned());
        }
        Ok(())
    }

    /// Reads the catalogue at `path`; a new one when there is none.
    pub fn load(path: &Path) -> Result<Catalog, CatalogError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Catalog::default()),
            Err(error) => return Err(CatalogError::Io(error.to_string())),
        };
        let catalog: Catalog =
            serde_json::from_slice(&bytes).map_err(|error| CatalogError::Corrupt(error.to_string()))?;
        catalog.check().map_err(CatalogError::Corrupt)?;
        Ok(catalog)
    }

    /// Writes the catalogue to `path` in one step, after checking it.
    pub fn save(&self, path: &Path) -> Result<(), CatalogError> {
        self.check().map_err(CatalogError::Corrupt)?;
        let text = serde_json::to_vec_pretty(self).map_err(|error| CatalogError::Io(error.to_string()))?;
        crate::write_atomically(path, &text).map_err(|error| CatalogError::Io(error.to_string()))
    }
}

/// The folder `source` as it is shared into `target`, and the Space it belongs to, when
/// it may be shared: an existing folder, not a symbolic link, in another Space's home
/// (Personal's home is the user's own) and not hidden there (hidden folders hold
/// applications' settings), and not the folder that holds the Spaces.
fn shareable(
    source: &Path,
    target: SpaceId,
    places: &crate::Places,
) -> Result<(PathBuf, SpaceId), CatalogError> {
    let refuse = |why: &str| Err(CatalogError::Source(why.to_owned()));
    if !source.is_absolute() {
        return refuse("it is not a whole path");
    }
    let Ok(metadata) = fs::symlink_metadata(source) else {
        return refuse("it does not exist");
    };
    if metadata.file_type().is_symlink() {
        return refuse("it is a link to another place");
    }
    if !metadata.is_dir() {
        return refuse("only folders can be shared");
    }
    let source = source
        .canonicalize()
        .map_err(|error| CatalogError::Source(error.to_string()))?;
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let spaces = canonical(&places.root);
    if spaces.starts_with(&source) {
        return refuse("it holds the folders of the Spaces");
    }
    let hidden = |inside: &Path| {
        inside
            .components()
            .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
    };
    if let Ok(inside) = source.strip_prefix(&spaces) {
        let mut parts = inside.components();
        let from: Option<SpaceId> = parts
            .next()
            .and_then(|part| part.as_os_str().to_str()?.parse().ok());
        let area = parts
            .next()
            .map(|part| part.as_os_str().to_string_lossy().into_owned());
        let (Some(from), Some(crate::places::HOME)) =
            (from.filter(|id| *id != crate::places::PERSONAL), area.as_deref())
        else {
            return refuse("only what is in a Space's home can be shared");
        };
        if from == target {
            return refuse("it is already in this Space");
        }
        if hidden(parts.as_path()) {
            return refuse("hidden folders hold applications' settings");
        }
        return Ok((source, from));
    }
    let Ok(inside) = source.strip_prefix(canonical(&places.home)) else {
        return refuse("it is not in your home folder or a Space's");
    };
    if target == crate::places::PERSONAL {
        return refuse("it is already in this Space");
    }
    if hidden(inside) {
        return refuse("hidden folders hold applications' settings");
    }
    Ok((source, crate::places::PERSONAL))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_shares_its_folder_and_no_longer_the_one_before() {
        let root = crate::testing::scratch("workspace");
        let home = root.join("home");
        let (web, game) = (home.join("projects/web"), home.join("projects/game"));
        fs::create_dir_all(&web).unwrap();
        fs::create_dir_all(&game).unwrap();
        let places = crate::Places::new(home.clone(), root.join("spaces"));
        let mut catalog = Catalog::default();
        let id = catalog.create("site", 0).unwrap();
        catalog
            .set_workspace(
                id,
                Some("web"),
                Some(&web),
                &["org.test.Editor".to_owned()],
                &places,
            )
            .unwrap();
        let aliases = |catalog: &Catalog| {
            catalog
                .shares_into(id)
                .map(|share| share.alias.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(aliases(&catalog), ["web"]);
        assert_eq!(Catalog::title(catalog.space(id).unwrap()), "Web · site");
        catalog
            .set_workspace(id, Some("game"), Some(&game), &[], &places)
            .unwrap();
        assert_eq!(aliases(&catalog), ["game"]);
        assert_eq!(catalog.space(id).unwrap().apps, Vec::<String>::new());
        assert_eq!(
            catalog.set_workspace(id, Some("spreadsheet"), None, &[], &places),
            Err(CatalogError::Kind)
        );
        // The share's link in the Space's home.
        let space = places.space(id);
        crate::storage::link_shares(&space, catalog.shares_into(id)).unwrap();
        assert_eq!(fs::read_link(space.shared().join("game")).unwrap(), game);
        catalog
            .set_workspace(id, Some("game"), None, &[], &places)
            .unwrap();
        crate::storage::link_shares(&space, catalog.shares_into(id)).unwrap();
        assert!(fs::symlink_metadata(space.shared().join("game")).is_err());
        let _ = fs::remove_dir_all(&root);
    }
    use crate::testing::scratch;

    #[test]
    fn spaces_are_created_with_ids_that_only_grow() {
        let mut catalog = Catalog::default();
        assert_eq!(catalog.space(1).unwrap().name, "Personal");
        assert_eq!(catalog.create("  Work  ", 0), Ok(2));
        assert_eq!(catalog.space(2).unwrap().name, "Work");
        // Names need not be unique; they must be 1–127 bytes without control characters.
        assert_eq!(catalog.create("Work", 0), Ok(3));
        assert_eq!(catalog.create("", 0), Err(CatalogError::Name));
        assert_eq!(catalog.create("A\tB", 0), Err(CatalogError::Name));
        assert_eq!(catalog.create(&"x".repeat(128), 0), Err(CatalogError::Name));
        assert_eq!(catalog.create(&"x".repeat(127), 0), Ok(4));
        // A refused creation spends no id.
        assert_eq!(catalog.next_id, 5);
        while catalog.spaces.len() < SPACES {
            catalog.create("more", 0).unwrap();
        }
        assert_eq!(
            catalog.create("one too many", 0),
            Err(CatalogError::TooManySpaces)
        );
    }

    #[test]
    fn a_quota_is_never_set_below_what_a_space_uses() {
        let mut catalog = Catalog::default();
        let id = catalog.create("Work", 0).unwrap();
        assert_eq!(
            catalog.set_quota(id, 1000, 2000),
            Err(CatalogError::BelowUsage(2000))
        );
        assert_eq!(catalog.space(id).unwrap().quota, 0);
        assert_eq!(catalog.set_quota(id, 2000, 2000), Ok(()));
        assert_eq!(catalog.set_quota(id, 0, 5000), Ok(()));
        assert_eq!(catalog.set_quota(99, 1, 0), Err(CatalogError::NoSuchSpace(99)));
    }

    #[test]
    fn switching_changes_what_is_visible_and_nothing_else() {
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let before = catalog.clone();
        catalog.switch_to(work).unwrap();
        assert_eq!(catalog.visible, work);
        assert_eq!(catalog.spaces, before.spaces);
        assert_eq!(catalog.switch_to(42), Err(CatalogError::NoSuchSpace(42)));
    }

    #[test]
    fn unlisting_keeps_the_space_as_retained_storage() {
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        catalog.switch_to(work).unwrap();
        catalog.unlist(work).unwrap();
        assert_eq!(
            catalog.retained().map(|space| space.id).collect::<Vec<_>>(),
            [work]
        );
        assert_eq!(catalog.visible, 1);
        assert_eq!(catalog.switch_to(work), Err(CatalogError::NoSuchSpace(work)));
        assert_eq!(catalog.unlist(1), Err(CatalogError::LastSpace));
        catalog.relist(work).unwrap();
        assert_eq!(catalog.listed().count(), 2);
    }

    #[test]
    fn folders_are_shared_under_an_alias_unique_in_their_target() {
        let home = scratch("share-home");
        let places = crate::Places::new(home.clone(), home.join(".local/share/amityos/spaces"));
        let mut catalog = Catalog::default();
        let work = catalog.create("Work", 0).unwrap();
        let docs = home.join("Documents");
        fs::create_dir_all(&docs).unwrap();
        fs::write(home.join("note.txt"), "x").unwrap();
        let school = catalog.create("School", 0).unwrap();
        catalog.share(work, &docs, "Docs", false, &places).unwrap();
        assert_eq!(catalog.shares[0].from, 1);
        assert_eq!(
            catalog.share(work, &docs, "DOCS", true, &places),
            Err(CatalogError::AliasTaken)
        );
        // The same folder may be shared again under another name, and into another Space.
        catalog.share(work, &docs, "Papers", true, &places).unwrap();
        catalog.share(school, &docs, "Docs", false, &places).unwrap();
        for alias in [
            "",
            ".",
            "..",
            " x",
            "x ",
            "x.",
            "a:b",
            "a/b",
            "a\u{7}",
            &"y".repeat(64),
        ] {
            assert_eq!(
                catalog.share(work, &docs, alias, false, &places),
                Err(CatalogError::Alias),
                "{alias:?}"
            );
        }
        assert_eq!(
            catalog.share(99, &docs, "Docs", false, &places),
            Err(CatalogError::NoSuchSpace(99))
        );
        let refused = |catalog: &mut Catalog, target, source: &Path| {
            matches!(
                catalog.share(target, source, "Refused", false, &places),
                Err(CatalogError::Source(_))
            )
        };
        // Only existing folders.
        assert!(refused(&mut catalog, work, &home.join("note.txt")));
        assert!(refused(&mut catalog, work, &home.join("missing")));
        assert!(refused(&mut catalog, work, Path::new("relative")));
        // Only in the home or a Space's home, never hidden, never the Spaces' folder.
        assert!(refused(&mut catalog, work, Path::new("/etc")));
        fs::create_dir_all(home.join(".config/app")).unwrap();
        assert!(refused(&mut catalog, work, &home.join(".config/app")));
        assert!(refused(&mut catalog, work, &home));
        // Personal's folders are already in Personal.
        assert!(refused(&mut catalog, 1, &docs));
        // Another Space's home can be shared; its state and records, and the target's own
        // folders, cannot.
        let school_places = places.space(school);
        for folder in school_places.folders() {
            fs::create_dir_all(folder).unwrap();
        }
        fs::create_dir_all(school_places.home.join("Thesis/.git")).unwrap();
        catalog
            .share(work, &school_places.home.join("Thesis"), "Thesis", true, &places)
            .unwrap();
        assert_eq!(catalog.shares.last().unwrap().from, school);
        catalog
            .share(1, &school_places.home.join("Thesis"), "Thesis", false, &places)
            .unwrap();
        assert!(refused(
            &mut catalog,
            work,
            &school_places.home.join("Thesis/.git")
        ));
        assert!(refused(&mut catalog, work, &school_places.config));
        assert!(refused(&mut catalog, work, &school_places.records));
        assert!(refused(&mut catalog, school, &school_places.home.join("Thesis")));
        assert!(refused(&mut catalog, work, &places.root));
        fs::create_dir_all(places.space(1).records).unwrap();
        assert!(refused(&mut catalog, work, &places.space(1).records));
        // A link is not followed.
        std::os::unix::fs::symlink(&docs, home.join("link")).unwrap();
        assert!(refused(&mut catalog, work, &home.join("link")));

        assert_eq!(catalog.shares_into(work).count(), 3);
        let removed = catalog.unshare(work, "docs").unwrap();
        assert_eq!(removed.alias, "Docs");
        assert!(docs.is_dir());
        assert_eq!(catalog.unshare(work, "Docs"), Err(CatalogError::NoSuchShare));
        catalog.check().unwrap();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_catalogue_is_kept_whole_and_a_broken_one_is_left_alone() {
        let folder = scratch("catalog");
        let path = folder.join("spaces.json");
        // None yet: a new one.
        assert_eq!(Catalog::load(&path).unwrap(), Catalog::default());
        let mut catalog = Catalog::default();
        catalog.create("Work", 1 << 30).unwrap();
        catalog.save(&path).unwrap();
        assert_eq!(Catalog::load(&path).unwrap(), catalog);
        // A broken one is reported and not replaced.
        fs::write(&path, b"{ not json").unwrap();
        assert!(matches!(Catalog::load(&path), Err(CatalogError::Corrupt(_))));
        assert_eq!(fs::read(&path).unwrap(), b"{ not json");
        let mut reused = catalog.clone();
        reused.spaces[1].id = 9;
        fs::write(&path, serde_json::to_vec(&reused).unwrap()).unwrap();
        assert!(matches!(Catalog::load(&path), Err(CatalogError::Corrupt(why)) if why.contains("beyond")));
        let mut twice = catalog.clone();
        twice.spaces[1].id = 1;
        assert!(twice.check().unwrap_err().contains("two Spaces"));
        let mut hidden = catalog.clone();
        hidden.visible = 7;
        assert!(hidden.save(&path).is_err());
        let _ = fs::remove_dir_all(&folder);
    }
}
