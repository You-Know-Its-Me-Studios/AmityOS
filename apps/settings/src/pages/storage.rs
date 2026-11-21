//! Settings > Storage (design screenshot 35): what uses the disk, and cleaning up.

use std::path::PathBuf;

use amity_config::Settings as _;
use amity_fs::{
    size_label,
    usage::{self, Breakdown, Folder, FolderKind, Scan},
};
use amity_ui::{
    controls::{button, switch, ButtonKind, ButtonSize},
    icon::{emblem, icon, Icon},
    rows::section,
    surfaces::{accent_card, card, panel, rows},
    text::label,
    theme,
    tokens::{line, text as ink, typography},
};
use iced::{
    alignment::Vertical,
    widget::{column, container, row, space, stack},
    Alignment, Color, Element, Length, Padding, Task,
};

#[derive(Clone, Debug)]
pub struct Model {
    /// `None` while the disk is being measured.
    scan: Option<Scan>,
    /// Size and free space, known at once.
    capacity: (u64, u64),
    home: PathBuf,
    settings: amity_config::Storage,
    /// The list of build caches that would be freed is shown.
    reviewing: bool,
    /// What the last clean-up did, or why it failed.
    notice: Option<String>,
    /// Whether anything reaches the system: not in a design fixture.
    live: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Scanned(Scan),
    Review,
    FreeIdleCaches,
    CleanUp(usize),
    EmptyTrashAutomatically,
}

const GB: u64 = 1_000_000_000;

fn fixture() -> Scan {
    let folder = |title: &str, location: &str, gigabytes: u64, kind: FolderKind| Folder {
        title: title.to_owned(),
        location: location.to_owned(),
        bytes: gigabytes * GB,
        kind,
    };
    Scan {
        breakdown: Breakdown {
            total: 1000 * GB,
            free: 412 * GB,
            system: 42 * GB,
            apps: 96 * GB,
            projects: 318 * GB,
            caches: 132 * GB,
        },
        build_caches: vec![usage::BuildCache {
            path: PathBuf::from("/home/amity/projects/old/node_modules"),
            kind: usage::CacheKind::NodeModules,
            bytes: 18 * GB,
            idle_days: 45,
        }],
        folders: vec![
            folder(
                "node_modules caches",
                "~/projects/*/node_modules",
                46,
                FolderKind::BuildCaches(Vec::new()),
            ),
            folder(
                "Godot exports",
                "~/games/skyline/export",
                21,
                FolderKind::AppCaches(PathBuf::new()),
            ),
            folder(
                "Downloads",
                "~/Downloads",
                14,
                FolderKind::Downloads(PathBuf::new()),
            ),
        ],
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

impl Model {
    pub fn load(fixture_name: Option<&str>) -> (Model, Task<Message>) {
        if fixture_name == Some("35") {
            let scan = fixture();
            let model = Model {
                capacity: (scan.breakdown.total, scan.breakdown.free),
                scan: Some(scan),
                home: PathBuf::from("/home/amity"),
                settings: amity_config::Storage::default(),
                reviewing: false,
                notice: None,
                live: false,
            };
            return (model, Task::none());
        }
        let home = home();
        let model = Model {
            scan: None,
            capacity: usage::capacity(&home),
            home: home.clone(),
            settings: amity_config::Storage::load(),
            reviewing: false,
            notice: None,
            live: true,
        };
        (model, measure(home))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Scanned(scan) => {
                self.capacity = (scan.breakdown.total, scan.breakdown.free);
                self.scan = Some(scan);
            }
            Message::Review => self.reviewing = !self.reviewing,
            Message::FreeIdleCaches => {
                let paths: Vec<PathBuf> = self
                    .scan
                    .as_ref()
                    .map(|scan| {
                        scan.idle_caches()
                            .iter()
                            .map(|cache| cache.path.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                return self.delete(paths);
            }
            Message::CleanUp(index) => {
                let Some(folder) = self
                    .scan
                    .as_ref()
                    .and_then(|scan| scan.folders.get(index))
                    .cloned()
                else {
                    return Task::none();
                };
                if !self.live {
                    return Task::none();
                }
                match folder.kind {
                    FolderKind::BuildCaches(paths) => return self.delete(paths),
                    FolderKind::AppCaches(path) => {
                        self.notice = Some(match usage::empty_directory(&path) {
                            Ok(freed) => format!("Freed {}.", size_label(freed)),
                            Err(error) => format!("{} could not be cleaned: {error}", folder.location),
                        });
                    }
                    FolderKind::Trash(path) => {
                        let count = amity_fs::trash::empty(&path);
                        self.notice = Some(format!("Deleted {count} items from the Trash."));
                    }
                    // The user's own files are shown, never deleted from here.
                    FolderKind::Downloads(path) => {
                        if let Err(error) = std::process::Command::new("xdg-open").arg(&path).spawn() {
                            self.notice = Some(format!("{} could not be opened: {error}", folder.location));
                        }
                        return Task::none();
                    }
                }
                self.scan = None;
                return measure(self.home.clone());
            }
            Message::EmptyTrashAutomatically => {
                self.settings.empty_trash_automatically = !self.settings.empty_trash_automatically;
                if self.live {
                    if let Err(error) = self.settings.save() {
                        self.notice = Some(format!("The setting was not saved: {error}"));
                    }
                }
            }
        }
        Task::none()
    }

    /// Deletes build caches and measures again.
    fn delete(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        if !self.live || paths.is_empty() {
            return Task::none();
        }
        let (freed, failures) = usage::delete_build_caches(&paths, &self.home);
        self.notice = Some(if failures.is_empty() {
            format!("Freed {}.", size_label(freed))
        } else {
            format!(
                "Freed {}; {} folders could not be deleted.",
                size_label(freed),
                failures.len()
            )
        });
        self.reviewing = false;
        self.scan = None;
        measure(self.home.clone())
    }
}

/// Measures the disk on a worker thread.
fn measure(home: PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(usage::scan(&home, std::time::SystemTime::now()));
            });
            receiver.await.unwrap_or_default()
        },
        Message::Scanned,
    )
}

