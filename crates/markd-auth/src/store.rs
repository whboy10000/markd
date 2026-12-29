//! 登录态与「记住账号和密码」的持久化。
//!
//! - 正式运行（`AccountStore::secure` / `RememberStore::secure`）：macOS 走**系统钥匙串**
//!   （`/usr/bin/security` 的通用密码项，服务名 `com.markd.editor.credentials`，
//!   条目对当前用户加密保存）；旧版明文 `~/.markd/account.json` / `remember.json`
//!   首次读到时会自动迁移进钥匙串并删掉明文文件。
//! - 其它平台（以及显式 `new(path)` 的测试）：退化为 0600 权限的原子写入 JSON 文件。
//! - `in_memory()` 是纯内存存储（单元测试 / 测试 harness 用，不碰用户主目录与钥匙串）。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dto::{TokenDto, UserDto};

/// 钥匙串里的通用密码服务名（同一服务的条目按 account 区分）。
#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.markd.editor.credentials";
/// 登录态（用户资料 + 令牌对）在钥匙串 / 文件里的条目名。
const KEYCHAIN_ACCOUNT_SESSION: &str = "account-session";
/// 「记住账号和密码」在钥匙串里的条目名。
const KEYCHAIN_ACCOUNT_REMEMBER: &str = "remembered-login";

/// 本地保存的登录态：用户资料 + 令牌对 + 登录时用的后端地址。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredAccount {
    pub user: UserDto,
    pub tokens: TokenDto,
    /// 登录时使用的后端地址；地址变了旧 token 不再通用。
    #[serde(default)]
    pub base_url: String,
}

/// 记住的登录凭据：上次登录成功的账号（用户名 / 邮箱 / 手机号）+ 密码。
///
/// 登录成功且勾选「记住账号和密码」时保存；退出登录、登录态过期都不会清掉它，
/// 下次打开登录弹窗自动回填，用于快速登录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RememberedLogin {
    /// 登录时填写的账号（用户名 / 邮箱 / 手机号）。
    #[serde(default)]
    pub identifier: String,
    /// 登录时填写的密码。
    #[serde(default)]
    pub password: String,
}

// ===========================================================================
// 存储后端：内存 / 0600 文件 / macOS 钥匙串
// ===========================================================================

#[derive(Debug, Clone)]
enum Backend {
    /// 纯内存（测试用）。
    Memory,
    /// 0600 权限的原子写入 JSON 文件（非 macOS 平台或显式指定路径的测试）。
    File(PathBuf),
    /// macOS 系统钥匙串：`account` 是条目名，`legacy_file` 是旧版明文文件路径（用于一次性迁移）。
    /// 非 macOS 平台 `secure()` 不会构造它（退化为 0600 文件），仅为让 `remember_store` 的匹配保持一致。
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Keychain {
        account: String,
        legacy_file: Option<PathBuf>,
    },
}

impl Backend {
    fn read_text(&self) -> Option<String> {
        match self {
            Backend::Memory => None,
            Backend::File(path) => std::fs::read_to_string(path).ok(),
            Backend::Keychain { account, legacy_file } => {
                if let Some(text) = keychain::get(account) {
                    return Some(text);
                }
                // 旧版明文文件迁移：读到后写进钥匙串并删掉明文文件（写入失败则保留原文件）。
                let path = legacy_file.as_ref()?;
                let text = std::fs::read_to_string(path).ok()?;
                if keychain::set(account, &text).is_ok() {
                    let _ = std::fs::remove_file(path);
                }
                Some(text)
            }
        }
    }

    fn write_text(&self, text: &str) -> Result<(), String> {
        match self {
            Backend::Memory => Ok(()),
            Backend::File(path) => write_secure(path, text.as_bytes()),
            Backend::Keychain { account, .. } => keychain::set(account, text),
        }
    }

    fn delete(&self) {
        match self {
            Backend::Memory => {}
            Backend::File(path) => {
                let _ = std::fs::remove_file(path);
            }
            Backend::Keychain { account, .. } => keychain::delete(account),
        }
    }
}

