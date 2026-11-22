//! Conversations with Amity, kept on the computer: one JSON file each in the user's state
//! folder (`$AMITY_STATE_DIR/chats`, else `$XDG_STATE_HOME/amity/chats`, else
//! `~/.local/state/amity/chats`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Who said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    You,
    Amity,
}

/// One message of a conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub from: Speaker,
    pub text: String,
    /// Seconds since 1970.
    pub time: i64,
    /// Who answered: "stand-in" or "cloud".
    #[serde(default)]
    pub source: Option<String>,
    /// Amity could not be asked: the text says why.
    #[serde(default)]
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    /// The workspace (project) it is about, by name; none for Personal.
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    pub created: i64,
    pub updated: i64,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub messages: Vec<Entry>,
}

/// The folder the conversations are kept in.
pub fn folder() -> Option<PathBuf> {
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    from("AMITY_STATE_DIR")
        .or_else(|| from("XDG_STATE_HOME").map(|folder| folder.join("amity")))
        .or_else(|| from("HOME").map(|home| home.join(".local/state/amity")))
        .map(|folder| folder.join("chats"))
}

/// Every conversation that can be read, the most recent first.
pub fn load_all() -> Vec<Conversation> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    load_from(&folder)
}

pub fn load_from(folder: &Path) -> Vec<Conversation> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut conversations: Vec<Conversation> = entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|entry| serde_json::from_str(&std::fs::read_to_string(entry.path()).ok()?).ok())
        .collect();
    conversations.sort_by(|a: &Conversation, b| b.updated.cmp(&a.updated).then_with(|| b.id.cmp(&a.id)));
    conversations
}

/// Keeps a conversation, in one step.
pub fn save(conversation: &Conversation) -> std::io::Result<()> {
    let Some(folder) = folder() else {
        return Ok(());
    };
    save_in(&folder, conversation)
}

pub fn save_in(folder: &Path, conversation: &Conversation) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join(format!("{}.json", safe_id(&conversation.id)));
    let temporary = path.with_extension("json.tmp");
    std::fs::write(
        &temporary,
        serde_json::to_string_pretty(conversation).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&temporary, &path)
}

/// An id is a file name: letters, digits and hyphens only.
fn safe_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect()
}

/// A new conversation's id: when it began, and a little of the clock below the second.
pub fn new_id(now: chrono::DateTime<chrono::Local>) -> String {
    format!("{}-{:06}", now.timestamp(), now.timestamp_subsec_micros())
}

/// A conversation's title: its first words, at most 48 characters.
pub fn title_of(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("New conversation");
    if line.chars().count() <= 48 {
        return line.to_owned();
    }
    let mut title: String = line.chars().take(47).collect::<String>().trim_end().to_owned();
    title.push('…');
    title
}

/// The group a conversation is listed in, by when it was last used.
pub fn group(updated: i64, now: chrono::DateTime<chrono::Local>) -> &'static str {
    let when = chrono::DateTime::from_timestamp(updated, 0)
        .map(|time| time.with_timezone(&chrono::Local))
        .unwrap_or(now);
    let days = (now.date_naive() - when.date_naive()).num_days();
    match days {
        ..=0 => "Today",
        1 => "Yesterday",
        2..=6 => "This week",
        _ => "Earlier",
    }
}

/// When a conversation was last used, as the list says it: "2 min ago", "1h", "Wed", "Nov 3".
pub fn when(updated: i64, now: chrono::DateTime<chrono::Local>) -> String {
    let when = chrono::DateTime::from_timestamp(updated, 0)
        .map(|time| time.with_timezone(&chrono::Local))
        .unwrap_or(now);
    let seconds = (now - when).num_seconds().max(0);
    let days = (now.date_naive() - when.date_naive()).num_days();
    match (days, seconds) {
        (0, ..=59) => "now".to_owned(),
        (0, ..=3599) => format!("{} min ago", seconds / 60),
        (0, _) => format!("{}h", seconds / 3600),
        (1..=6, _) => when.format("%a").to_string(),
        _ => when.format("%b %-d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn conversations_are_kept_and_read_back_newest_first() {
        let folder = std::env::temp_dir().join(format!("amity-chat-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let make = |id: &str, updated: i64| Conversation {
            id: id.into(),
            title: format!("t{id}"),
            workspace: None,
            folder: None,
            created: 1,
            updated,
            tools: vec![],
            messages: vec![Entry {
                from: Speaker::You,
                text: "hi".into(),
                time: 1,
                source: None,
                failed: false,
            }],
        };
        save_in(&folder, &make("1-1", 10)).unwrap();
        save_in(&folder, &make("2-2", 30)).unwrap();
        save_in(&folder, &make("../evil", 20)).unwrap();
        std::fs::write(folder.join("broken.json"), "{").unwrap();
        let read = load_from(&folder);
        assert_eq!(
            read.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            ["2-2", "../evil", "1-1"]
        );
        // The id that tried to leave the folder was kept inside it.
        assert!(folder.join("evil.json").is_file());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn titles_groups_and_times() {
        assert_eq!(
            title_of("\n  Plan the zones screen\nmore"),
            "Plan the zones screen"
        );
        assert_eq!(title_of(&"word ".repeat(20)).chars().count(), 48);
        let now = chrono::Local.with_ymd_and_hms(2026, 11, 20, 23, 0, 0).unwrap();
        let at = |d: u32, h: u32, m: u32| {
            chrono::Local
                .with_ymd_and_hms(2026, 11, d, h, m, 0)
                .unwrap()
                .timestamp()
        };
        assert_eq!(group(at(20, 22, 58), now), "Today");
        assert_eq!(when(at(20, 22, 58), now), "2 min ago");
        assert_eq!(when(at(20, 20, 0), now), "3h");
        assert_eq!(group(at(19, 9, 0), now), "Yesterday");
        assert_eq!(group(at(17, 9, 0), now), "This week");
        assert_eq!(when(at(17, 9, 0), now), "Tue");
        assert_eq!(group(at(2, 9, 0), now), "Earlier");
        assert_eq!(when(at(2, 9, 0), now), "Nov 2");
    }
}
