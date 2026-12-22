//! FTP 连接配置的本地持久化（不含密码）。
//!
//! 记录保存在用户目录 `~/.markd/ftp_profiles.json`，与 `config.json` 同一位置，
//! 不写入工作区或项目目录。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// 一台保存过的 FTP 服务器（不保存密码，连接时由用户重新输入）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtpProfile {
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub initial_dir: String,
}

fn default_port() -> u16 {
    21
}

impl FtpProfile {
    pub fn display_name(&self) -> String {
        let user = if self.username.trim().is_empty() {
            "anonymous"
        } else {
            self.username.trim()
        };
        format!("{user}@{}:{}", self.host.trim(), self.port)
    }

    pub fn same_endpoint(&self, host: &str, port: u16, username: &str) -> bool {
        self.host.eq_ignore_ascii_case(host.trim())
            && self.port == port
            && self.username.trim() == username.trim()
    }
}

/// 配置文件路径：`~/.markd/ftp_profiles.json`。
pub fn profiles_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".markd").join("ftp_profiles.json")
}

/// 读取已保存的服务器列表；文件不存在或损坏时返回空列表。
pub fn load_profiles() -> Vec<FtpProfile> {
    load_profiles_from(&profiles_path())
}

pub fn load_profiles_from(path: &std::path::Path) -> Vec<FtpProfile> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut list: Vec<FtpProfile> = serde_json::from_str(&text).unwrap_or_default();
    list.retain(|p| !p.host.trim().is_empty());
    list
}

/// 保存服务器列表；写入前自动创建目录。
pub fn save_profiles(profiles: &[FtpProfile]) -> std::result::Result<(), String> {
    save_profiles_to(&profiles_path(), profiles)
}

pub fn save_profiles_to(
    path: &std::path::Path,
    profiles: &[FtpProfile],
) -> std::result::Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录：{e}"))?;
    }
    let text = serde_json::to_string_pretty(profiles).map_err(|e| format!("序列化失败：{e}"))?;
    std::fs::write(path, text).map_err(|e| format!("无法写入配置文件：{e}"))
}


/// 某个本地文件最初来自哪台 FTP 服务器的哪个目录。
///
/// 在工作空间里右键「上传到云服务器」时优先使用这里的服务器和目录，
/// 实现「下载 → 编辑 → 上传覆盖」的无感闭环（同样不保存密码）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtpOrigin {
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub remote_dir: String,
}

impl FtpOrigin {
    pub fn same_endpoint(&self, host: &str, port: u16, username: &str) -> bool {
        self.host.eq_ignore_ascii_case(host.trim())
            && self.port == port
            && self.username.trim() == username.trim()
    }
}

/// 下载来源记录文件：`~/.markd/ftp_origins.json`（key 为本地文件绝对路径）。
pub fn origins_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".markd").join("ftp_origins.json")
}

pub fn load_origins() -> HashMap<String, FtpOrigin> {
    load_origins_from(&origins_path())
}

pub fn load_origins_from(path: &std::path::Path) -> HashMap<String, FtpOrigin> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let map: HashMap<String, FtpOrigin> = serde_json::from_str(&text).unwrap_or_default();
    map.into_iter()
        .filter(|(_, o)| !o.host.trim().is_empty())
        .collect()
}

pub fn save_origins(origins: &HashMap<String, FtpOrigin>) -> std::result::Result<(), String> {
    save_origins_to(&origins_path(), origins)
}

pub fn save_origins_to(
    path: &std::path::Path,
    origins: &HashMap<String, FtpOrigin>,
) -> std::result::Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录：{e}"))?;
    }
    let text = serde_json::to_string_pretty(origins).map_err(|e| format!("序列化失败：{e}"))?;
    std::fs::write(path, text).map_err(|e| format!("无法写入来源记录：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "markd-ftp-profile-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("profiles.json");
        let list = vec![FtpProfile {
            host: "ftp.example.com".into(),
            port: 2121,
            username: "alice".into(),
            initial_dir: "/docs".into(),
        }];
        save_profiles_to(&path, &list).unwrap();
        assert_eq!(load_profiles_from(&path), list);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origins_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "markd-ftp-origin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("origins.json");
        let mut map = HashMap::new();
        map.insert(
            "/Users/alice/Markd/note.md".to_string(),
            FtpOrigin {
                host: "192.168.10.100".into(),
                port: 21,
                username: "root".into(),
                remote_dir: "/home/ftpuser".into(),
            },
        );
        save_origins_to(&path, &map).unwrap();
        assert_eq!(load_origins_from(&path), map);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
