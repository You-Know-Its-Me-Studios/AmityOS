//! Installing an application (design screenshot 22): what Flatpak says of it before it is
//! installed (its name, summary, version, download size and the permissions it asks for),
//! what its remote's AppStream data says (its publisher, whether the publisher is verified,
//! its icon), and the commands that install it with the permissions the user left on.
//! Flatpak is run as a separate program.

use std::path::{Path, PathBuf};

/// A permission an application asks for, as the dialog lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub kind: AskKind,
    pub title: &'static str,
    pub detail: String,
    /// Whether it is given: on unless the user turns it off.
    pub on: bool,
}

/// The kinds of permission the dialog lists, each with how it is taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskKind {
    /// Folders, as Flatpak names them (`xdg-documents`, `~/projects:ro`).
    Files(Vec<String>),
    Network,
    Sound,
    Devices,
    OtherWindows,
}

impl AskKind {
    /// The `flatpak override` options that take the permission back.
    pub fn overrides(&self) -> Vec<String> {
        match self {
            AskKind::Files(folders) => folders
                .iter()
                .map(|folder| format!("--nofilesystem={}", folder.split(':').next().unwrap_or(folder)))
                .collect(),
            AskKind::Network => vec!["--unshare=network".to_owned()],
            AskKind::Sound => vec!["--nosocket=pulseaudio".to_owned()],
            AskKind::Devices => vec!["--nodevice=all".to_owned()],
            AskKind::OtherWindows => vec!["--nosocket=x11".to_owned(), "--nosocket=fallback-x11".to_owned()],
        }
    }
}

/// What the dialog shows of an application.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    /// The remote it comes from, or the `.flatpakref` file.
    pub remote: Option<String>,
    /// Whether the remote is the system's (the image's Flathub is): the application is then
    /// installed for all users, which polkit lets an administrator do.
    pub system: bool,
    pub file: Option<PathBuf>,
    pub name: String,
    pub summary: String,
    /// Where it comes from, as the user reads it ("Flathub").
    pub source: String,
    pub publisher: Option<String>,
    pub verified: bool,
    pub size: Option<String>,
    pub version: Option<String>,
    pub icon: Option<PathBuf>,
    pub asks: Vec<Ask>,
}

/// The fields of `flatpak remote-info` ("Version: 3.2.0"), and its first line, "Name -
/// Summary".
pub fn parse_remote_info(text: &str) -> (Option<(String, String)>, Vec<(String, String)>) {
    let mut heading = None;
    let mut fields = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match trimmed.split_once(": ") {
            Some((key, value)) if !key.contains(' ') || key == "Installed" => {
                fields.push((key.trim().to_owned(), value.trim().to_owned()));
            }
            _ if heading.is_none() && fields.is_empty() => {
                heading = Some(match trimmed.split_once(" - ") {
                    Some((name, summary)) => (name.trim().to_owned(), summary.trim().to_owned()),
                    None => (trimmed.to_owned(), String::new()),
                });
            }
            _ => {}
        }
    }
    (heading, fields)
}

/// The words for a folder Flatpak names.
fn folder_words(folder: &str) -> String {
    let (name, mode) = match folder.split_once(':') {
        Some((name, mode)) => (name, Some(mode)),
        None => (folder, None),
    };
    let words = match name {
        "host" => "All files on the computer".to_owned(),
        "host-os" => "The system's files".to_owned(),
        "host-etc" => "The system's settings".to_owned(),
        "home" => "Your home folder".to_owned(),
        _ if name.starts_with("xdg-") => {
            let rest = &name[4..];
            let (base, under) = match rest.split_once('/') {
                Some((base, under)) => (base, Some(under)),
                None => (rest, None),
            };
            let base = match base {
                "documents" => "Documents",
                "download" => "Downloads",
                "music" => "Music",
                "pictures" => "Pictures",
                "videos" => "Videos",
                "desktop" => "Desktop",
                "templates" => "Templates",
                "public-share" => "Public",
                "config" => "settings",
                "data" => "data",
                "cache" => "cache",
                other => other,
            };
            match under {
                Some(under) => format!("{base}/{under}"),
                None => base.to_owned(),
            }
        }
        other => other.to_owned(),
    };
    match mode {
        Some("ro") => format!("{words} (read only)"),
        Some("create") => format!("{words} (made if missing)"),
        _ => words,
    }
}

