//! Settings > Storage (design screenshot 35): what uses the disk, and cleaning up.

use std::path::{Path, PathBuf};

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
    /// `None` until the disk was measured, and again after cleaning up.
    scan: Option<Scan>,
    /// Size and free space, known at once.
    capacity: (u64, u64),
    home: PathBuf,
    settings: amity_config::Storage,
    /// The list of build caches that would be freed is shown.
    reviewing: bool,
    /// What the last clean-up did, or why it failed.
    notice: Option<String>,
    /// The disk is being measured.
    measuring: bool,
    /// Something is being deleted: nothing else can be started.
    cleaning: bool,
    /// Whether anything reaches the system: not in a design fixture.
    live: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Scanned(Scan),
    Review,
    FreeIdleCaches,
    CleanUp(usize),
    Cleaned(String),
    EmptyTrashAutomatically,
}

/// What a button asks to be deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Job {
    /// Build caches, if their projects are still unused when the work starts.
    IdleBuildCaches(Vec<PathBuf>),
    BuildCaches(Vec<PathBuf>),
    AppCaches(PathBuf),
    Trash(PathBuf),
}

impl Job {
    /// Deletes, and says what happened. This can take long: it runs on a worker thread.
    fn run(self, home: &Path) -> String {
        let now = std::time::SystemTime::now();
        let freed = |(freed, kept): (u64, usize)| {
            if kept == 0 {
                format!("Freed {}.", size_label(freed))
            } else {
                format!("Freed {}; {kept} folders were kept.", size_label(freed))
            }
        };
        match self {
            Job::IdleBuildCaches(paths) => {
                let (bytes, failures) = usage::delete_build_caches(&paths, home, Some(usage::IDLE_DAYS), now);
                freed((bytes, failures.len()))
            }
            Job::BuildCaches(paths) => {
                let (bytes, failures) = usage::delete_build_caches(&paths, home, None, now);
                freed((bytes, failures.len()))
            }
            Job::AppCaches(path) => match usage::empty_directory(&path) {
                Ok((bytes, 0)) => format!("Freed {}.", size_label(bytes)),
                Ok((bytes, kept)) => {
                    format!("Freed {}; {kept} items could not be deleted.", size_label(bytes))
                }
                Err(error) => format!("The application caches could not be cleaned: {error}"),
            },
            Job::Trash(path) => {
                let (count, kept) = amity_fs::trash::empty(&path);
                let items = if count == 1 { "item" } else { "items" };
                if kept == 0 {
                    format!("Deleted {count} {items} from the Trash.")
                } else {
                    format!("Deleted {count} {items} from the Trash; {kept} could not be deleted.")
                }
            }
        }
    }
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

/// The home directory, when the session names one that can be one: an absolute path
/// that is not the root of the file system.
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute() && home.parent().is_some())
}

impl Model {
    pub fn load(fixture_name: Option<&str>) -> Model {
        if fixture_name == Some("35") {
            let scan = fixture();
            return Model {
                capacity: (scan.breakdown.total, scan.breakdown.free),
                scan: Some(scan),
                home: PathBuf::from("/home/amity"),
                settings: amity_config::Storage::default(),
                reviewing: false,
                notice: None,
                measuring: false,
                cleaning: false,
                live: false,
            };
        }
        let Some(home) = home() else {
            // Nothing is measured and nothing can be deleted.
            return Model {
                scan: None,
                capacity: (0, 0),
                home: PathBuf::new(),
                settings: amity_config::Storage::default(),
                reviewing: false,
                notice: Some("The home directory is not known, so the disk cannot be measured.".to_owned()),
                measuring: false,
                cleaning: false,
                live: false,
            };
        };
        Model {
            scan: None,
            capacity: usage::capacity(&home),
            home,
            settings: amity_config::Storage::load(),
            reviewing: false,
            notice: None,
            measuring: false,
            cleaning: false,
            live: true,
        }
    }

    /// The page came into view. The disk is measured when it is first looked at, not
    /// whenever Settings starts.
    pub fn shown(&mut self) -> Task<Message> {
        if self.live && self.scan.is_none() {
            self.measure()
        } else {
            Task::none()
        }
    }

