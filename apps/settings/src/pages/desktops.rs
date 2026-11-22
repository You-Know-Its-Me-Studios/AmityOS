//! Settings > Desktops & workspaces (design screenshot 29): the workspaces (Spaces,
//! decision 0011) with their kind, project folder, the applications they open with and
//! what Amity knows of them; making, changing and removing one; and how workspaces
//! behave.
//!
//! The workspaces are the Spaces' catalogue (`amity_spaces::Catalog`), read when the page
//! opens and every two seconds while it is shown (the shell writes it when the user
//! switches); a change is written to it at once.

use amity_config::Settings as _;
use amity_spaces::{Catalog, Places, Space, SpaceId};
use amity_ui::{
    controls::switch,
    icon::{icon, Icon},
    pressable::{pressable, Appearance},
    rows::{dropdown_with, field_style, section, DropdownLook},
    surfaces::{card, rows},
    text::{font, label, tracked},
    theme,
    tokens::typography,
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, space, text::Wrapping, text_input, Column},
    Alignment, Background, Color, Element, Length, Padding, Task,
};

use super::outlined;

const VIOLET: Color = Color::from_rgb(0x8B as f32 / 255.0, 0x5C as f32 / 255.0, 0xF6 as f32 / 255.0);
const ACTIVE_ROW: Color = Color::from_rgb(0x1C as f32 / 255.0, 0x17 as f32 / 255.0, 0x3F as f32 / 255.0);
const ACTIVE_TAG: Color = Color::from_rgb(0x3D as f32 / 255.0, 0x2C as f32 / 255.0, 0x76 as f32 / 255.0);
const ACTIVE_TEXT: Color = Color::from_rgb(0xED as f32 / 255.0, 0xE9 as f32 / 255.0, 0xFE as f32 / 255.0);
const DANGER_TEXT: Color = Color::from_rgb(0xFC as f32 / 255.0, 0xA5 as f32 / 255.0, 0xA5 as f32 / 255.0);
/// The table's columns, from the card's left.
const COLUMNS: [f32; 4] = [19.0, 198.0, 376.0, 554.0];
const COLUMN_WIDTHS: [f32; 4] = [168.0, 165.0, 165.0, 152.0];

/// The colour of a workspace's kind.
fn kind_color(kind: Option<&str>) -> Color {
    match kind {
        Some("web") => theme::accent_mid(),
        Some("game") => Color::from_rgb8(0x60, 0xA5, 0xFA),
        Some("mobile") => Color::from_rgb8(0x67, 0xE8, 0xF9),
        Some("design") => Color::from_rgb8(0xF0, 0xAB, 0xFC),
        _ => theme::body(),
    }
}

/// A kind in the editor's dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind(pub Option<&'static str>);

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            None => "No kind",
            Some("web") => "Web app",
            Some("game") => "Game dev",
            Some("mobile") => "Mobile app",
            Some("design") => "Design",
            Some(other) => other,
        })
    }
}

/// An animation in the dropdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation(pub &'static str);

impl std::fmt::Display for Animation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            "slide" => "Slide",
            "fade" => "Fade",
            _ => "None",
        })
    }
}

/// A workspace being made (`id` None) or changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Editor {
    pub id: Option<SpaceId>,
    pub name: String,
    pub kind: Option<&'static str>,
    pub folder: String,
    /// The applications' names, separated by commas.
    pub apps: String,
    /// The storage limit in whole MiB; 0 is none (not for Personal, the user's own home).
    pub quota: String,
    /// What the workspace's folder takes now, when it has one.
    pub used: Option<u64>,
    /// The limit as stored, in bytes: kept as it is when the field is not changed, so
    /// that saving never rounds it (spaces spec 2.5).
    pub stored_quota: u64,
}

#[derive(Debug, Default)]
pub struct Model {
    places: Option<Places>,
    catalog: Option<Result<Catalog, String>>,
    settings: amity_config::Workspaces,
    /// The installed applications: (desktop file id, name).
    installed: Vec<(String, String)>,
    editor: Option<Editor>,
    notice: Option<(String, bool)>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Tick,
    New,
    Edit(SpaceId),
    Remove(SpaceId),
    Name(String),
    ChooseKind(Kind),
    Folder(String),
    Apps(String),
    Quota(String),
    Save,
    Cancel,
    ChooseAnimation(Animation),
    SwitchRestore,
    SwitchMemory,
}