/// The colours of the usage bar's groups.
fn group_colors() -> [Color; 4] {
    [
        Color::from_rgb8(0xE4, 0xE1, 0xF7),
        theme::color(amity_ui::tokens::accent::BLUE),
        theme::accent_color(),
        Color::from_rgb8(0xF5, 0x9E, 0x0B),
    ]
}

/// Where each group of the usage bar ends, in pixels from the bar's left end: at its
/// running total, to the nearest pixel.
fn group_ends(groups: [u64; 4], total: u64, width: f32) -> [f32; 4] {
    let total = total.max(1) as f64;
    let mut counted = 0u64;
    groups.map(|bytes| {
        counted += bytes;
        ((counted as f64 / total * f64::from(width)).round() as f32).min(width)
    })
}

fn usage_bar<'a>(breakdown: &Breakdown) -> Element<'a, Message> {
    const WIDTH: f32 = 816.0;
    const HEIGHT: f32 = 16.0;
    /// The bar's ends are half circles of this radius.
    const ROUND: f32 = HEIGHT / 2.0;

    let part = |width: f32, height: f32, color: Color, left: f32, right: f32| {
        container(space())
            .width(width)
            .height(height)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(color)),
                border: iced::Border {
                    radius: iced::border::Radius {
                        top_left: left,
                        bottom_left: left,
                        top_right: right,
                        bottom_right: right,
                    },
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
    };
    let groups = [
        breakdown.system,
        breakdown.apps,
        breakdown.projects,
        breakdown.caches,
    ];
    let ends = group_ends(groups, breakdown.total, WIDTH);
    let mut layers = stack![part(WIDTH, HEIGHT, theme::color(line::TRACK), ROUND, ROUND)];
    // The last group is drawn first. A group that begins inside the round end of the bar
    // is drawn from the bar's very end, so that it follows the curve; the groups before
    // it are drawn over it.
    for index in (0..groups.len()).rev() {
        let (begin, end) = (if index == 0 { 0.0 } else { ends[index - 1] }, ends[index]);
        if end - begin < 1.0 {
            continue;
        }
        let from = if begin < ROUND { 0.0 } else { begin };
        let left = if from == 0.0 { ROUND } else { 0.0 };
        // Inside the right round end, the corners stay within the curve.
        let right = (end - (WIDTH - ROUND)).clamp(0.0, ROUND);
        // Narrower than the round end: as high as the end's circle is there.
        let height = if end < ROUND {
            2.0 * (ROUND * ROUND - (ROUND - end) * (ROUND - end)).sqrt()
        } else {
            HEIGHT
        };
        layers = layers.push(
            container(row![
                space().width(from),
                part(end - from, height, group_colors()[index], left, right)
            ])
            .height(HEIGHT)
            .align_y(Vertical::Center),
        );
    }
    layers.into()
}