    fn measure(&mut self) -> Task<Message> {
        if self.measuring {
            return Task::none();
        }
        self.measuring = true;
        let home = self.home.clone();
        on_worker(
            move || usage::scan(&home, std::time::SystemTime::now()),
            Message::Scanned,
        )
    }

    /// What a message asks to be deleted, if anything.
    fn job(&self, message: &Message) -> Option<Job> {
        let scan = self.scan.as_ref()?;
        match message {
            Message::FreeIdleCaches => {
                let paths: Vec<PathBuf> = scan
                    .idle_caches()
                    .iter()
                    .map(|cache| cache.path.clone())
                    .collect();
                (!paths.is_empty()).then_some(Job::IdleBuildCaches(paths))
            }
            Message::CleanUp(index) => match &scan.folders.get(*index)?.kind {
                FolderKind::BuildCaches(paths) => Some(Job::BuildCaches(paths.clone())),
                FolderKind::AppCaches(path) => Some(Job::AppCaches(path.clone())),
                FolderKind::Trash(path) => Some(Job::Trash(path.clone())),
                // The user's own files are shown, never deleted from here.
                FolderKind::Downloads(_) => None,
            },
            _ => None,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Scanned(scan) => {
                self.measuring = false;
                // A worker that died delivers nothing measured.
                if scan.breakdown.total == 0 {
                    self.notice = Some("The disk could not be measured.".to_owned());
                } else {
                    self.capacity = (scan.breakdown.total, scan.breakdown.free);
                    self.scan = Some(scan);
                }
            }
            Message::Review => self.reviewing = !self.reviewing,
            Message::FreeIdleCaches | Message::CleanUp(_) => {
                if !self.live || self.cleaning {
                    return Task::none();
                }
                if let Some(job) = self.job(&message) {
                    self.cleaning = true;
                    self.reviewing = false;
                    self.notice = Some("Cleaning up…".to_owned());
                    let home = self.home.clone();
                    return on_worker(move || job.run(&home), Message::Cleaned);
                }
                if let Message::CleanUp(index) = message {
                    self.open_downloads(index);
                }
            }
            Message::Cleaned(notice) => {
                self.cleaning = false;
                self.notice = Some(if notice.is_empty() {
                    "Cleaning up did not finish.".to_owned()
                } else {
                    notice
                });
                // What is on the disk has changed.
                self.scan = None;
                return self.measure();
            }
            Message::EmptyTrashAutomatically => {
                self.settings.empty_trash_automatically = !self.settings.empty_trash_automatically;
                if self.live {
                    if let Err(error) = self.settings.save() {
                        // The switch shows what is stored, which is what the shell acts on.
                        self.settings.empty_trash_automatically = !self.settings.empty_trash_automatically;
                        self.notice = Some(format!("The setting was not saved: {error}"));
                    }
                }
            }
        }
        Task::none()
    }

    /// Shows the downloads folder of row `index` in the file manager.
    fn open_downloads(&mut self, index: usize) {
        let Some(Folder {
            kind: FolderKind::Downloads(path),
            location,
            ..
        }) = self.scan.as_ref().and_then(|scan| scan.folders.get(index))
        else {
            return;
        };
        match std::process::Command::new("xdg-open").arg(path).spawn() {
            // Waited for, so that the finished process does not stay behind.
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(error) => self.notice = Some(format!("{location} could not be opened: {error}")),
        }
    }
}

/// Runs `work` on a thread of its own and delivers what it returns.
fn on_worker<T: Default + Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: fn(T) -> Message,
) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = sender.send(work());
            });
            receiver.await.unwrap_or_default()
        },
        done,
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
                if model.measuring {
                    "Measuring what uses the disk…"
                } else {
                    "What uses the disk was not measured."
                },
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
                .on_press_maybe((!model.cleaning).then_some(Message::FreeIdleCaches)),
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