impl Model {
    pub fn load() -> Model {
        Model {
            places: Places::detect(),
            settings: amity_config::Workspaces::load(),
            ..Model::default()
        }
    }

    pub fn shown(&mut self) -> Task<Message> {
        self.settings = amity_config::Workspaces::load();
        self.installed = amity_apps::installed_applications()
            .into_iter()
            .map(|entry| (entry.id, entry.name))
            .collect();
        self.read();
        Task::none()
    }

    fn read(&mut self) {
        self.catalog = self
            .places
            .as_ref()
            .map(|places| Catalog::load(&places.catalog()).map_err(|error| error.to_string()));
    }

    fn catalog(&self) -> Option<&Catalog> {
        self.catalog.as_ref().and_then(|catalog| catalog.as_ref().ok())
    }

    fn name_of_app(&self, id: &str) -> String {
        self.installed
            .iter()
            .find(|(app, _)| app == id)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_owned())
    }

    /// Changes the catalogue as it is on disk now, and writes it.
    fn change(&mut self, work: impl FnOnce(&mut Catalog, &Places) -> Result<(), String>) -> bool {
        let Some(places) = self.places.clone() else {
            self.notice = Some(("There is no home folder for workspaces.".to_owned(), true));
            return false;
        };
        let mut catalog = match Catalog::load(&places.catalog()) {
            Ok(catalog) => catalog,
            Err(error) => {
                self.notice = Some((format!("The workspaces cannot be read: {error}"), true));
                return false;
            }
        };
        let result = work(&mut catalog, &places)
            .and_then(|()| catalog.save(&places.catalog()).map_err(|error| error.to_string()));
        match result {
            Ok(()) => {
                self.catalog = Some(Ok(catalog));
                self.notice = None;
                true
            }
            Err(error) => {
                self.notice = Some((error, true));
                false
            }
        }
    }

    fn store(&mut self) {
        if let Err(error) = self.settings.save() {
            self.notice = Some((format!("The setting was not stored: {error}"), true));
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                if self.editor.is_none() {
                    self.read();
                }
            }
            Message::New => {
                self.editor = Some(Editor {
                    kind: Some("web"),
                    quota: "0".to_owned(),
                    ..Editor::default()
                });
                self.notice = None;
            }
            Message::Edit(id) => {
                if let Some(space) = self.catalog().and_then(|catalog| catalog.space(id)).cloned() {
                    let home = self.places.as_ref().map(|places| places.home.clone());
                    self.editor = Some(Editor {
                        id: Some(id),
                        name: space.name.clone(),
                        kind: space.kind.as_deref().and_then(|kind| {
                            amity_spaces::catalog::KINDS
                                .iter()
                                .copied()
                                .find(|known| *known == kind)
                        }),
                        folder: space
                            .folder
                            .as_ref()
                            .map(|folder| tilde(folder, home.as_deref()))
                            .unwrap_or_default(),
                        apps: space
                            .apps
                            .iter()
                            .map(|app| self.name_of_app(app))
                            .collect::<Vec<_>>()
                            .join(", "),
                        quota: (space.quota / MIB).to_string(),
                        stored_quota: space.quota,
                        used: self.places.as_ref().and_then(|places| used_by(places, id)),
                    });
                    self.notice = None;
                }
            }
            Message::Remove(id) => {
                self.change(|catalog, _| {
                    // The visible workspace gives its place to Personal first.
                    if catalog.visible == id {
                        catalog
                            .switch_to(amity_spaces::places::PERSONAL)
                            .map_err(|error| error.to_string())?;
                    }
                    catalog.unlist(id).map_err(|error| error.to_string())
                });
            }
            Message::Name(name) => {
                if let Some(editor) = &mut self.editor {
                    editor.name = name.chars().take(127).collect();
                }
            }
            Message::ChooseKind(Kind(kind)) => {
                if let Some(editor) = &mut self.editor {
                    editor.kind = kind;
                }
            }
            Message::Folder(folder) => {
                if let Some(editor) = &mut self.editor {
                    editor.folder = folder.chars().take(400).collect();
                }
            }
            Message::Apps(apps) => {
                if let Some(editor) = &mut self.editor {
                    editor.apps = apps.chars().take(400).collect();
                }
            }
            Message::Quota(quota) => {
                if let Some(editor) = &mut self.editor {
                    editor.quota = quota.chars().filter(char::is_ascii_digit).take(9).collect();
                }
            }
            Message::Cancel => {
                self.editor = None;
                self.notice = None;
            }
            Message::Save => {
                let Some(editor) = self.editor.clone() else {
                    return Task::none();
                };
                let home = self.places.as_ref().map(|places| places.home.clone());
                let folder = editor.folder.trim();
                let folder = (!folder.is_empty()).then(|| expand(folder, home.as_deref()));
                if let Some(folder) = &folder {
                    if !folder.is_dir() {
                        self.notice = Some((format!("There is no folder {}.", folder.display()), true));
                        return Task::none();
                    }
                }
                // Applications by name, as they are installed.
                let mut apps = Vec::new();
                for wanted in editor
                    .apps
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    match self
                        .installed
                        .iter()
                        .find(|(_, name)| name.eq_ignore_ascii_case(wanted))
                    {
                        Some((id, _)) => apps.push(id.clone()),
                        None => {
                            self.notice =
                                Some((format!("No application called {wanted} is installed."), true));
                            return Task::none();
                        }
                    }
                }
                let personal = editor.id == Some(amity_spaces::places::PERSONAL);
                let quota = if personal {
                    0
                } else if editor.id.is_some() && editor.quota == (editor.stored_quota / MIB).to_string() {
                    editor.stored_quota
                } else {
                    match amity_spaces::storage::quota_from_mib(if editor.quota.is_empty() {
                        "0"
                    } else {
                        &editor.quota
                    }) {
                        Ok(quota) => quota,
                        Err(why) => {
                            self.notice = Some((why.to_owned(), true));
                            return Task::none();
                        }
                    }
                };
                let mut saved_id = None;
                let saved = self.change(|catalog, places| {
                    let id = match editor.id {
                        Some(id) => {
                            catalog
                                .rename(id, &editor.name)
                                .map_err(|error| error.to_string())?;
                            id
                        }
                        None => catalog
                            .create(&editor.name, 0)
                            .map_err(|error| error.to_string())?,
                    };
                    catalog
                        .set_workspace(id, editor.kind, folder.as_deref(), &apps, places)
                        .map_err(|error| error.to_string())?;
                    if id != amity_spaces::places::PERSONAL {
                        // A limit below what the workspace takes now is refused.
                        let used = used_by(places, id).unwrap_or(0);
                        catalog.set_quota(id, quota, used).map_err(|error| match error {
                            amity_spaces::CatalogError::BelowUsage(used) => format!(
                                "The workspace takes {} already: its limit cannot be smaller.",
                                amity_spaces::storage::format_mib(used)
                            ),
                            other => other.to_string(),
                        })?;
                    }
                    saved_id = Some(id);
                    Ok(())
                });
                if saved {
                    self.editor = None;
                    if let (Some(id), Some(places)) = (saved_id, self.places.clone()) {
                        if id != amity_spaces::places::PERSONAL {
                            self.notice = enforce_quota(&places, id, quota);
                        }
                    }
                }
            }
            Message::ChooseAnimation(Animation(animation)) => {
                self.settings.animation = animation.to_owned();
                self.store();
            }
            Message::SwitchRestore => {
                self.settings.restore_windows = !self.settings.restore_windows;
                let on = self.settings.restore_windows;
                self.store();
                // Each workspace's record of its windows follows.
                self.change(|catalog, _| {
                    let ids: Vec<SpaceId> = catalog.spaces.iter().map(|space| space.id).collect();
                    for id in ids {
                        catalog
                            .set_restore_session(id, on)
                            .map_err(|error| error.to_string())?;
                    }
                    Ok(())
                });
            }
            Message::SwitchMemory => {
                self.settings.separate_memory = !self.settings.separate_memory;
                self.store();
            }
        }
        Task::none()
    }

    /// What the page shows, for the checks.
    pub fn state(&self) -> serde_json::Value {
        let home = self.places.as_ref().map(|places| places.home.clone());
        serde_json::json!({
            "read": self.catalog().is_some(),
            "workspaces": self.catalog().map(|catalog| catalog.listed().map(|space| serde_json::json!({
                "id": space.id,
                "title": Catalog::title(space),
                "active": space.id == catalog.visible,
                "folder": space.folder.as_ref().map(|folder| tilde(folder, home.as_deref())),
                "apps": space.apps.iter().map(|app| self.name_of_app(app)).collect::<Vec<_>>(),
            })).collect::<Vec<_>>()),
            "editing": self.editor.as_ref().map(|editor| serde_json::json!({
                "id": editor.id,
                "name": editor.name,
                "kind": editor.kind,
                "folder": editor.folder,
                "apps": editor.apps,
                "quota": editor.quota,
                "used": editor.used,
            })),
            "quotas": self.catalog().map(|catalog| catalog.listed().map(|space| (space.id, space.quota)).collect::<Vec<_>>()),
            "animation": self.settings.animation,
            "restore": self.settings.restore_windows,
            "memory": self.settings.separate_memory,
            "notice": self.notice.as_ref().map(|(text, _)| text.clone()),
        })
    }
}

