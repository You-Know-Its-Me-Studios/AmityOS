//! What Amity Code reads from the workspace's folder (design screenshot 03): the
//! explorer's tree, Git's branch and the lines changed since the last commit, how many
//! files Amity may read, the ports the terminal's programs listen on, and the problems
//! compilers wrote in the terminal.

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Folders the explorer and the count leave out: Git's own, and what builds write.
pub const SKIPPED: [&str; 8] = [
    ".git",
    "node_modules",
    "target",
    ".next",
    "dist",
    "build",
    "__pycache__",
    ".venv",
];

/// A row of the explorer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    /// The name shown: folders with a single folder in them are shown as one
    /// ("api/projects").
    pub name: String,
    pub depth: usize,
    pub folder: bool,
    pub open: bool,
}

/// The entries of a folder: folders first, then files, by name; hidden ones and build
/// output left out.
pub fn entries(folder: &Path) -> Vec<(PathBuf, bool)> {
    let Ok(read) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<(PathBuf, bool, String)> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let folder = entry.file_type().ok()?.is_dir();
            let skipped =
                (name.starts_with('.') && name != ".github") || (folder && SKIPPED.contains(&name.as_str()));
            (!skipped).then(|| (entry.path(), folder, name.to_lowercase()))
        })
        .collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    entries.truncate(2000);
    entries
        .into_iter()
        .map(|(path, folder, _)| (path, folder))
        .collect()
}

/// The explorer's rows: the workspace's entries, and those of the open folders under them.
pub fn rows(root: &Path, open: &HashSet<PathBuf>) -> Vec<Row> {
    let mut rows = Vec::new();
    add_rows(root, 0, open, &mut rows);
    rows
}

fn add_rows(folder: &Path, depth: usize, open: &HashSet<PathBuf>, rows: &mut Vec<Row>) {
    if depth > 24 || rows.len() > 4000 {
        return;
    }
    for (path, is_folder) in entries(folder) {
        let mut name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut shown = path.clone();
        if is_folder {
            // A folder that holds only one folder is shown with it.
            loop {
                let inside = entries(&shown);
                match inside.as_slice() {
                    [(only, true)] if inside.len() == 1 => {
                        name = format!(
                            "{name}/{}",
                            only.file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        );
                        shown = only.clone();
                    }
                    _ => break,
                }
            }
        }
        let is_open = is_folder && open.contains(&shown);
        rows.push(Row {
            path: shown.clone(),
            name,
            depth,
            folder: is_folder,
            open: is_open,
        });
        if is_open {
            add_rows(&shown, depth + 1, open, rows);
        }
    }
}

/// The folders to open so that `file` shows in the explorer.
pub fn ancestors(root: &Path, file: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let mut at = file.parent();
    while let Some(folder) = at {
        if folder == root || !folder.starts_with(root) {
            break;
        }
        folders.push(folder.to_path_buf());
        at = folder.parent();
    }
    folders
}

fn git(root: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The branch the workspace is on, when it is a Git repository.
pub fn branch(root: &Path) -> Option<String> {
    git(root, &["branch", "--show-current"])
        .map(|text| text.trim().to_owned())
        .filter(|branch| !branch.is_empty())
}

/// The lines of `file` (from 0) that are new or changed since the last commit: all of
/// them for a file Git does not know yet.
pub fn changed_lines(root: &Path, file: &Path) -> BTreeSet<usize> {
    let Some(relative) = file.strip_prefix(root).ok().and_then(Path::to_str) else {
        return BTreeSet::new();
    };
    if git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_none() {
        return BTreeSet::new();
    }
    if git(root, &["ls-files", "--error-unmatch", "--", relative]).is_none() {
        let lines = std::fs::read_to_string(file)
            .map(|text| text.lines().count())
            .unwrap_or(0);
        return if git(root, &["check-ignore", "-q", "--", relative]).is_some() {
            BTreeSet::new()
        } else {
            (0..lines).collect()
        };
    }
    parse_hunks(
        &git(
            root,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "-U0",
                "HEAD",
                "--",
                relative,
            ],
        )
        .unwrap_or_default(),
    )
}

/// The new side's lines (from 0) of a diff's hunks ("@@ -10,2 +12,3 @@").
pub fn parse_hunks(diff: &str) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    for header in diff.lines().filter(|line| line.starts_with("@@ ")) {
        let Some(new) = header.split_whitespace().find(|word| word.starts_with('+')) else {
            continue;
        };
        let mut numbers = new[1..].split(',');
        let start: usize = numbers.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let count: usize = numbers.next().and_then(|n| n.parse().ok()).unwrap_or(1);
        if start > 0 {
            lines.extend((start - 1)..(start - 1 + count));
        }
    }
    lines
}

