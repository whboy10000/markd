//! `providers.json`：自定义云盘配置与加密凭证的本机持久化（设计文档 4.6 / 4.7）。
//!
//! 文件位置：`~/.markd/cloud/providers.json`；明文凭证用 `~/.markd/cloud/key.bin`
//! 的本机密钥做 AEAD 封装（`markd_core_cloud::crypto`），不写系统钥匙串。

use markd_core_cloud::crypto;
use markd_core_cloud::model::{OFFICIAL_PROVIDER_ID, ProviderConfig};
use markd_core_cloud::paths::CloudPaths;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredProvider {
    pub config: ProviderConfig,
    /// 加密后的凭证（密码 / 密钥）。
    #[serde(default)]
    pub secret: String,
    /// 是否作为备份云盘参与多服务器备份（旧版文件缺省 false，避免升级后突然向所有云盘上传）。
    #[serde(default)]
    pub backup: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProvidersFile {
    /// 配置文件版本：旧文件缺省 1；多服务器备份为 2。
    #[serde(default)]
    pub version: u32,
    /// 主云盘 id（空串 / `official` = 官方云盘）。
    #[serde(default)]
    pub active: String,
    /// 官方云盘是否作为备份目标（官方云盘只支持 Markdown）。
    #[serde(default)]
    pub official_backup: bool,
    #[serde(default)]
    pub providers: Vec<StoredProvider>,
}

fn key_for(paths: &CloudPaths) -> Option<[u8; crypto::KEY_LEN]> {
    crypto::load_or_create_key(&paths.key_file()).ok()
}

/// 读取 providers.json（不存在返回空）。`secret` 为解密后的明文凭证。
pub fn load(paths: &CloudPaths) -> (ProvidersFile, Vec<(ProviderConfig, String)>) {
    let file = paths.providers_file();
    let Ok(text) = std::fs::read_to_string(&file) else {
        return (ProvidersFile::default(), Vec::new());
    };
    let Ok(parsed) = serde_json::from_str::<ProvidersFile>(&text) else {
        return (ProvidersFile::default(), Vec::new());
    };
    let key = key_for(paths);
    let mut out = Vec::new();
    for sp in &parsed.providers {
        let secret = match &key {
            Some(k) if !sp.secret.is_empty() => crypto::open(k, &sp.secret)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .unwrap_or_default(),
            _ => String::new(),
        };
        out.push((sp.config.clone(), secret));
    }
    (parsed, out)
}

/// 写回 providers.json（secret 明文用本机密钥封装）。
pub fn save(
    paths: &CloudPaths,
    active: &str,
    official_backup: bool,
    providers: &[(ProviderConfig, String, bool)],
) -> std::io::Result<()> {
    let _ = paths.ensure();
    let key = key_for(paths);
    let mut stored = Vec::new();
    for (cfg, secret, backup) in providers {
        let sealed = match (&key, secret.is_empty()) {
            (Some(k), false) => crypto::seal(k, secret.as_bytes()).unwrap_or_default(),
            _ => String::new(),
        };
        stored.push(StoredProvider {
            config: cfg.clone(),
            secret: sealed,
            backup: *backup,
        });
    }
    let file = ProvidersFile {
        version: 2,
        active: active.to_string(),
        official_backup,
        providers: stored,
    };
    let text = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    let path = paths.providers_file();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    let _ = crypto::restrict_permissions(&tmp);
    std::fs::rename(&tmp, &path)?;
    let _ = crypto::restrict_permissions(&path);
    Ok(())
}

/// 本机稳定的设备 id：优先读 `~/.markd/cloud/device_id`，没有则临时生成一个
/// （不落盘；真正启动后台线程时由 `persist_device_id` 写入）。
pub fn device_id(paths: &CloudPaths) -> String {
    let file = paths.root().join("device_id");
    if let Ok(s) = std::fs::read_to_string(&file) {
        let s = s.trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    format!("md-{}", uuid::Uuid::new_v4().simple())
}

/// 把设备 id 持久化到 `~/.markd/cloud/device_id`（已存在则不覆盖）。
pub fn persist_device_id(paths: &CloudPaths, id: &str) {
    let file = paths.root().join("device_id");
    if file.is_file() {
        return;
    }
    let _ = std::fs::create_dir_all(paths.root());
    let _ = std::fs::write(&file, id);
}

/// 生成一个默认用户目录名（`u_<6 位设备短码>`），只在表单里作为默认值。
pub fn suggested_user_dir(paths: &CloudPaths) -> String {
    let d = device_id(paths);
    let short: String = d
        .chars()
        .rev()
        .take(6)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("u_{short}")
}

/// 新提供方的 id（`prov-<n>` 递增，避免与 official 冲突）。
pub fn new_provider_id(existing: &[ProviderConfig]) -> String {
    let mut n = existing.len() + 1;
    loop {
        let id = format!("prov-{n}");
        if !existing.iter().any(|c| c.id == id) && id != OFFICIAL_PROVIDER_ID {
            return id;
        }
        n += 1;
    }
}

/// 配置文件的人可读路径（设置页展示用）。
pub fn providers_path_display(paths: &CloudPaths) -> String {
    let p = paths.providers_file();
    if p.exists() {
        p.display().to_string()
    } else {
        format!("{}（尚未创建）", p.display())
    }
}

/// 仅用于测试/诊断：直接读 secret 原文（不解密）。
pub fn raw_file_len(paths: &CloudPaths) -> Option<u64> {
    let p = paths.providers_file();
    std::fs::metadata(p).ok().map(|m| m.len())
}