const MIB: u64 = 1024 * 1024;

/// What workspace `id`'s folder takes now; `None` when it has none yet.
fn used_by(places: &Places, id: SpaceId) -> Option<u64> {
    let folder = places.space(id).folder;
    folder
        .is_dir()
        .then(|| {
            amity_spaces::storage::measure(&folder, None)
                .map(|usage| usage.bytes)
                .ok()
        })
        .flatten()
}

/// Makes workspace `id`'s folders (a btrfs subvolume where the file system allows) and
/// sets its storage limit through `amity-space-quota` as the file system allows. Returns
/// what the page says, if anything: a limit that cannot be enforced is kept and shown.
fn enforce_quota(places: &Places, id: SpaceId, quota: u64) -> Option<(String, bool)> {
    let space = places.space(id);
    if let Err(error) = amity_spaces::storage::make(&amity_spaces::System, &space) {
        return Some((
            format!("The workspace's folders could not be made: {error}"),
            true,
        ));
    }
    if !amity_spaces::storage::is_subvolume(&space.folder) {
        return (quota > 0).then(|| {
            (
                "The storage limit is kept but not enforced: the workspace's folder is not on a btrfs volume.".to_owned(),
                false,
            )
        });
    }
    let output = std::process::Command::new("pkexec")
        .arg("amity-space-quota")
        .arg(&space.folder)
        .arg(quota.to_string())
        .stdin(std::process::Stdio::null())
        .env("LC_ALL", "C")
        .output();
    match output {
        Ok(output) if output.status.success() => None,
        Ok(output) => {
            let said = String::from_utf8_lossy(&output.stderr);
            let line = said
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .trim()
                .trim_start_matches("amity-space-quota: ")
                .to_owned();
            Some((
                format!("The storage limit is kept but not enforced: {line}"),
                false,
            ))
        }
        Err(error) => Some((
            format!("The storage limit is kept but not enforced: pkexec could not be run ({error})."),
            false,
        )),
    }
}