/// How many files of the workspace there are (Git's, else those under it but build
/// output), at most 100 000.
pub fn file_count(root: &Path) -> usize {
    if let Some(listed) = git(root, &["ls-files", "--cached", "--others", "--exclude-standard"]) {
        return listed.lines().count();
    }
    let mut count = 0;
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for (path, is_folder) in entries(&folder) {
            if is_folder {
                folders.push(path);
            } else {
                count += 1;
            }
        }
        if count > 100_000 {
            break;
        }
    }
    count
}

/// The TCP ports listened on by `root_pid` or the processes under it (the terminal's
/// shell and what it started), lowest first.
pub fn ports(root_pid: u32) -> Vec<u16> {
    // The processes under the shell.
    let mut parents: Vec<(u32, u32)> = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let after = stat.rsplit_once(')').map(|(_, after)| after).unwrap_or("");
        if let Some(parent) = after.split_whitespace().nth(1).and_then(|word| word.parse().ok()) {
            parents.push((pid, parent));
        }
    }
    let mut family: HashSet<u32> = HashSet::from([root_pid]);
    loop {
        let before = family.len();
        for (pid, parent) in &parents {
            if family.contains(parent) {
                family.insert(*pid);
            }
        }
        if family.len() == before {
            break;
        }
    }
    // Their sockets.
    let mut inodes: HashSet<u64> = HashSet::new();
    for pid in &family {
        for fd in std::fs::read_dir(format!("/proc/{pid}/fd"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Ok(target) = std::fs::read_link(fd.path()) {
                if let Some(inode) = target
                    .to_str()
                    .and_then(|text| text.strip_prefix("socket:["))
                    .and_then(|text| text.trim_end_matches(']').parse().ok())
                {
                    inodes.insert(inode);
                }
            }
        }
    }
    let mut ports = BTreeSet::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        ports.extend(listening(
            &std::fs::read_to_string(table).unwrap_or_default(),
            &inodes,
        ));
    }
    ports.into_iter().collect()
}

/// The ports of a /proc/net/tcp table that are listened on (state 0A) by the sockets
/// named.
pub fn listening(table: &str, inodes: &HashSet<u64>) -> Vec<u16> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let port = u16::from_str_radix(fields.get(1)?.rsplit(':').next()?, 16).ok()?;
            let inode: u64 = fields.get(9)?.parse().ok()?;
            (fields.get(3) == Some(&"0A") && inodes.contains(&inode)).then_some(port)
        })
        .collect()
}

/// A problem a compiler wrote: the file, its line and column (from 1), and the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub error: bool,
    pub message: String,
}

/// The problems in a terminal's text: "file:line:col: error: …" (C, Go, Python's
/// linters), "file(line,col): error …" (TypeScript), and Rust's "error…" followed by
/// "--> file:line:col".
pub fn problems(lines: &[String]) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut pending: Option<(bool, String)> = None;
    for line in lines {
        let text = line.trim();
        if let Some(rest) = text
            .strip_prefix("error")
            .or_else(|| text.strip_prefix("warning"))
        {
            if rest.starts_with(':') || rest.starts_with('[') {
                let message = rest
                    .split_once(": ")
                    .map_or(rest, |(_, message)| message)
                    .to_owned();
                pending = Some((text.starts_with("error"), message));
                continue;
            }
        }
        if let Some(place) = text.strip_prefix("--> ") {
            if let (Some((error, message)), Some((file, line, column))) = (pending.take(), place_of(place)) {
                found.push(Problem {
                    file,
                    line,
                    column,
                    error,
                    message,
                });
            }
            continue;
        }
        // file(line,col): error TS…: message
        if let Some((head, tail)) = text.split_once("): ") {
            if let Some((file, numbers)) = head.rsplit_once('(') {
                let mut parts = numbers.split(',');
                if let (Some(Ok(line)), Some(Ok(column))) =
                    (parts.next().map(str::parse), parts.next().map(str::parse))
                {
                    let error = tail.starts_with("error");
                    // A compiler's line starts with the file: no spaces, no quotes.
                    let plain = !file.contains(|c: char| c.is_whitespace() || c == '\'' || c == '"');
                    if (error || tail.starts_with("warning")) && plain {
                        let message = tail
                            .split_once(": ")
                            .map_or(tail, |(_, message)| message)
                            .to_owned();
                        found.push(Problem {
                            file: file.to_owned(),
                            line,
                            column,
                            error,
                            message,
                        });
                        continue;
                    }
                }
            }
        }
        // file:line:col: error: message
        let mut pieces = text.splitn(4, ':');
        if let (Some(file), Some(line), Some(column), Some(rest)) =
            (pieces.next(), pieces.next(), pieces.next(), pieces.next())
        {
            if let (Ok(line), Ok(column)) = (line.trim().parse(), column.trim().parse()) {
                let rest = rest.trim();
                let error = rest.starts_with("error");
                if (error || rest.starts_with("warning"))
                    && !file.contains(|c: char| c.is_whitespace() || c == '\'' || c == '"')
                {
                    let message = rest
                        .split_once(": ")
                        .map_or(rest, |(_, message)| message)
                        .to_owned();
                    found.push(Problem {
                        file: file.to_owned(),
                        line,
                        column,
                        error,
                        message,
                    });
                }
            }
        }
    }
    found.dedup();
    found
}

