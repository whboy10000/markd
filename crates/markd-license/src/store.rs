//! 安装标识（`~/.markd/install_id`）与许可状态持久化（`~/.markd/license.json`）。

use std::fs;
use std::path::{Path, PathBuf};

use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

/// 安装标识长度：16 字节随机数的十六进制串（32 位）。
pub const INSTALL_ID_LEN: usize = 32;

/// 生成新的安装标识（16 字节随机 → 32 位小写 hex）。
pub fn new_install_id() -> String {
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 16];
    let _ = rng.fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 是否是合法的安装标识（32 位十六进制）。
pub fn is_valid_install_id(s: &str) -> bool {
    s.len() == INSTALL_ID_LEN && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// 读取安装标识；文件不存在或内容损坏时生成新的并写回（0600 权限，原子写入）。
pub fn load_or_create_install_id(path: &Path) -> String {
    if let Ok(text) = fs::read_to_string(path) {
        let id = text.trim();
        if is_valid_install_id(id) {
            return id.to_string();
        }
    }
    let id = new_install_id();
    write_private(path, &id);
    id
}

/// 本地许可状态文件内容（`~/.markd/license.json`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LicenseRecord {
    #[serde(default)]
    pub install_id: String,
    /// 最近一次心跳签发的许可凭证（compact JWS）。
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub kid: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub issued_at: String,
    #[serde(default)]
    pub expires_at: String,
    /// 最近一次心跳成功时间（RFC 3339）。
    #[serde(default)]
    pub last_heartbeat_at: String,
    /// 最近一次心跳失败原因（成功时清空）。
    #[serde(default)]
    pub last_error: Option<String>,
    /// 心跳使用的服务端地址（切换服务端后旧凭证作废）。
    #[serde(default)]
    pub base_url: String,
}

/// 许可状态持久化：内存（测试）/ 0600 JSON 文件（正式运行）。
#[derive(Debug, Clone)]
pub struct LicenseStore {
    path: Option<PathBuf>,
}

impl LicenseStore {
    pub fn in_memory() -> Self {
        Self { path: None }
    }

    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    pub fn load(&self) -> Option<LicenseRecord> {
        let path = self.path.as_ref()?;
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, record: &LicenseRecord) -> bool {
        let Some(path) = self.path.as_ref() else {
            return true;
        };
        let Ok(text) = serde_json::to_string_pretty(record) else {
            return false;
        };
        write_private(path, &text);
        path.is_file()
    }

    pub fn clear(&self) {
        if let Some(path) = self.path.as_ref() {
            let _ = fs::remove_file(path);
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// 原子写入并收紧权限（Unix 0600）。
pub(crate) fn write_private(path: &Path, text: &str) {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, text.as_bytes()).is_err() {
        let _ = fs::write(path, text.as_bytes());
        restrict_permissions(path);
        return;
    }
    restrict_permissions(&tmp);
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        let _ = fs::write(path, text.as_bytes());
        restrict_permissions(path);
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "markd-license-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn install_id_is_created_persisted_and_validated() {
        let dir = temp_dir("install");
        let path = dir.join("install_id");
        assert!(!path.exists());
        let id = load_or_create_install_id(&path);
        assert!(is_valid_install_id(&id));
        assert_eq!(load_or_create_install_id(&path), id, "应读回同一个 id");

        // 损坏内容会重新生成
        fs::write(&path, "corrupted").unwrap();
        let fresh = load_or_create_install_id(&path);
        assert!(is_valid_install_id(&fresh));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        assert!(!is_valid_install_id("short"));
        assert!(!is_valid_install_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_round_trip_and_clear() {
        let dir = temp_dir("store");
        let store = LicenseStore::new(dir.join("license.json"));
        assert!(store.load().is_none());
        let record = LicenseRecord {
            install_id: "a".repeat(32),
            token: "h.p.s".into(),
            kid: "k1".into(),
            tier: "community".into(),
            expires_at: "2027-01-01T00:00:00Z".into(),
            ..Default::default()
        };
        assert!(store.save(&record));
        assert_eq!(store.load().unwrap(), record);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.path().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        store.clear();
        assert!(store.load().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_store_never_touches_disk() {
        let store = LicenseStore::in_memory();
        assert!(store.save(&LicenseRecord::default()));
        assert!(store.load().is_none());
        store.clear();
    }
}