/// `~/projects/web` for a folder in the home.
fn tilde(folder: &std::path::Path, home: Option<&std::path::Path>) -> String {
    match home.and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

/// A folder typed with `~/` at its start.
fn expand(folder: &str, home: Option<&std::path::Path>) -> std::path::PathBuf {
    match (folder.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => std::path::PathBuf::from(folder),
    }
}

fn heading<'a>(words: &'static str) -> Element<'a, Message> {
    tracked(words, typography::OVERLINE.size(12.0, 16.0))
        .color(theme::muted())
        .into()
}

fn cell<'a>(content: impl Into<Element<'a, Message>>, at: usize) -> Element<'a, Message> {
    container(content).width(COLUMN_WIDTHS[at]).into()
}

fn workspace_row<'a>(model: &'a Model, catalog: &'a Catalog, workspace: &'a Space) -> Element<'a, Message> {
    let active = workspace.id == catalog.visible;
    let home = model.places.as_ref().map(|places| places.home.as_path());
    let color = kind_color(workspace.kind.as_deref());
    let dot = container(space())
        .width(10)
        .height(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: iced::border::rounded(3.0),
            ..container::Style::default()
        });
    let mut first = row![
        dot,
        space().width(10),
        label(
            Catalog::title(workspace),
            typography::LABEL.weight(500).size(14.0, 17.0)
        )
        .color(theme::text())
        .wrapping(Wrapping::Word)
        .width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if active {
        first = first.push(
            container(label("Active", typography::CAPTION.size(11.0, 14.0)).color(ACTIVE_TEXT))
                .height(17.5)
                .padding(Padding::from([0.0, 7.0]))
                .align_y(Vertical::Center)
                .style(|_| container::Style {
                    background: Some(Background::Color(ACTIVE_TAG)),
                    border: iced::border::rounded(5.5),
                    ..container::Style::default()
                }),
        );
    }
    let folder = workspace
        .folder
        .as_ref()
        .map(|folder| tilde(folder, home))
        .unwrap_or_else(|| {
            if workspace.id == amity_spaces::places::PERSONAL {
                "~/".to_owned()
            } else {
                "–".to_owned()
            }
        });
    let apps: Vec<String> = workspace.apps.iter().map(|app| model.name_of_app(app)).collect();
    let mut actions =
        row![outlined("Edit", 32.0).on_press(Message::Edit(workspace.id))].align_y(Alignment::Center);
    if workspace.id != amity_spaces::places::PERSONAL {
        actions = actions.push(space().width(6)).push(
            pressable(label("Remove", typography::BUTTON.weight(400).size(13.0, 18.0)).color(DANGER_TEXT))
                .height(32)
                .padding(Padding::from([0.0, 10.5]))
                .center()
                .on_press(Message::Remove(workspace.id))
                .style(|status| {
                    if status.hovered || status.pressed {
                        Appearance::filled(
                            Color {
                                a: 0.12,
                                ..theme::danger()
                            },
                            7.0,
                        )
                    } else {
                        Appearance::clear(7.0)
                    }
                }),
        );
    }
    let content = row![
        space().width(COLUMNS[0] - 1.0),
        cell(first, 0),
        space().width(COLUMNS[1] - COLUMNS[0] - COLUMN_WIDTHS[0]),
        cell(
            label(folder, typography::CODE.size(13.0, 17.5))
                .color(theme::body())
                .wrapping(Wrapping::Glyph),
            1
        ),
        space().width(COLUMNS[2] - COLUMNS[1] - COLUMN_WIDTHS[1]),
        cell(
            label(
                if apps.is_empty() {
                    "–".to_owned()
                } else {
                    apps.join(", ")
                },
                typography::BODY.size(14.0, 17.0)
            )
            .color(theme::body())
            .wrapping(Wrapping::Word),
            2
        ),
        space().width(COLUMNS[3] - COLUMNS[2] - COLUMN_WIDTHS[2]),
        // Amity indexes nothing yet: every workspace has its general knowledge.
        cell(
            label("General", typography::BODY.size(14.0, 17.0)).color(theme::muted()),
            3
        ),
        space().width(Length::Fill),
        actions,
        space().width(18.0),
    ]
    .align_y(Alignment::Center);
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([12.0, 0.0]))
        .style(move |_| container::Style {
            background: active.then_some(Background::Color(ACTIVE_ROW)),
            ..container::Style::default()
        })
        .into()
}