/// The permissions in an application's metadata (its `[Context]` group), as the dialog
/// lists them. Folders of the application's own settings and data are not listed.
pub fn asks_of(metadata: &str) -> Vec<Ask> {
    let mut in_context = false;
    let mut shared = Vec::new();
    let mut sockets = Vec::new();
    let mut devices = Vec::new();
    let mut folders = Vec::new();
    for line in metadata.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_context = line == "[Context]";
            continue;
        }
        if !in_context {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let list: Vec<String> = value
            .split(';')
            .map(str::trim)
            .filter(|item| !item.is_empty() && !item.starts_with('!'))
            .map(str::to_owned)
            .collect();
        match key.trim() {
            "shared" => shared = list,
            "sockets" => sockets = list,
            "devices" => devices = list,
            "filesystems" => folders = list,
            _ => {}
        }
    }
    let own = |folder: &String| {
        let name = folder.split(':').next().unwrap_or(folder);
        ["xdg-config/", "xdg-data/", "xdg-cache/"]
            .iter()
            .any(|own| name.starts_with(own))
            || name == "xdg-run"
    };
    let folders: Vec<String> = folders.into_iter().filter(|folder| !own(folder)).collect();
    let mut asks = Vec::new();
    if !folders.is_empty() {
        let detail = folders
            .iter()
            .map(|folder| folder_words(folder))
            .collect::<Vec<_>>()
            .join(", ");
        asks.push(Ask {
            kind: AskKind::Files(folders),
            title: "Files and folders",
            detail,
            on: true,
        });
    }
    if shared.iter().any(|item| item == "network") {
        asks.push(Ask {
            kind: AskKind::Network,
            title: "Network",
            detail: "The internet and the local network".to_owned(),
            on: true,
        });
    }
    if sockets.iter().any(|item| item == "pulseaudio") {
        asks.push(Ask {
            kind: AskKind::Sound,
            title: "Sound and microphone",
            detail: "Plays sound and can record from the microphone".to_owned(),
            on: true,
        });
    }
    if devices.iter().any(|item| item == "all") {
        asks.push(Ask {
            kind: AskKind::Devices,
            title: "Camera and other devices",
            detail: "Cameras, game controllers and other devices".to_owned(),
            on: true,
        });
    }
    if sockets.iter().any(|item| item == "x11") {
        asks.push(Ask {
            kind: AskKind::OtherWindows,
            title: "Other windows",
            detail: "Can see and type into other windows that use X11".to_owned(),
            on: true,
        });
    }
    asks
}

/// What a `.flatpakref` file names: the application's id, its title and the address of
/// its remote.
pub fn parse_flatpakref(text: &str) -> Option<(String, Option<String>, Option<String>)> {
    let mut in_group = false;
    let (mut name, mut title, mut url) = (None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Flatpak Ref]";
            continue;
        }
        if !in_group {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Name" => name = Some(value.trim().to_owned()),
                "Title" => title = Some(value.trim().to_owned()),
                "Url" => url = Some(value.trim().to_owned()),
                _ => {}
            }
        }
    }
    let name = name.filter(|name| valid_id(name))?;
    Some((name, title, url))
}

/// Whether `id` can be an application's id: reverse-DNS, letters, digits, `_` and `-`.
pub fn valid_id(id: &str) -> bool {
    id.len() <= 255
        && id.split('.').count() >= 3
        && id.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// The text of the element `tag` directly in `xml`, with XML's escapes undone.
fn element(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{tag}>"))? + start;
    Some(unescape(xml[start..end].trim()))
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// What an AppStream catalogue says of application `id`: its publisher and whether the
/// remote verified it.
pub fn appstream_facts(xml: &str, id: &str) -> Option<(Option<String>, bool)> {
    let marker = format!("<id>{id}</id>");
    let at = xml.find(&marker)?;
    let start = xml[..at].rfind("<component")?;
    let end = xml[at..].find("</component>").map(|end| at + end)?;
    let component = &xml[start..end];
    let publisher = element(component, "developer_name").or_else(|| {
        // Newer catalogues: <developer id="…"><name>…</name></developer>.
        let developer = component.find("<developer")?;
        element(&component[developer..], "name")
    });
    let verified = component.contains("<value key=\"flathub::verification::verified\">true</value>");
    Some((publisher, verified))
}

/// The folders of a remote's AppStream data, for the user's and the system's
/// installations, newest first.
pub fn appstream_dirs(home: &Path, remote: &str, arch: &str) -> Vec<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    vec![
        data.join("flatpak/appstream")
            .join(remote)
            .join(arch)
            .join("active"),
        PathBuf::from("/var/lib/flatpak/appstream")
            .join(remote)
            .join(arch)
            .join("active"),
    ]
}

/// The machine's architecture as Flatpak names it.
pub fn flatpak_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        other => other,
    }
}

