//! 登录态与「记住账号和密码」的持久化。
//!
//! - 正式运行（`AccountStore::secure` / `RememberStore::secure`）：macOS 走**本机加密文件**
//!   （ChaCha20-Poly1305，密钥由本机硬件 UUID 派生，文件为 `~/.markd/account.enc` /
//!   `~/.markd/remember.enc`，0600 权限）——不访问系统钥匙串，所以每次启动都不会弹
//!   「输入钥匙串密码」的授权框；换机器无法解密，应用重编译也不失效。
//!   旧版明文 `account.json` / `remember.json` 首次读到时会自动加密迁移并删掉明文文件。
//! - 其它平台（以及显式 `new(path)` 的测试）：退化为 0600 权限的原子写入 JSON 文件。
//! - `in_memory()` 是纯内存存储（单元测试 / 测试 harness 用，不碰用户主目录）。
//!
//! 注：早期版本曾把凭据写进 macOS 钥匙串（`com.markd.editor.credentials`）；但通过
//! `/usr/bin/security` 写入的条目分区列表只有 `apple-tool:`，未签名的开发构建每次访问都会
//! 弹钥匙串密码框，因此改为本机加密文件方案。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dto::{TokenDto, UserDto};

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
// 存储后端：内存 / 0600 文件 / 本机加密文件
// ===========================================================================

#[derive(Debug, Clone)]
enum Backend {
    /// 纯内存（测试用）。
    Memory,
    /// 0600 权限的原子写入 JSON 文件（非 macOS 平台或显式指定路径的测试）。
    File(PathBuf),
    /// 本机密钥加密的文件（macOS 正式启动用）；`legacy_file` 是旧版明文文件路径（一次性迁移）。
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Encrypted {
        path: PathBuf,
        legacy_file: Option<PathBuf>,
    },
}

impl Backend {
    fn read_text(&self) -> Option<String> {
        match self {
            Backend::Memory => None,
            Backend::File(path) => std::fs::read_to_string(path).ok(),
            Backend::Encrypted { path, legacy_file } => {
                if let Ok(bytes) = std::fs::read(path) {
                    // 解密失败（文件损坏 / 换了机器）按「没有保存的凭据」处理，不删文件。
                    return crypto::decrypt(&bytes);
                }
                // 旧版明文文件迁移：读到后加密写入并从磁盘删掉明文。
                let legacy = legacy_file.as_ref()?;
                let text = std::fs::read_to_string(legacy).ok()?;
                if crypto::encrypt(text.as_bytes())
                    .and_then(|enc| write_secure(path, &enc))
                    .is_ok()
                {
                    let _ = std::fs::remove_file(legacy);
                }
                Some(text)
            }
        }
    }

    fn write_text(&self, text: &str) -> Result<(), String> {
        match self {
            Backend::Memory => Ok(()),
            Backend::File(path) => write_secure(path, text.as_bytes()),
            Backend::Encrypted { path, .. } => {
                let enc = crypto::encrypt(text.as_bytes())?;
                write_secure(path, &enc)
            }
        }
    }

    fn delete(&self) {
        match self {
            Backend::Memory => {}
            Backend::File(path) => {
                let _ = std::fs::remove_file(path);
            }
            Backend::Encrypted { path, legacy_file } => {
                let _ = std::fs::remove_file(path);
                if let Some(legacy) = legacy_file {
                    let _ = std::fs::remove_file(legacy);
                }
            }
        }
    }
}

/// 原子写入文件：临时文件 + 0600 权限 + rename（写到一半崩溃不会写坏原文件）。
fn write_secure(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建账号目录失败：{e}"))?;
    }
    let tmp = path.with_extension("tmp");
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

/// 本机加密：ChaCha20-Poly1305，密钥 = SHA-256(固定盐 || 本机硬件 UUID)。
/// 只用于 macOS 正式启动；其它平台是空实现（不会构造 `Encrypted` 后端）。
mod crypto {
    #[cfg(target_os = "macos")]
    use base64::Engine as _;
    #[cfg(target_os = "macos")]
    use base64::engine::general_purpose::STANDARD as B64;
    #[cfg(target_os = "macos")]
    use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
    #[cfg(target_os = "macos")]
    use ring::rand::{SecureRandom, SystemRandom};
    #[cfg(target_os = "macos")]
    use serde::{Deserialize, Serialize};
    #[cfg(target_os = "macos")]
    use std::sync::OnceLock;

    /// 加密文件格式版本与认证附加数据。
    #[cfg(target_os = "macos")]
    const FORMAT_VERSION: u8 = 1;
    #[cfg(target_os = "macos")]
    const AAD: &[u8] = b"markd.credentials.v1";
    #[cfg(target_os = "macos")]
    const KEY_SALT: &[u8] = b"markd.local.credential.key.v1:";

    #[cfg(target_os = "macos")]
    #[derive(Serialize, Deserialize)]
    struct Envelope {
        v: u8,
        alg: String,
        nonce: String,
        data: String,
    }