fn table(model: &Model) -> Element<'_, Message> {
    let Some(catalog) = model.catalog() else {
        let words = match &model.catalog {
            Some(Err(problem)) => format!("The workspaces cannot be read: {problem}."),
            _ => "There is no home folder for workspaces.".to_owned(),
        };
        return card(
            container(label(words, typography::SMALL.size(13.0, 18.0)).color(theme::warning()))
                .padding(Padding::from([14.0, 19.0])),
        )
        .width(Length::Fill)
        .into();
    };
    let header = container(
        row![
            space().width(COLUMNS[0] - 1.0),
            cell(heading("Workspace"), 0),
            space().width(COLUMNS[1] - COLUMNS[0] - COLUMN_WIDTHS[0]),
            cell(heading("Folder"), 1),
            space().width(COLUMNS[2] - COLUMNS[1] - COLUMN_WIDTHS[1]),
            cell(heading("Opens with"), 2),
            space().width(COLUMNS[3] - COLUMNS[2] - COLUMN_WIDTHS[2]),
            cell(heading("Amity context"), 3),
        ]
        .align_y(Alignment::Center),
    )
    .height(35)
    .align_y(Vertical::Center);
    let mut items: Vec<Element<'_, Message>> = vec![header.into()];
    for space in catalog.listed() {
        items.push(workspace_row(model, catalog, space));
    }
    card(rows(items)).width(Length::Fill).into()
}