/// Flatpak's command line that installs the offer: in the installation its remote is in.
pub fn install_command(offer: &Offer) -> Vec<String> {
    let mut command = vec![
        "install".to_owned(),
        if offer.system { "--system" } else { "--user" }.to_owned(),
        "--noninteractive".to_owned(),
        "-y".to_owned(),
    ];
    match (&offer.file, &offer.remote) {
        (Some(file), _) => {
            command.push("--from".to_owned());
            command.push(file.display().to_string());
        }
        (None, Some(remote)) => {
            command.push(remote.clone());
            command.push(offer.id.clone());
        }
        (None, None) => command.push(offer.id.clone()),
    }
    command
}

/// The `flatpak override` command lines for the permissions the user turned off.
pub fn override_commands(offer: &Offer) -> Vec<Vec<String>> {
    offer
        .asks
        .iter()
        .filter(|ask| !ask.on)
        .flat_map(|ask| ask.kind.overrides())
        .map(|option| {
            vec![
                "override".to_owned(),
                "--user".to_owned(),
                option,
                offer.id.clone(),
            ]
        })
        .collect()
}

/// A title of a permission prompt split around the folder at its end, so that the folder
/// can stand out: "Terminal wants to access ", "~/Documents".
pub fn split_place(title: &str) -> (String, Option<String>) {
    match title.rsplit_once(' ') {
        Some((before, last)) if last.starts_with('~') || last.starts_with('/') => {
            (format!("{before} "), Some(last.to_owned()))
        }
        _ => (title.to_owned(), None),
    }
}

/// Runs `flatpak` with `arguments`: what it printed, or what it said went wrong.
fn flatpak(arguments: &[String]) -> Result<String, String> {
    let output = std::process::Command::new("flatpak")
        .args(arguments)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "Flatpak is not installed".to_owned(),
            _ => error.to_string(),
        })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        let said = said
            .trim()
            .trim_start_matches("error: ")
            .trim_start_matches("Error: ");
        Err(if said.is_empty() {
            "Flatpak could not do it".to_owned()
        } else {
            said.to_owned()
        })
    }
}

fn words(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|word| (*word).to_owned()).collect()
}

/// A remote: its name, title, address and whether it is the system's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    pub title: String,
    pub url: String,
    pub system: bool,
}

/// The remotes of `flatpak remotes --columns=name,title,url,options`.
pub fn parse_remotes(text: &str) -> Vec<Remote> {
    text.lines()
        .filter_map(|line| {
            let mut columns = line.split(char::from(9));
            let name = columns.next()?.trim().to_owned();
            let title = columns.next().unwrap_or("").trim().to_owned();
            let url = columns.next().unwrap_or("").trim().to_owned();
            let options = columns.next().unwrap_or("");
            let system = !options.split(',').any(|option| option.trim() == "user");
            (!name.is_empty()).then_some(Remote {
                name,
                title,
                url,
                system,
            })
        })
        .collect()
}

/// The user's and the system's remotes.
fn remotes() -> Vec<Remote> {
    flatpak(&words(&["remotes", "--columns=name,title,url,options"]))
        .map(|text| parse_remotes(&text))
        .unwrap_or_default()
}

/// The option that names a remote's installation.
fn installation(remote: &Remote) -> &'static str {
    if remote.system {
        "--system"
    } else {
        "--user"
    }
}