/// 原子写入 JSON 文件：临时文件 + 0600 权限 + rename（写到一半崩溃不会写坏原文件）。
fn write_secure(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建账号目录失败：{e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("写入账号文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 令牌 / 密码等同于凭据：只允许当前用户读写（失败不致命，例如某些挂载盘不支持改权限）。
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("保存账号文件失败：{e}"))?;
    Ok(())
}

/// 系统钥匙串读写（macOS 用 `/usr/bin/security`；其它平台是空实现，不会走到这里）。
mod keychain {
    #[cfg(target_os = "macos")]
    pub fn set(account: &str, secret: &str) -> Result<(), String> {
        use std::process::Command;
        // -U：条目已存在则更新；-A：允许本机应用免弹窗读取（未签名的开发构建重建后
        // 应用标识会变，不加 -A 每次重启都会弹钥匙串授权框）。
        let out = Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-A",
                "-a",
                account,
                "-s",
                super::KEYCHAIN_SERVICE,
                "-w",
                secret,
            ])
            .output()
            .map_err(|e| format!("调用系统钥匙串失败：{e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!("写入系统钥匙串失败：{}", err.trim()))
        }
    }

    #[cfg(target_os = "macos")]
    pub fn get(account: &str) -> Option<String> {
        use std::process::Command;
        let out = Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-a",
                account,
                "-s",
                super::KEYCHAIN_SERVICE,
                "-w",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let text = text.trim_end_matches(['\r', '\n']);
        // `security -w` 对含换行/非打印字符的密码输出十六进制串（pretty JSON 就是这种），
        // 纯 ASCII 的才原样输出——这里按需解码回原文。
        Some(decode_security_output(text))
    }

    #[cfg(target_os = "macos")]
    pub fn delete(account: &str) {
        use std::process::Command;
        let _ = Command::new("/usr/bin/security")
            .args([
                "delete-generic-password",
                "-a",
                account,
                "-s",
                super::KEYCHAIN_SERVICE,
            ])
            .output();
    }

    #[cfg(not(target_os = "macos"))]
    pub fn set(_account: &str, _secret: &str) -> Result<(), String> {
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    pub fn get(_account: &str) -> Option<String> {
        None
    }
    #[cfg(not(target_os = "macos"))]
    pub fn delete(_account: &str) {}

    /// `security find-generic-password -w` 的输出解码：若整体是合法的偶数长度十六进制串
    /// （例如内含换行的 pretty JSON），还原为 UTF-8 原文；否则原样返回。
    #[cfg(target_os = "macos")]
    fn decode_security_output(text: &str) -> String {
        if text.len() >= 2
            && text.len() % 2 == 0
            && text.bytes().all(|b| b.is_ascii_hexdigit())
        {
            let bytes: Vec<u8> = (0..text.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
                .collect();
            if bytes.len() == text.len() / 2 {
                if let Ok(decoded) = String::from_utf8(bytes) {
                    return decoded;
                }
            }
        }
        text.to_string()
    }
}

// ===========================================================================
// 登录态存取器
// ===========================================================================

/// 登录态文件 / 钥匙串存取器。
#[derive(Debug, Clone)]
pub struct AccountStore {
    backend: Backend,
}

impl Default for AccountStore {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl AccountStore {
    /// 存到指定文件（父目录不存在时保存时自动创建）。
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            backend: Backend::File(path.into()),
        }
    }

    /// 正式启动用：macOS 存进系统钥匙串（`path` 作为旧版明文文件的迁移来源），
    /// 其它平台退化为 0600 权限文件。
    pub fn secure(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        #[cfg(target_os = "macos")]
        {
            Self {
                backend: Backend::Keychain {
                    account: KEYCHAIN_ACCOUNT_SESSION.to_string(),
                    legacy_file: Some(path),
                },
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::new(path)
        }
    }

    /// 不落盘的纯内存存储（测试用）。
    pub fn in_memory() -> Self {
        Self {
            backend: Backend::Memory,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.backend {
            Backend::File(p) => Some(p.as_path()),
            _ => None,
        }
    }

    /// 与这个登录态存取器配套的「记住账号和密码」存取器：跟登录态同介质
    /// （钥匙串条目 `remembered-login` / 同目录 `remember.json` / 内存）。
    pub fn remember_store(&self) -> RememberStore {
        match &self.backend {
            Backend::Memory => RememberStore {
                backend: Backend::Memory,
            },
            Backend::File(p) => RememberStore {
                backend: Backend::File(p.with_file_name("remember.json")),
            },
            Backend::Keychain { legacy_file, .. } => RememberStore {
                backend: Backend::Keychain {
                    account: KEYCHAIN_ACCOUNT_REMEMBER.to_string(),
                    legacy_file: legacy_file.as_ref().map(|p| p.with_file_name("remember.json")),
                },
            },
        }
    }

    /// 读取登录态：不存在或内容损坏时返回 `None`（损坏的数据顺手清掉）。
    pub fn load(&self) -> Option<StoredAccount> {
        let text = self.backend.read_text()?;
        match serde_json::from_str::<StoredAccount>(&text) {
            Ok(account) if !account.tokens.access_token.is_empty() => Some(account),
            _ => {
                // 损坏数据清掉，避免每次启动都读到坏内容。
                match &self.backend {
                    Backend::Memory => {}
                    Backend::File(path) => {
                        let _ = std::fs::remove_file(path);
                    }
                    Backend::Keychain { .. } => self.backend.delete(),
                }
                None
            }
        }
    }

    /// 保存登录态；纯内存存储直接返回 `Ok`。
    pub fn save(&self, account: &StoredAccount) -> Result<(), String> {
        let text = serde_json::to_string_pretty(account).map_err(|e| e.to_string())?;
        self.backend.write_text(&text)
    }

    /// 清除登录态（不存在也算成功）。
    pub fn clear(&self) {
        self.backend.delete();
    }
}

// ===========================================================================
// 「记住账号和密码」存取器
// ===========================================================================

/// 「记住账号和密码」文件 / 钥匙串存取器。
#[derive(Debug, Clone)]
pub struct RememberStore {
    backend: Backend,
}

impl Default for RememberStore {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl RememberStore {
    /// 存到指定文件（0600 权限；测试或非 macOS 平台用）。
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            backend: Backend::File(path.into()),
        }
    }

    /// 正式启动用：macOS 存进系统钥匙串（`path` 是旧版明文 `remember.json` 的迁移来源）。
    pub fn secure(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        #[cfg(target_os = "macos")]
        {
            Self {
                backend: Backend::Keychain {
                    account: KEYCHAIN_ACCOUNT_REMEMBER.to_string(),
                    legacy_file: Some(path),
                },
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::new(path)
        }
    }

    /// 不落盘的纯内存存储（测试用）。
    pub fn in_memory() -> Self {
        Self {
            backend: Backend::Memory,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.backend {
            Backend::File(p) => Some(p.as_path()),
            _ => None,
        }
    }

    /// 读取记住的凭据；不存在 / 损坏 / 账号为空时返回 `None`。
    pub fn load(&self) -> Option<RememberedLogin> {
        let text = self.backend.read_text()?;
        match serde_json::from_str::<RememberedLogin>(&text) {
            Ok(login) if !login.identifier.trim().is_empty() => Some(login),
            _ => None,
        }
    }

    /// 保存记住的凭据；纯内存存储直接返回 `Ok`。
    pub fn save(&self, login: &RememberedLogin) -> Result<(), String> {
        let text = serde_json::to_string_pretty(login).map_err(|e| e.to_string())?;
        self.backend.write_text(&text)
    }

    /// 清除记住的凭据（用户取消勾选「记住账号和密码」时调用）。
    pub fn clear(&self) {
        self.backend.delete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> StoredAccount {
        StoredAccount {
            user: UserDto {
                id: 7,
                username: "alice".into(),
                email: Some("alice@example.com".into()),
                status: "active".into(),
                ..Default::default()
            },
            tokens: TokenDto {
                token_type: "Bearer".into(),
                access_token: "acc".into(),
                access_expires_at: "2099-01-01T00:00:00Z".into(),
                expires_in: 900,
                refresh_token: "ref".into(),
                refresh_expires_at: "2099-02-01T00:00:00Z".into(),
            },
            base_url: "http://127.0.0.1:8080".into(),
        }
    }

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "markd-auth-test-{}-{}-{}",
            std::process::id(),
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("account.json")
    }

    #[test]
    fn in_memory_store_never_touches_disk() {
        let store = AccountStore::in_memory();
        assert!(store.save(&sample()).is_ok());
        assert!(store.load().is_none());
        assert!(store.path().is_none());
        store.clear();
    }

    #[test]
    fn save_load_clear_roundtrip() {
        let path = temp_path("roundtrip");
        let store = AccountStore::new(&path);
        assert!(store.load().is_none());
        store.save(&sample()).unwrap();
        assert!(path.is_file());
        assert_eq!(store.load().unwrap(), sample());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "账号文件应只允许当前用户读写");
        }
        store.clear();
        assert!(!path.exists());
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_file_is_removed_and_returns_none() {
        let path = temp_path("corrupt");
        std::fs::write(&path, "not json at all").unwrap();
        let store = AccountStore::new(&path);
        assert!(store.load().is_none());
        assert!(!path.exists(), "损坏的账号文件应被清理");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn remembered_login_save_load_clear_roundtrip() {
        let path = temp_path("remember");
        let store = RememberStore::new(&path);
        assert!(store.load().is_none());
        let login = RememberedLogin {
            identifier: "alice".into(),
            password: "Test@1234".into(),
        };
        store.save(&login).unwrap();
        assert_eq!(store.load().unwrap(), login);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "记住的凭据文件应只允许当前用户读写");
        }
        store.clear();
        assert!(!path.exists());
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn remembered_login_with_empty_identifier_is_ignored() {
        let path = temp_path("remember-empty");
        let store = RememberStore::new(&path);
        store
            .save(&RememberedLogin {
                identifier: "  ".into(),
                password: "x".into(),
            })
            .unwrap();
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn remember_store_follows_account_store_backend() {
        // 文件介质：配套的 remember 存取器落在同目录 remember.json。
        let path = temp_path("colocated");
        let account = AccountStore::new(&path);
        let remember = account.remember_store();
        assert_eq!(remember.path(), Some(path.with_file_name("remember.json").as_path()));
        // 内存介质：配套的 remember 也是内存版（不落盘）。
        let mem = AccountStore::in_memory();
        let mem_remember = mem.remember_store();
        assert!(mem_remember.path().is_none());
        mem_remember
            .save(&RememberedLogin {
                identifier: "alice".into(),
                password: "p".into(),
            })
            .unwrap();
        assert!(mem_remember.load().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// macOS：钥匙串后端真实读写（使用独立临时条目名，测完删除，不影响正式条目）。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keychain_backend_roundtrip() {
        let acct = format!(
            "markd-auth-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let store = AccountStore {
            backend: Backend::Keychain {
                account: acct.clone(),
                legacy_file: None,
            },
        };
        assert!(store.load().is_none(), "初始不应有旧条目");
        store.save(&sample()).unwrap();
        assert_eq!(store.load().unwrap(), sample(), "应从钥匙串读回同样的登录态");
        store.clear();
        assert!(store.load().is_none(), "清除后钥匙串条目应被删除");

        // 旧明文文件迁移：读到文件后写进钥匙串并删掉明文。
        let legacy = temp_path("migrate");
        std::fs::write(&legacy, serde_json::to_string_pretty(&sample()).unwrap()).unwrap();
        let migrated = AccountStore {
            backend: Backend::Keychain {
                account: acct.clone(),
                legacy_file: Some(legacy.clone()),
            },
        };
        assert_eq!(migrated.load().unwrap(), sample());
        assert!(!legacy.exists(), "迁移后应删掉明文文件");
        migrated.clear();
        assert!(migrated.load().is_none());
        let _ = std::fs::remove_dir_all(legacy.parent().unwrap());
    }

    #[test]
    fn empty_access_token_is_rejected() {
        let path = temp_path("empty-token");
        let store = AccountStore::new(&path);
        let mut acc = sample();
        acc.tokens.access_token.clear();
        store.save(&acc).unwrap();
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