fn place_of(text: &str) -> Option<(String, usize, usize)> {
    let mut pieces = text.trim().rsplitn(3, ':');
    let column = pieces.next()?.parse().ok()?;
    let line = pieces.next()?.parse().ok()?;
    Some((pieces.next()?.to_owned(), line, column))
}

/// A file's lines of a diff between two texts, in the unified form ("-old", "+new"),
/// with how many lines were added and removed.
pub fn diff(path: &str, before: &str, after: &str) -> (String, usize, usize) {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    // The longest common subsequence of the lines, for texts of a few thousand lines.
    let (n, m) = (old.len().min(4000), new.len().min(4000));
    let mut table = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = vec![format!("--- {path}"), format!("+++ {path}")];
    let (mut added, mut removed) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            lines.push(format!(" {}", old[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || table[i][j + 1] >= table[i + 1][j]) {
            lines.push(format!("+{}", new[j]));
            added += 1;
            j += 1;
        } else {
            lines.push(format!("-{}", old[i]));
            removed += 1;
            i += 1;
        }
    }
    (lines.join("\n"), added, removed)
}

/// A path a proposal names, inside the workspace: relative, without "..".
pub fn inside(root: &Path, path: &Path) -> Option<PathBuf> {
    let clean = path
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    (clean && !path.as_os_str().is_empty()).then(|| root.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunks_give_the_new_lines() {
        let diff =
            "diff --git a/x b/x\n@@ -9,0 +10,6 @@ fn a\n+x\n@@ -20 +26 @@\n-y\n+z\n@@ -30,2 +35,0 @@\n";
        assert_eq!(parse_hunks(diff), (9..15).chain([25]).collect());
    }

    #[test]
    fn problems_are_read_from_compilers_words() {
        let lines: Vec<String> = [
            "src/api.ts(12,5): error TS2322: Type 'string' is not assignable to type 'number'.",
            "error[E0308]: mismatched types",
            "  --> src/zones.rs:14:9",
            "main.c:3:1: warning: unused variable 'x'",
            "Compiling garden v0.1.0",
            "garden-web main \u{276f} printf 'src/api/zones.ts(3,1): error TS1: x'",
        ]
        .iter()
        .map(|line| line.to_string())
        .collect();
        let found = problems(&lines);
        assert_eq!(found.len(), 3);
        assert_eq!(
            (
                found[0].file.as_str(),
                found[0].line,
                found[0].column,
                found[0].error
            ),
            ("src/api.ts", 12, 5, true)
        );
        assert_eq!(
            (found[1].file.as_str(), found[1].line, found[1].message.as_str()),
            ("src/zones.rs", 14, "mismatched types")
        );
        assert!(!found[2].error);
    }

    #[test]
    fn listening_ports_and_paths_inside() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1\n   1: 0100007F:1F90 00000000:0000 01 00000000:00000000 00:00000000 00000000  1000        0 4243 1\n";
        assert_eq!(listening(table, &HashSet::from([4242, 4243])), vec![3000]);
        let root = Path::new("/w");
        assert_eq!(
            inside(root, Path::new("src/a.rs")),
            Some(PathBuf::from("/w/src/a.rs"))
        );
        assert_eq!(inside(root, Path::new("../etc/passwd")), None);
        assert_eq!(inside(root, Path::new("/etc/passwd")), None);
    }

    #[test]
    fn diffs_count_lines() {
        let (text, added, removed) = diff("a.ts", "one\ntwo\nthree\n", "one\n2\nthree\nfour\n");
        assert_eq!((added, removed), (2, 1));
        assert!(text.contains("-two") && text.contains("+2") && text.contains("+four"));
    }
}