/// What the dialog shows of `what`: a `.flatpakref` file, `remote/id` or an application's
/// id (looked for in the remotes).
pub fn read(what: &str, home: &Path) -> Result<Offer, String> {
    let remotes = remotes();
    let mut offer = Offer::default();
    let path = Path::new(what);
    if path.is_absolute() && path.is_file() {
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        let (id, title, url) = parse_flatpakref(&text).ok_or("the file does not name an application")?;
        offer.id = id;
        offer.name = title.unwrap_or_else(|| offer.id.clone());
        offer.file = Some(path.to_path_buf());
        // Its remote is known when one of the remotes has its address.
        offer.remote = url.and_then(|url| {
            remotes
                .iter()
                .find(|remote| remote.url.trim_end_matches('/') == url.trim_end_matches('/'))
                .map(|remote| remote.name.clone())
        });
    } else {
        let (remote, id) = match what.split_once('/') {
            Some((remote, id)) => (Some(remote.to_owned()), id.to_owned()),
            None => (None, what.to_owned()),
        };
        if !valid_id(&id) {
            return Err(format!("{id} is not the name of an application"));
        }
        offer.id = id;
        offer.name = offer.id.clone();
        offer.remote = remote.or_else(|| {
            remotes
                .iter()
                .find(|remote| {
                    flatpak(&words(&[
                        "remote-info",
                        installation(remote),
                        &remote.name,
                        &offer.id,
                    ]))
                    .is_ok()
                })
                .map(|remote| remote.name.clone())
        });
        if offer.remote.is_none() {
            return Err(format!("No remote offers {}", offer.id));
        }
    }
    if let Some(remote) = offer.remote.clone() {
        let known = remotes.iter().find(|known| known.name == remote).cloned();
        let place = known.as_ref().map_or("--user", installation);
        offer.system = known.as_ref().is_some_and(|known| known.system) && offer.file.is_none();
        let info = flatpak(&words(&["remote-info", place, &remote, &offer.id]))?;
        let (heading, fields) = parse_remote_info(&info);
        if let Some((name, summary)) = heading {
            offer.name = name;
            offer.summary = summary;
        }
        let field = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        offer.version = field("Version");
        offer.size = field("Download");
        let metadata = flatpak(&words(&[
            "remote-info",
            place,
            "--show-metadata",
            &remote,
            &offer.id,
        ]))?;
        offer.asks = asks_of(&metadata);
        offer.source = known
            .as_ref()
            .map(|known| {
                if known.title.is_empty() {
                    known.name.clone()
                } else {
                    known.title.clone()
                }
            })
            .unwrap_or_else(|| remote.clone());
        for folder in appstream_dirs(home, &remote, flatpak_arch()) {
            let xml = std::fs::read_to_string(folder.join("appstream.xml"))
                .ok()
                .or_else(|| {
                    let output = std::process::Command::new("gzip")
                        .arg("-dc")
                        .arg(folder.join("appstream.xml.gz"))
                        .output()
                        .ok()?;
                    output
                        .status
                        .success()
                        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
                });
            if let Some((publisher, verified)) =
                xml.as_deref().and_then(|xml| appstream_facts(xml, &offer.id))
            {
                offer.publisher = publisher;
                offer.verified = verified;
            }
            offer.icon = ["128x128", "64x64"]
                .iter()
                .map(|size| folder.join("icons").join(size).join(format!("{}.png", offer.id)))
                .find(|icon| icon.is_file());
            if offer.publisher.is_some() || offer.icon.is_some() {
                break;
            }
        }
    } else {
        offer.source = "a file".to_owned();
    }
    Ok(offer)
}