    /// 读取本机硬件 UUID（`ioreg` 的 `IOPlatformUUID`），结果在进程内缓存。
    #[cfg(target_os = "macos")]
    fn machine_id() -> Result<String, String> {
        static MACHINE_ID: OnceLock<Result<String, String>> = OnceLock::new();
        MACHINE_ID
            .get_or_init(|| {
                let out = std::process::Command::new("/usr/sbin/ioreg")
                    .args(["-rd1", "-c", "IOPlatformExpertDevice"])
                    .output()
                    .map_err(|e| format!("读取本机硬件标识失败：{e}"))?;
                let text = String::from_utf8_lossy(&out.stdout);
                let uuid = text
                    .lines()
                    .find_map(|line| {
                        let (_, rest) = line.split_once("\"IOPlatformUUID\"")?;
                        let (_, value) = rest.split_once('=')?;
                        Some(value.trim().trim_matches('"').to_string())
                    })
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "未找到本机硬件标识 IOPlatformUUID".to_string())?;
                Ok(uuid)
            })
            .clone()
    }

    #[cfg(target_os = "macos")]
    fn derive_key() -> Result<[u8; 32], String> {
        let uuid = machine_id()?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        ctx.update(KEY_SALT);
        ctx.update(uuid.as_bytes());
        let digest = ctx.finish();
        let mut key = [0u8; 32];
        key.copy_from_slice(digest.as_ref());
        Ok(key)
    }

    #[cfg(target_os = "macos")]
    fn sealing_key() -> Result<LessSafeKey, String> {
        let key = derive_key()?;
        let unbound = UnboundKey::new(&CHACHA20_POLY1305, &key)
            .map_err(|_| "初始化本地加密密钥失败".to_string())?;
        Ok(LessSafeKey::new(unbound))
    }

    #[cfg(target_os = "macos")]
    pub fn encrypt(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let key = sealing_key()?;
        let mut nonce_bytes = [0u8; 12];
        SystemRandom::new()
            .fill(&mut nonce_bytes)
            .map_err(|_| "生成随机数失败".to_string())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut in_out = plaintext.to_vec();
        key.seal_in_place_append_tag(nonce, Aad::from(AAD), &mut in_out)
            .map_err(|_| "本地加密失败".to_string())?;
        let env = Envelope {
            v: FORMAT_VERSION,
            alg: "chacha20-poly1305".to_string(),
            nonce: B64.encode(nonce_bytes),
            data: B64.encode(&in_out),
        };
        serde_json::to_vec(&env).map_err(|e| format!("序列化加密凭据失败：{e}"))
    }

    #[cfg(target_os = "macos")]
    pub fn decrypt(bytes: &[u8]) -> Option<String> {
        let env: Envelope = serde_json::from_slice(bytes).ok()?;
        if env.v != FORMAT_VERSION || env.alg != "chacha20-poly1305" {
            return None;
        }
        let nonce_vec = B64.decode(env.nonce).ok()?;
        let nonce_bytes: [u8; 12] = nonce_vec.try_into().ok()?;
        let mut in_out = B64.decode(env.data).ok()?;
        let key = sealing_key().ok()?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let plain = key.open_in_place(nonce, Aad::from(AAD), &mut in_out).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }

    #[cfg(not(target_os = "macos"))]
    pub fn encrypt(_plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Err("当前平台未启用本机加密凭据存储".to_string())
    }

    #[cfg(not(target_os = "macos"))]
    pub fn decrypt(_bytes: &[u8]) -> Option<String> {
        None
    }
}

// ===========================================================================
// 登录态存取器
// ===========================================================================