fn folder_row<'a>(folder: &'a Folder, index: usize, cleaning: bool) -> Element<'a, Message> {
    let clean_up =
        super::outlined("Clean up", 32.0).on_press_maybe((!cleaning).then_some(Message::CleanUp(index)));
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
            .map(|(index, folder)| folder_row(folder, index, model.cleaning))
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

    /// Sets the times of everything below `root`, and of `root`, 45 days back.
    fn age(root: &Path) {
        let then = SystemTime::now() - Duration::from_secs(45 * 86_400);
        if root.is_dir() {
            for entry in fs::read_dir(root).unwrap().flatten() {
                age(&entry.path());
            }
        }
        let times = fs::FileTimes::new().set_accessed(then).set_modified(then);
        fs::File::open(root).unwrap().set_times(times).unwrap();
    }

    /// The page as it is after measuring `home`, with changes reaching the disk.
    fn measured(home: &Path) -> Model {
        let scan = usage::scan_with(home, &home.join(".local/share/Trash"), SystemTime::now());
        Model {
            capacity: (scan.breakdown.total, scan.breakdown.free),
            scan: Some(scan),
            home: home.to_path_buf(),
            settings: amity_config::Storage::default(),
            reviewing: false,
            notice: None,
            measuring: false,
            cleaning: false,
            live: true,
        }
    }

    /// A home directory with two web projects, one of them left alone for 45 days.
    fn home_with_projects(name: &str) -> PathBuf {
        let home = scratch(name);
        for project in ["old", "new"] {
            let project = home.join("projects").join(project);
            file(project.join("package.json"), 10);
            file(project.join("package-lock.json"), 10);
            file(project.join("src/index.js"), 10);
            file(project.join("node_modules/a/index.js"), 200_000);
        }
        age(&home.join("projects/old"));
        home
    }

    #[test]
    fn freeing_deletes_only_the_caches_of_idle_projects() {
        let home = home_with_projects("free");
        let model = measured(&home);

        let job = model.job(&Message::FreeIdleCaches).unwrap();
        assert_eq!(
            job,
            Job::IdleBuildCaches(vec![home.join("projects/old/node_modules")])
        );
        let notice = job.run(&home);

        assert!(notice.starts_with("Freed ") && notice.ends_with('.'), "{notice}");
        assert!(!home.join("projects/old/node_modules").exists());
        assert!(home.join("projects/old/package.json").exists());
        assert!(home.join("projects/new/node_modules/a/index.js").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_project_used_after_measuring_keeps_its_cache() {
        let home = home_with_projects("stale");
        let model = measured(&home);
        let job = model.job(&Message::FreeIdleCaches).unwrap();
        // The window stays open; the user goes back to the old project.
        fs::write(home.join("projects/old/src/index.js"), "edited").unwrap();

        let notice = job.run(&home);

        assert!(notice.contains("1 folders were kept"), "{notice}");
        assert!(home.join("projects/old/node_modules/a/index.js").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn cleaning_up_empties_the_trash_and_never_deletes_downloads() {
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

        let model = measured(&home);
        let folders = &model.scan.as_ref().unwrap().folders;
        let row =
            |wanted: fn(&FolderKind) -> bool| folders.iter().position(|folder| wanted(&folder.kind)).unwrap();
        let downloads = row(|kind| matches!(kind, FolderKind::Downloads(_)));
        let trash_row = row(|kind| matches!(kind, FolderKind::Trash(_)));

        assert_eq!(model.job(&Message::CleanUp(downloads)), None);
        let notice = model.job(&Message::CleanUp(trash_row)).unwrap().run(&home);

        assert_eq!(notice, "Deleted 1 item from the Trash.");
        assert!(!trash.join("files/old.txt").exists());
        assert!(home.join("Downloads/setup.bin").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn nothing_is_started_in_a_design_fixture_or_while_cleaning() {
        let mut fixture = Model::load(Some("35"));
        assert!(!fixture.live);
        let _ = fixture.update(Message::FreeIdleCaches);
        let _ = fixture.update(Message::CleanUp(0));
        assert!(!fixture.cleaning && fixture.notice.is_none() && fixture.scan.is_some());

        let home = home_with_projects("busy");
        let mut model = measured(&home);
        model.cleaning = true;
        let _ = model.update(Message::FreeIdleCaches);
        assert!(model.notice.is_none(), "a second clean-up was started");

        // A press starts one; its result ends it and has the disk measured again.
        model.cleaning = false;
        let _ = model.update(Message::FreeIdleCaches);
        assert!(model.cleaning && model.notice.as_deref() == Some("Cleaning up…"));
        let _ = model.update(Message::Cleaned("Freed 200 KB.".to_owned()));
        assert!(!model.cleaning && model.scan.is_none() && model.measuring);
        assert_eq!(model.notice.as_deref(), Some("Freed 200 KB."));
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
}