/// Installs the offer for the user, then takes back what the user turned off.
pub fn install(offer: &Offer) -> Result<(), String> {
    flatpak(&install_command(offer))?;
    for command in override_commands(offer) {
        flatpak(&command)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "\nMosaic - Tile and pattern designer\n\n        ID: org.standin.Mosaic\n       Ref: app/org.standin.Mosaic/x86_64/stable\n      Arch: x86_64\n    Branch: stable\n   Version: 3.2.0\n   License: MIT\n  Download: 96.4 MB\n Installed: 240.1 MB\n   Runtime: org.freedesktop.Platform/x86_64/24.08\n";

    #[test]
    fn remote_info_gives_the_name_summary_version_and_size() {
        let (heading, fields) = parse_remote_info(INFO);
        assert_eq!(
            heading,
            Some(("Mosaic".to_owned(), "Tile and pattern designer".to_owned()))
        );
        let field = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!(field("Version"), Some("3.2.0"));
        assert_eq!(field("Download"), Some("96.4 MB"));
        assert_eq!(field("Installed"), Some("240.1 MB"));
    }

    #[test]
    fn the_metadata_lists_what_the_application_asks_for() {
        let metadata = "[Application]\nname=org.standin.Mosaic\n\n[Context]\nshared=network;ipc;\nsockets=x11;wayland;pulseaudio;\ndevices=dri;\nfilesystems=xdg-documents;~/projects:ro;xdg-config/mosaic;!home;\n";
        let asks = asks_of(metadata);
        let titles: Vec<&str> = asks.iter().map(|ask| ask.title).collect();
        assert_eq!(
            titles,
            [
                "Files and folders",
                "Network",
                "Sound and microphone",
                "Other windows"
            ]
        );
        assert_eq!(asks[0].detail, "Documents, ~/projects (read only)");
        assert_eq!(
            asks[0].kind,
            AskKind::Files(vec!["xdg-documents".into(), "~/projects:ro".into()])
        );
        assert!(asks.iter().all(|ask| ask.on));
        assert!(asks_of("[Context]\nsockets=wayland;\n").is_empty());
    }

    #[test]
    fn what_is_turned_off_is_taken_back_with_overrides() {
        let mut offer = Offer {
            id: "org.standin.Mosaic".into(),
            remote: Some("flathub".into()),
            asks: asks_of(
                "[Context]\nshared=network;\nsockets=pulseaudio;\nfilesystems=xdg-documents;~/projects:ro;\n",
            ),
            ..Offer::default()
        };
        assert!(override_commands(&offer).is_empty());
        offer.asks[0].on = false;
        offer.asks[2].on = false;
        assert_eq!(
            override_commands(&offer),
            [
                [
                    "override",
                    "--user",
                    "--nofilesystem=xdg-documents",
                    "org.standin.Mosaic"
                ],
                [
                    "override",
                    "--user",
                    "--nofilesystem=~/projects",
                    "org.standin.Mosaic"
                ],
                [
                    "override",
                    "--user",
                    "--nosocket=pulseaudio",
                    "org.standin.Mosaic"
                ],
            ]
        );
        assert_eq!(
            install_command(&offer),
            [
                "install",
                "--user",
                "--noninteractive",
                "-y",
                "flathub",
                "org.standin.Mosaic"
            ]
        );
    }

    #[test]
    fn remotes_say_their_installation() {
        let text = "flathub\tFlathub\thttps://dl.flathub.org/repo/\tsystem\nlocal\tMine\tfile:///srv/repo\tuser,no-gpg-verify\n";
        let remotes = parse_remotes(text);
        assert_eq!(remotes.len(), 2);
        assert!(remotes[0].system && remotes[0].title == "Flathub");
        assert!(!remotes[1].system && remotes[1].url == "file:///srv/repo");
        let offer = Offer {
            id: "org.standin.Mosaic".into(),
            remote: Some("flathub".into()),
            system: true,
            ..Offer::default()
        };
        assert_eq!(install_command(&offer)[1], "--system");
    }

    #[test]
    fn a_flatpakref_names_the_application() {
        let reference = "[Flatpak Ref]\nName=org.standin.Mosaic\nBranch=stable\nTitle=Mosaic\nUrl=https://dl.example.org/repo/\n";
        assert_eq!(
            parse_flatpakref(reference),
            Some((
                "org.standin.Mosaic".into(),
                Some("Mosaic".into()),
                Some("https://dl.example.org/repo/".into())
            ))
        );
        assert_eq!(parse_flatpakref("[Flatpak Ref]\nName=../../etc\n"), None);
        assert!(!valid_id("org.example"));
        assert!(valid_id("org.example.App_2"));
    }

    #[test]
    fn appstream_gives_the_publisher_and_verification() {
        let xml = "<components><component type=\"desktop-application\"><id>org.other.App</id><developer_name>Other</developer_name></component>\
            <component type=\"desktop-application\"><id>org.standin.Mosaic</id><name>Mosaic</name><developer_name>Stand-in Works &amp; Co</developer_name>\
            <custom><value key=\"flathub::verification::verified\">true</value></custom></component></components>";
        assert_eq!(
            appstream_facts(xml, "org.standin.Mosaic"),
            Some((Some("Stand-in Works & Co".into()), true))
        );
        assert_eq!(
            appstream_facts(xml, "org.other.App"),
            Some((Some("Other".into()), false))
        );
        assert_eq!(appstream_facts(xml, "org.missing.App"), None);
    }

    #[test]
    fn a_prompt_title_stands_its_folder_apart() {
        assert_eq!(
            split_place("Terminal wants to access ~/Documents"),
            (
                "Terminal wants to access ".to_owned(),
                Some("~/Documents".to_owned())
            )
        );
        assert_eq!(
            split_place("Turn on the microphone?"),
            ("Turn on the microphone?".to_owned(), None)
        );
    }
}