/// 登录态文件 / 加密文件存取器。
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

    /// 正式启动用：macOS 存进本机密钥加密文件（`path` 是旧版明文文件的迁移来源），
    /// 不访问系统钥匙串、不弹密码框；其它平台退化为 0600 权限文件。
    pub fn secure(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        #[cfg(target_os = "macos")]
        {
            Self {
                backend: Backend::Encrypted {
                    path: path.with_extension("enc"),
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
    /// （同目录 `remember.enc` / `remember.json` / 内存）。
    pub fn remember_store(&self) -> RememberStore {
        match &self.backend {
            Backend::Memory => RememberStore {
                backend: Backend::Memory,
            },
            Backend::File(p) => RememberStore {
                backend: Backend::File(p.with_file_name("remember.json")),
            },
            Backend::Encrypted { path, legacy_file } => RememberStore {
                backend: Backend::Encrypted {
                    path: path.with_file_name("remember.enc"),
                    legacy_file: legacy_file
                        .as_ref()
                        .map(|p| p.with_file_name("remember.json")),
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
                if !matches!(self.backend, Backend::Memory) {
                    self.backend.delete();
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

/// 「记住账号和密码」文件 / 加密文件存取器。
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

    /// 正式启动用：macOS 存进本机密钥加密文件（`path` 是旧版明文 `remember.json` 的迁移来源）。
    pub fn secure(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        #[cfg(target_os = "macos")]
        {
            Self {
                backend: Backend::Encrypted {
                    path: path.with_extension("enc"),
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
        assert_eq!(
            remember.path(),
            Some(path.with_file_name("remember.json").as_path())
        );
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

    /// macOS：正式启动用的本机加密文件——不写明文、不访问钥匙串，旧明文文件自动迁移。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_encrypted_store_roundtrips_without_plaintext() {
        let plain_path = temp_path("encrypted");
        let enc_path = plain_path.with_extension("enc");
        let store = AccountStore::secure(&plain_path);
        assert!(store.load().is_none());
        store.save(&sample()).unwrap();
        assert!(enc_path.is_file(), "应写入加密文件 account.enc");
        assert!(!plain_path.exists(), "不应再写明文 account.json");
        // 磁盘内容里不能出现明文 token / 用户名。
        let raw = std::fs::read_to_string(&enc_path).unwrap();
        assert!(
            !raw.contains("alice@example.com") && !raw.contains("127.0.0.1:8080"),
            "加密文件不应包含明文: {raw}"
        );
        assert!(raw.contains("chacha20-poly1305"));
        // 权限 0600。
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&enc_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "加密凭据文件应只允许当前用户读写");
        }
        // 重新构造 store（模拟下次启动）仍能解密出原内容。
        let store2 = AccountStore::secure(&plain_path);
        assert_eq!(store2.load().unwrap(), sample());
        // 配套的 remember 存取器落在同目录 remember.enc，同样加密。
        let remember = store2.remember_store();
        let login = RememberedLogin {
            identifier: "alice".into(),
            password: "Test@1234".into(),
        };
        remember.save(&login).unwrap();
        let remember_enc = plain_path.with_file_name("remember.enc");
        assert!(remember_enc.is_file());
        let raw = std::fs::read_to_string(&remember_enc).unwrap();
        assert!(!raw.contains("Test@1234"), "remember.enc 不应包含明文密码");
        assert_eq!(remember.load().unwrap(), login);
        // 清除后文件删除。
        remember.clear();
        assert!(!remember_enc.exists());
        assert!(remember.load().is_none());
        store2.clear();
        assert!(!enc_path.exists());
        assert!(store2.load().is_none());
        let _ = std::fs::remove_dir_all(plain_path.parent().unwrap());
    }

    /// macOS：旧明文 account.json / remember.json 首次读取时加密迁移并删掉明文。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_legacy_plaintext_files_are_migrated_and_removed() {
        let plain_path = temp_path("migrate");
        std::fs::write(
            &plain_path,
            serde_json::to_string_pretty(&sample()).unwrap(),
        )
        .unwrap();
        let store = AccountStore::secure(&plain_path);
        assert_eq!(store.load().unwrap(), sample(), "应从旧明文文件读回登录态");
        let enc_path = plain_path.with_extension("enc");
        assert!(enc_path.is_file(), "迁移后应生成加密文件");
        assert!(!plain_path.exists(), "迁移后应删掉旧明文文件");
        // 再次读取走加密文件。
        assert_eq!(AccountStore::secure(&plain_path).load().unwrap(), sample());

        // remember.json 同样迁移。
        let remember_plain = plain_path.with_file_name("remember.json");
        let login = RememberedLogin {
            identifier: "bob".into(),
            password: "Passw0rd!".into(),
        };
        std::fs::write(
            &remember_plain,
            serde_json::to_string_pretty(&login).unwrap(),
        )
        .unwrap();
        let remember = RememberStore::secure(&remember_plain);
        assert_eq!(remember.load().unwrap(), login);
        let remember_enc = remember_plain.with_extension("enc");
        assert!(remember_enc.is_file() && !remember_plain.exists());
        assert!(
            !std::fs::read_to_string(&remember_enc)
                .unwrap()
                .contains("Passw0rd!")
        );
        let _ = std::fs::remove_dir_all(plain_path.parent().unwrap());
    }

    /// macOS：加密文件被篡改 / 截断时按损坏处理（返回 None，不 panic）。
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_tampered_encrypted_file_is_rejected() {
        use base64::Engine as _;
        let plain_path = temp_path("tampered");
        let store = AccountStore::secure(&plain_path);
        store.save(&sample()).unwrap();
        let enc_path = plain_path.with_extension("enc");
        let raw = std::fs::read_to_string(&enc_path).unwrap();
        // 改掉 ciphertext 的一个字符。
        let mut env: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let data = env["data"].as_str().unwrap().to_string();
        let mut bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        env["data"] =
            serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(bytes));
        std::fs::write(&enc_path, serde_json::to_vec(&env).unwrap()).unwrap();
        assert!(store.load().is_none(), "被篡改的密文不应被接受");
        let _ = std::fs::remove_dir_all(plain_path.parent().unwrap());
    }
}