fn legend<'a>(breakdown: &Breakdown) -> Element<'a, Message> {
    let colors = group_colors();
    let entries = [
        ("System", breakdown.system, colors[0]),
        ("Apps", breakdown.apps, colors[1]),
        ("Projects", breakdown.projects, colors[2]),
        ("Caches", breakdown.caches, colors[3]),
        ("Free", breakdown.free, theme::color(line::TRACK)),
    ];
    // The swatch of free space has an edge: its fill is close to the card's.
    let free_edge = theme::tinted(ink::TEXT, 20);
    let mut legend = row![].spacing(23.75).align_y(Alignment::Center);
    for (name, bytes, color) in entries {
        legend = legend.push(
            row![
                container(space()).width(10).height(10).style(move |_| panel(
                    color,
                    if name == "Free" { free_edge } else { color },
                    2.5
                )),
                label(
                    format!("{name} {}", size_label(bytes)),
                    typography::SMALL.size(13.0, 19.5)
                )
                .color(theme::body())
                .nudge(-0.75),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    legend.into()
}

fn disk<'a>(model: &Model) -> Element<'a, Message> {
    let (total, free) = model.capacity;
    let summary = row![
        label(
            format!("{} used", size_label(total.saturating_sub(free))),
            typography::BODY.weight(600).size(14.0, 21.0)
        )
        .color(theme::text()),
        label(
            format!(" of {} · {} free", size_label(total), size_label(free)),
            typography::BODY.size(14.0, 21.0)
        )
        .color(theme::body()),
    ];
    let heading = row![
        label("System disk", typography::LABEL_STRONG.size(16.0, 24.0)).color(theme::text()),
        space().width(Length::Fill),
        summary,
    ]
    .align_y(Alignment::Center);
    let details: Element<'a, Message> = match &model.scan {
        Some(scan) => column![
            usage_bar(&scan.breakdown),
            space().height(12.25),
            legend(&scan.breakdown)
        ]
        .into(),
        None => column![
            usage_bar(&Breakdown {
                total,
                free,
                ..Breakdown::default()
            }),
            space().height(12.25),
            label(
                "Measuring what uses the disk…",
                typography::SMALL.size(13.0, 19.5)
            )
            .color(theme::muted()),
        ]
        .into(),
    };
    // This card's corners are rounder than those of the cards below it.
    container(column![heading, space().height(12.5), details])
        .width(Length::Fill)
        .height(122)
        .padding(Padding {
            top: 18.5,
            right: 21.0,
            bottom: 0.0,
            left: 21.0,
        })
        .style(|_| panel(theme::raised(), theme::hairline(), 16.0))
        .into()
}

fn suggestion<'a>(model: &'a Model, scan: &'a Scan) -> Option<Element<'a, Message>> {
    let idle = scan.idle_caches();
    let bytes: u64 = idle.iter().map(|cache| cache.bytes).sum();
    if bytes == 0 {
        return None;
    }
    let size = size_label(bytes);
    let mut text = column![
        label(
            format!("Amity found {size} you can free"),
            typography::LABEL_STRONG.size(14.0, 20.0)
        )
        .color(theme::text()),
        label(
            format!(
                "Build caches and node_modules folders older than {} days in projects you haven't opened.",
                usage::IDLE_DAYS
            ),
            typography::SMALL.size(13.0, 19.0)
        )
        .color(theme::body()),
    ];
    if model.reviewing {
        for cache in &idle {
            text = text.push(
                label(
                    format!(
                        "{}  ·  {}",
                        usage::tilde(&cache.path, &model.home),
                        size_label(cache.bytes)
                    ),
                    typography::CODE.size(12.0, 18.0),
                )
                .color(theme::muted()),
            );
        }
    }
    let card = accent_card(
        row![
            emblem(30.0),
            space().width(16.6),
            text,
            space().width(Length::Fill),
            super::outlined("Review", 36.0).on_press(Message::Review),
            space().width(14),
            button(format!("Free {size}"), ButtonKind::Primary, ButtonSize::Default)
                .on_press(Message::FreeIdleCaches),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 15.0,
        right: 19.0,
        bottom: 15.0,
        left: 20.0,
    })
    .align_y(Vertical::Center);
    Some(if model.reviewing {
        card.into()
    } else {
        card.height(70).into()
    })
}

fn folder_row<'a>(folder: &'a Folder, index: usize) -> Element<'a, Message> {
    let clean_up = super::outlined("Clean up", 32.0).on_press(Message::CleanUp(index));
    let colors = group_colors();
    let (symbol, size, color) = match folder.kind {
        FolderKind::BuildCaches(_) => (Icon::Folder, 18.0, colors[3]),
        FolderKind::AppCaches(_) => (Icon::Folder, 18.0, colors[1]),
        FolderKind::Trash(_) => (Icon::Trash, 18.0, theme::accent_soft()),
        FolderKind::Downloads(_) => (Icon::ArrowDownToLine, 20.0, theme::accent_soft()),
    };
    container(
        row![
            container(icon(symbol, size, color))
                .width(20)
                .height(20)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(Vertical::Center),
            space().width(16),
            column![
                label(folder.title.clone(), typography::LABEL.size(14.0, 19.0))
                    .color(theme::text())
                    .nudge(-1.0),
                label(folder.location.clone(), typography::CODE.size(12.0, 17.0)).color(theme::muted()),
            ],
            space().width(Length::Fill),
            label(
                size_label(folder.bytes),
                typography::LABEL_STRONG.size(14.0, 20.0)
            )
            .color(theme::text()),
            space().width(16.5),
            // Half a pixel below the middle of its row, where the reference has it.
            column![space().height(1), clean_up],
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(59)
    .padding(Padding {
        left: 18.0,
        right: 19.0,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

pub fn view(model: &Model) -> Element<'_, Message> {
    let mut page = column![
        container(crate::page_title("Storage")).height(36),
        space().height(22),
        disk(model),
    ];
    if let Some(scan) = &model.scan {
        if let Some(suggestion) = suggestion(model, scan) {
            page = page.push(space().height(22)).push(suggestion);
        }
        let largest: Vec<Element<'_, Message>> = scan
            .folders
            .iter()
            .enumerate()
            .take(3)
            .map(|(index, folder)| folder_row(folder, index))
            .collect();
        if !largest.is_empty() {
            page = page
                .push(space().height(22.2))
                .push(container(section("Largest folders")).height(16))
                .push(space().height(9.8))
                .push(card(rows(largest)).width(Length::Fill));
        }
    }
    if let Some(notice) = &model.notice {
        page = page
            .push(space().height(10))
            .push(label(notice.clone(), typography::SMALL).color(theme::tinted(ink::BODY, 100)));
    }
    page.push(space().height(22))
        .push(
            card(
                container(
                    row![
                        column![
                            label("Empty Trash automatically", typography::LABEL.size(14.0, 19.6))
                                .color(theme::text()),
                            // A size smaller than other descriptions (0.92 of the title's).
                            label(
                                format!(
                                    "Deletes items that have been in Trash for {} days",
                                    model.settings.trash_days
                                ),
                                typography::SMALL.size(12.88, 18.2)
                            )
                            .color(theme::muted()),
                        ],
                        space().width(Length::Fill),
                        switch(model.settings.empty_trash_automatically)
                            .on_press(Message::EmptyTrashAutomatically),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .height(63)
                .padding(Padding {
                    left: 18.0,
                    right: 18.0,
                    ..Padding::ZERO
                })
                .align_y(Vertical::Center),
            )
            .width(Length::Fill),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{Duration, SystemTime},
    };

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("amity-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(path: PathBuf, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    /// The page as it is after measuring `home`, with changes reaching the disk.
    fn measured(home: &PathBuf) -> Model {
        let scan = usage::scan(home, SystemTime::now());
        Model {
            capacity: (scan.breakdown.total, scan.breakdown.free),
            scan: Some(scan),
            home: home.clone(),
            settings: amity_config::Storage::default(),
            reviewing: false,
            notice: None,
            live: true,
        }
    }

    #[test]
    fn freeing_deletes_only_the_caches_of_idle_projects() {
        let home = scratch("free");
        for project in ["old", "new"] {
            file(home.join("projects").join(project).join("package.json"), 10);
            file(
                home.join("projects")
                    .join(project)
                    .join("node_modules/a/index.js"),
                200_000,
            );
        }
        let then = SystemTime::now() - Duration::from_secs(45 * 86_400);
        fs::File::open(home.join("projects/old/package.json"))
            .unwrap()
            .set_modified(then)
            .unwrap();

        let mut model = measured(&home);
        let _ = model.update(Message::FreeIdleCaches);

        assert!(!home.join("projects/old/node_modules").exists());
        assert!(home.join("projects/old/package.json").exists());
        assert!(home.join("projects/new/node_modules/a/index.js").exists());
        assert!(model
            .notice
            .as_deref()
            .is_some_and(|notice| notice.starts_with("Freed ")));
        assert!(model.scan.is_none(), "the disk is measured again");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn cleaning_up_the_trash_empties_it() {
        let home = scratch("trash");
        let trash = home.join(".local/share/Trash");
        file(trash.join("files/old.txt"), 50_000);
        file(trash.join("info/old.txt.trashinfo"), 0);
        fs::write(
            trash.join("info/old.txt.trashinfo"),
            "[Trash Info]\nPath=/home/u/old.txt\nDeletionDate=2026-01-01T00:00:00\n",
        )
        .unwrap();
        file(home.join("Downloads/setup.bin"), 80_000);

        let mut model = measured(&home);
        let folders = model.scan.clone().unwrap().folders;
        // With XDG_DATA_HOME set, the trash is not in this home: leave it alone.
        let Some(row) = folders
            .iter()
            .position(|folder| matches!(&folder.kind, FolderKind::Trash(path) if path.starts_with(&home)))
        else {
            fs::remove_dir_all(home).unwrap();
            return;
        };
        let _ = model.update(Message::CleanUp(row));

        assert!(!trash.join("files/old.txt").exists());
        assert!(home.join("Downloads/setup.bin").exists());
        assert!(model
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("1 items")));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn groups_of_the_usage_bar_end_at_their_running_totals() {
        const GB: u64 = 1_000_000_000;
        // The reference's disk: the boundaries it draws at 34, 113, 372 and 480 of 816.
        let ends = group_ends([42 * GB, 96 * GB, 318 * GB, 132 * GB], 1000 * GB, 816.0);
        assert_eq!(ends, [34.0, 113.0, 372.0, 480.0]);
        // A full disk ends at the bar's end, and an empty disk draws nothing.
        assert_eq!(group_ends([GB, GB, GB, GB], 4 * GB, 816.0)[3], 816.0);
        assert_eq!(group_ends([0, 0, 0, 0], 0, 816.0), [0.0; 4]);
        // More counted than the disk holds (a measurement taken while files change).
        assert_eq!(group_ends([3 * GB, 3 * GB, 0, 0], 4 * GB, 816.0)[1], 816.0);
    }

    #[test]
    fn a_design_fixture_changes_nothing() {
        let (mut model, _) = Model::load(Some("35"));
        assert!(!model.live);
        let _ = model.update(Message::FreeIdleCaches);
        let _ = model.update(Message::CleanUp(0));
        assert!(model.scan.is_some() && model.notice.is_none());
    }
}