fn editor(editor: &Editor) -> Element<'static, Message> {
    let field = |placeholder: &'static str,
                 value: &str,
                 on_input: fn(String) -> Message,
                 code: bool|
     -> Element<'static, Message> {
        let style = if code {
            typography::CODE.size(13.0, 18.0)
        } else {
            typography::BODY.size(14.0, 20.0)
        };
        text_input(placeholder, value)
            .on_input(on_input)
            .on_submit(Message::Save)
            .font(font(style))
            .size(style.size)
            .padding(Padding::from([7.0, 12.0]))
            .style(|_, status| field_style(status))
            .into()
    };
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 16.0,
        corner: 8.0,
        spacing: 7.5,
        left: 13.5,
        right: 12.0,
    };
    let kinds: Vec<Kind> = std::iter::once(Kind(None))
        .chain(amity_spaces::catalog::KINDS.iter().map(|kind| Kind(Some(kind))))
        .collect();
    let caption =
        |words: &'static str| label(words, typography::SMALL.size(12.0, 16.0)).color(theme::muted());
    let save = pressable(
        label(
            if editor.id.is_some() {
                "Save"
            } else {
                "Create workspace"
            },
            typography::BUTTON.weight(600).size(13.0, 18.0),
        )
        .color(Color::WHITE),
    )
    .height(34)
    .padding(Padding::from([0.0, 14.0]))
    .center()
    .on_press(Message::Save)
    .style(|status| {
        Appearance::filled(
            if status.pressed {
                Color { a: 0.85, ..VIOLET }
            } else {
                VIOLET
            },
            8.0,
        )
    });
    card(
        column![
            label(
                if editor.id.is_some() {
                    "Change the workspace"
                } else {
                    "New workspace"
                },
                typography::LABEL.weight(500).size(14.0, 19.0)
            )
            .color(theme::text()),
            space().height(12),
            row![
                column![
                    caption("Name"),
                    space().height(4),
                    field("Name", &editor.name, Message::Name, false)
                ]
                .width(Length::FillPortion(3)),
                space().width(12),
                column![
                    caption("Kind"),
                    space().height(4),
                    dropdown_with(look, &kinds, Some(Kind(editor.kind)), Message::ChooseKind)
                ]
                .width(Length::Shrink),
                space().width(12),
                column![
                    caption("Project folder"),
                    space().height(4),
                    field("~/projects/name", &editor.folder, Message::Folder, true)
                ]
                .width(Length::FillPortion(4)),
            ]
            .align_y(Alignment::End),
            space().height(10),
            row![
                column![
                    caption("Opens with (application names, separated by commas)"),
                    space().height(4),
                    field("Text Editor, Files", &editor.apps, Message::Apps, false)
                ]
                .width(Length::FillPortion(5)),
                space().width(12),
                quota_field(editor, field("0", &editor.quota, Message::Quota, true)),
            ]
            .align_y(Alignment::End),
            space().height(14),
            row![
                space().width(Length::Fill),
                outlined("Cancel", 34.0).on_press(Message::Cancel),
                space().width(10),
                save
            ]
            .align_y(Alignment::Center),
        ]
        .padding(Padding::from([16.0, 19.0])),
    )
    .width(Length::Fill)
    .into()
}

