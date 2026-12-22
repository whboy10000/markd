//! FTP 目录项与远程路径工具。

use std::collections::HashMap;

/// 目录项类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Link,
}

/// 一条远程目录项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FtpEntry {
    pub name: String,
    pub kind: EntryKind,
    pub size: Option<u64>,
    /// 修改时间文本（已格式化为界面可读的 `YYYY-MM-DD HH:MM`，或服务器原样日期）。
    pub modified: Option<String>,
}

impl FtpEntry {
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Dir
    }

    pub fn is_file(&self) -> bool {
        self.kind == EntryKind::File
    }
}

/// 归一化远程路径：始终以 `/` 开头，折叠重复斜杠并处理 `.` / `..`。
pub fn normalize_remote(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let path = path.replace('\\', "/");
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// 拼接远程目录与文件名。
pub fn join_remote(dir: &str, name: &str) -> String {
    let dir = normalize_remote(dir);
    let name = name.trim_matches('/');
    if dir == "/" {
        format!("/{name}")
    } else if name.is_empty() {
        dir
    } else {
        format!("{dir}/{name}")
    }
}

/// 远程路径的上一级；根目录的上一级仍是根目录。
pub fn parent_remote(path: &str) -> String {
    let norm = normalize_remote(path);
    if norm == "/" {
        return "/".to_string();
    }
    match norm.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => norm[..i].to_string(),
    }
}

/// 解析 MLSD 输出（RFC 3659）：`type=dir;size=0;modify=20261222103000; name`。
pub fn parse_mlsd(text: &str) -> Vec<FtpEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let mut facts: HashMap<String, String> = HashMap::new();
        let mut rest = line;
        loop {
            let Some(idx) = rest.find(';') else {
                break;
            };
            let fact = &rest[..idx];
            rest = &rest[idx + 1..];
            if let Some((k, v)) = fact.split_once('=') {
                facts.insert(k.to_ascii_lowercase(), v.to_string());
            }
        }
        let name = rest.trim_start().to_string();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let kind = match facts.get("type").map(|s| s.to_ascii_lowercase()) {
            Some(t) if t == "dir" => EntryKind::Dir,
            Some(t) if t == "cdir" || t == "pdir" => continue,
            Some(t) if t == "os.unix=slink" || t == "slink" => EntryKind::Link,
            _ => EntryKind::File,
        };
        let size = facts.get("size").and_then(|s| s.parse::<u64>().ok());
        let modified = facts.get("modify").and_then(|s| format_mlsd_time(s));
        out.push(FtpEntry {
            name,
            kind,
            size,
            modified,
        });
    }
    sort_entries(&mut out);
    out
}

fn format_mlsd_time(s: &str) -> Option<String> {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 12 {
        Some(format!(
            "{}-{}-{} {}:{}",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8],
            &digits[8..10],
            &digits[10..12]
        ))
    } else if digits.len() >= 8 {
        Some(format!(
            "{}-{}-{}",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8]
        ))
    } else {
        None
    }
}

/// 解析传统 LIST 输出（Unix `ls -l` 风格与 Windows/IIS DOS 风格）。
pub fn parse_list(text: &str) -> Vec<FtpEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            continue;
        }
        if let Some(entry) = parse_unix_list_line(line) {
            out.push(entry);
        } else if let Some(entry) = parse_dos_list_line(line) {
            out.push(entry);
        }
    }
    sort_entries(&mut out);
    out
}

fn parse_unix_list_line(line: &str) -> Option<FtpEntry> {
    let perms = line.split_whitespace().next()?;
    if perms.len() < 10 {
        return None;
    }
    let kind = match perms.as_bytes()[0] {
        b'd' => EntryKind::Dir,
        b'l' => EntryKind::Link,
        b'-' => EntryKind::File,
        _ => return None,
    };
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 9 {
        return None;
    }
    let mut name = tokens[8..].join(" ");
    if kind == EntryKind::Link {
        if let Some((n, _)) = name.split_once(" -> ") {
            name = n.to_string();
        }
    }
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let size = tokens[4].parse::<u64>().ok();
    let modified = Some(format!("{} {} {}", tokens[5], tokens[6], tokens[7]));
    Some(FtpEntry {
        name,
        kind,
        size,
        modified,
    })
}

fn parse_dos_list_line(line: &str) -> Option<FtpEntry> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 4 {
        return None;
    }
    // 08-20-26  03:12PM       <DIR>          folder name
    let date = tokens[0];
    let time = tokens[1];
    if !date.contains('-') || !(time.contains(':') || time.contains(':')) {
        return None;
    }
    let (kind, size) = if tokens[2].eq_ignore_ascii_case("<DIR>") {
        (EntryKind::Dir, None)
    } else {
        (EntryKind::File, tokens[2].parse::<u64>().ok())
    };
    let name = tokens[3..].join(" ");
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some(FtpEntry {
        name,
        kind,
        size,
        modified: Some(format!("{date} {time}")),
    })
}

fn sort_entries(entries: &mut [FtpEntry]) {
    entries.sort_by(|a, b| {
        let a_dir = a.kind == EntryKind::Dir;
        let b_dir = b.kind == EntryKind::Dir;
        b_dir
            .cmp(&a_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_path_helpers() {
        assert_eq!(normalize_remote(""), "/");
        assert_eq!(normalize_remote("/a//b/../c/"), "/a/c");
        assert_eq!(join_remote("/", "a.md"), "/a.md");
        assert_eq!(join_remote("/docs/", "a.md"), "/docs/a.md");
        assert_eq!(parent_remote("/a/b/c.md"), "/a/b");
        assert_eq!(parent_remote("/a"), "/");
        assert_eq!(parent_remote("/"), "/");
    }

    #[test]
    fn parses_mlsd_entries() {
        let text = "type=dir;modify=20261222103000; size=4096; docs\r\n\
                    type=file;size=1234;modify=20261222090000; read me.txt\r\n\
                    type=cdir; .\r\n\
                    type=pdir; ..\r\n";
        let entries = parse_mlsd(text);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir());
        assert_eq!(entries[0].name, "docs");
        assert_eq!(entries[0].modified.as_deref(), Some("2026-12-22 10:30"));
        assert_eq!(entries[1].name, "read me.txt");
        assert_eq!(entries[1].size, Some(1234));
    }

    #[test]
    fn parses_unix_and_dos_list() {
        let unix = "drwxr-xr-x 2 root root 4096 Dec 22 10:30 docs\n\
                    -rw-r--r-- 1 root root 1234 Dec 22 09:00 hello world.txt\n\
                    lrwxrwxrwx 1 root root 5 Dec 22 09:00 link -> target\n";
        let entries = parse_list(unix);
        assert_eq!(entries.len(), 3);
        assert!(entries[0].is_dir());
        assert_eq!(entries[1].name, "hello world.txt");
        assert_eq!(entries[1].size, Some(1234));
        assert_eq!(entries[2].kind, EntryKind::Link);
        assert_eq!(entries[2].name, "link");

        let dos = "12-22-26  10:30AM       <DIR>          My Folder\n\
                   12-22-26  09:00AM             1234 readme.md\n";
        let entries = parse_list(dos);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].is_dir());
        assert_eq!(entries[0].name, "My Folder");
        assert_eq!(entries[1].name, "readme.md");
        assert_eq!(entries[1].size, Some(1234));
    }
}