/// The storage limit: whole MiB, 0 for none, with what the workspace takes now. Personal
/// is the user's own home and has none.
fn quota_field(editor: &Editor, input: Element<'static, Message>) -> Element<'static, Message> {
    if editor.id == Some(amity_spaces::places::PERSONAL) {
        return space().width(0).into();
    }
    let used = editor
        .used
        .map(|used| {
            format!(
                "Storage limit (MiB, 0 for none) · uses {}",
                amity_spaces::storage::format_mib(used)
            )
        })
        .unwrap_or_else(|| "Storage limit (MiB, 0 for none)".to_owned());
    column![
        label(used, typography::SMALL.size(12.0, 16.0)).color(theme::muted()),
        space().height(4),
        input
    ]
    .width(Length::FillPortion(3))
    .into()
}

fn behavior_row<'a>(title: &str, line: String, control: Element<'a, Message>) -> Element<'a, Message> {
    container(
        row![
            column![
                label(title, typography::LABEL.weight(500).size(14.0, 19.0)).color(theme::text()),
                space().height(1),
                label(line, typography::SMALL.size(13.0, 18.0)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            control,
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(59)
    .padding(Padding {
        left: 19.5,
        right: 18.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

fn behavior(model: &Model) -> Element<'_, Message> {
    let look = DropdownLook {
        text: typography::BUTTON.weight(400).size(13.0, 18.0),
        height: 34.0,
        chevron: 14.0,
        corner: 8.0,
        spacing: 5.5,
        left: 13.5,
        right: 14.0,
    };
    let animations: Vec<Animation> = amity_config::Workspaces::ANIMATIONS
        .iter()
        .map(|animation| Animation(animation))
        .collect();
    let chosen = animations
        .iter()
        .copied()
        .find(|animation| animation.0 == model.settings.animation);
    let templates: Vec<String> = amity_spaces::catalog::KINDS
        .iter()
        .map(|kind| Kind(Some(kind)).to_string())
        .collect();
    card(rows([
        behavior_row(
            "Switch animation",
            "How the screen moves between workspaces".to_owned(),
            dropdown_with(look, &animations, chosen, Message::ChooseAnimation),
        ),
        behavior_row(
            "Restore windows when you sign in",
            "Reopens each workspace's apps, files and terminals".to_owned(),
            switch(model.settings.restore_windows)
                .on_press(Message::SwitchRestore)
                .into(),
        ),
        behavior_row(
            "Separate Amity memory per workspace",
            "Amity only uses notes from the workspace you're in".to_owned(),
            switch(model.settings.separate_memory)
                .on_press(Message::SwitchMemory)
                .into(),
        ),
        behavior_row(
            "Workspace templates",
            format!("{} · {} templates", templates.join(", "), templates.len()),
            // Templates cannot be changed yet: there is no design for it.
            outlined("Manage templates", 34.0).into(),
        ),
    ]))
    .width(Length::Fill)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let new = pressable(
        row![
            icon(Icon::Plus, 16.0, Color::WHITE),
            space().width(8),
            label("New workspace", typography::BUTTON.weight(600).size(13.0, 18.0)).color(Color::WHITE),
        ]
        .align_y(Alignment::Center),
    )
    .height(38)
    .padding(Padding {
        left: 16.0,
        right: 16.0,
        ..Padding::ZERO
    })
    .center()
    .on_press(Message::New)
    .style(|status| {
        Appearance::filled(
            if status.pressed {
                Color { a: 0.85, ..VIOLET }
            } else {
                VIOLET
            },
            8.0,
        )
    });
    let header = row![
        container(crate::page_title("Desktops & workspaces")).width(Length::Fill),
        new
    ]
    .align_y(Alignment::Center)
    .height(38);
    let mut page: Column<'_, Message> = column![
        header,
        space().height(22),
        container(section("Your workspaces")).height(16),
        space().height(10),
        table(model),
    ];
    if let Some(open) = &model.editor {
        page = page.push(space().height(12)).push(editor(open));
    }
    page = page
        .push(space().height(22))
        .push(container(section("Behavior")).height(16))
        .push(space().height(10))
        .push(behavior(model));
    if let Some((text, failed)) = &model.notice {
        page = page.push(space().height(14)).push(
            label(text.clone(), typography::SMALL.size(13.0, 18.0)).color(if *failed {
                theme::warning()
            } else {
                theme::body()
            }),
        );
    }
    page.into()
}
