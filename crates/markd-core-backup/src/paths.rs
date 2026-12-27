//! 数据目录解析、默认配置读写与文档标识。

use crate::error::{BackupError, Result};
use crate::store::{sha256_hex, write_atomic};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 版本库保留策略配置，对应 `config.toml` 的 `[retention]` 段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionConfig {
    /// 每 N 个版本存一次锚点快照。
    pub anchor_interval: u32,
    /// delta 压缩后体积超过原文该比例时退化为全量快照。
    pub delta_size_ratio_cap: f64,
    /// 单文档版本硬上限，超出后淘汰最旧。
    pub max_versions_per_doc: u32,
    /// zstd 压缩级别。
    pub zstd_level: i32,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            anchor_interval: 10,
            delta_size_ratio_cap: 0.8,
            max_versions_per_doc: 100,
            zstd_level: 3,
        }
    }
}

/// 分层保留配置，对应 `config.toml` 的 `[tiering]` 段。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TieringConfig {
    pub enabled: bool,
    /// 最近 N 个版本全部保留。
    pub keep_recent: u32,
    /// 更早的版本每天最多保留几个。
    pub older_keep_per_day: u32,
}

impl Default for TieringConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            keep_recent: 30,
            older_keep_per_day: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BackupConfig {
    pub retention: RetentionConfig,
    pub tiering: TieringConfig,
}

impl BackupConfig {
    /// 将手写配置中的非法值拉回安全范围，避免除零、负压缩级别或清理把版本库清空。
    pub fn sanitized(mut self) -> Self {
        self.retention.anchor_interval = self.retention.anchor_interval.max(1);
        self.retention.max_versions_per_doc = self.retention.max_versions_per_doc.max(1);
        if !self.retention.delta_size_ratio_cap.is_finite()
            || self.retention.delta_size_ratio_cap <= 0.0
        {
            self.retention.delta_size_ratio_cap = RetentionConfig::default().delta_size_ratio_cap;
        }
        // zstd 接受 1..=22 的常规压缩级别，超界回落到默认 3。
        if !(1..=22).contains(&self.retention.zstd_level) {
            self.retention.zstd_level = RetentionConfig::default().zstd_level;
        }
        self.tiering.keep_recent = self.tiering.keep_recent.max(1);
        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.retention.anchor_interval == 0 {
            return Err(BackupError::InvalidConfig(
                "anchor_interval 必须大于 0".into(),
            ));
        }
        if self.retention.max_versions_per_doc == 0 {
            return Err(BackupError::InvalidConfig(
                "max_versions_per_doc 必须大于 0".into(),
            ));
        }
        if !self.retention.delta_size_ratio_cap.is_finite()
            || self.retention.delta_size_ratio_cap <= 0.0
        {
            return Err(BackupError::InvalidConfig(
                "delta_size_ratio_cap 必须为正数".into(),
            ));
        }
        if !(1..=22).contains(&self.retention.zstd_level) {
            return Err(BackupError::InvalidConfig(
                "zstd_level 必须在 1..=22 之间".into(),
            ));
        }
        Ok(())
    }
}

/// 版本库在磁盘上的固定布局。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupPaths {
    pub root: PathBuf,
    pub db_path: PathBuf,
    pub blobs_dir: PathBuf,
    pub config_path: PathBuf,
}

impl BackupPaths {
    /// 平台标准数据目录：`ProjectDirs::from("", "", "mark").data_dir()`。
    pub fn default_root() -> Result<PathBuf> {
        ProjectDirs::from("", "", "mark")
            .map(|d| d.data_dir().to_path_buf())
            .ok_or_else(|| BackupError::InvalidConfig("无法解析系统标准数据目录".into()))
    }

    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            db_path: root.join("versions.db"),
            blobs_dir: root.join("blobs"),
            config_path: root.join("config.toml"),
            root,
        }
    }

    pub fn default_location() -> Result<Self> {
        Ok(Self::from_root(Self::default_root()?))
    }

    /// 首次运行自动创建目录与默认 `config.toml`。
    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(&self.blobs_dir)?;
        if !self.config_path.exists() {
            let cfg = BackupConfig::default();
            write_atomic(&self.config_path, toml::to_string_pretty(&cfg)?.as_bytes())?;
        }
        Ok(())
    }

    /// 读取配置；缺失时写入默认配置。缺失字段由 serde 默认值补齐，非法值自动修正。
    pub fn load_or_create_config(&self) -> Result<BackupConfig> {
        self.ensure()?;
        if !self.config_path.exists() {
            let cfg = BackupConfig::default();
            write_atomic(&self.config_path, toml::to_string_pretty(&cfg)?.as_bytes())?;
            return Ok(cfg);
        }
        let raw = std::fs::read_to_string(&self.config_path)?;
        let cfg: BackupConfig = toml::from_str(&raw)?;
        Ok(cfg.sanitized())
    }

    pub fn write_config(&self, cfg: &BackupConfig) -> Result<()> {
        cfg.validate()?;
        write_atomic(&self.config_path, toml::to_string_pretty(cfg)?.as_bytes())?;
        Ok(())
    }

    pub fn blob_file(&self, blob_name: &str) -> PathBuf {
        self.blobs_dir.join(blob_name)
    }
}

/// 源文件绝对路径的 SHA-256，作为该文档在版本库里的唯一标识。
pub fn doc_key_for_path(path: &Path) -> String {
    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    });
    let key = absolute.to_string_lossy();
    sha256_hex(key.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_contains_documented_retention_and_tiering() {
        let cfg = BackupConfig::default();
        assert_eq!(cfg.retention.anchor_interval, 10);
        assert_eq!(cfg.retention.delta_size_ratio_cap, 0.8);
        assert_eq!(cfg.retention.max_versions_per_doc, 100);
        assert_eq!(cfg.retention.zstd_level, 3);
        assert!(cfg.tiering.enabled);
        assert_eq!(cfg.tiering.keep_recent, 30);
        assert_eq!(cfg.tiering.older_keep_per_day, 5);
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("[retention]"), "{text}");
        assert!(text.contains("[tiering]"), "{text}");
        let round: BackupConfig = toml::from_str(&text).unwrap();
        assert_eq!(round, cfg);
    }

    #[test]
    fn config_sanitizes_illegal_values() {
        let cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 0,
                delta_size_ratio_cap: 0.0,
                max_versions_per_doc: 0,
                zstd_level: 99,
            },
            tiering: TieringConfig {
                enabled: true,
                keep_recent: 0,
                older_keep_per_day: 5,
            },
        }
        .sanitized();
        assert_eq!(cfg.retention.anchor_interval, 1);
        assert_eq!(cfg.retention.max_versions_per_doc, 1);
        assert_eq!(cfg.retention.delta_size_ratio_cap, 0.8);
        assert_eq!(cfg.retention.zstd_level, 3);
        assert_eq!(cfg.tiering.keep_recent, 1);
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn ensure_creates_layout_and_default_config() {
        let root = std::env::temp_dir().join(format!(
            "markd-backup-paths-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = BackupPaths::from_root(&root);
        let cfg = paths.load_or_create_config().unwrap();
        assert!(paths.db_path.parent().unwrap().exists());
        assert!(paths.blobs_dir.is_dir());
        assert!(paths.config_path.is_file());
        assert_eq!(cfg, BackupConfig::default());
        let text = std::fs::read_to_string(&paths.config_path).unwrap();
        assert!(text.contains("anchor_interval = 10"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn doc_key_is_stable_for_absolute_and_relative_paths() {
        let dir = std::env::temp_dir().join(format!("markd-backup-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.md");
        std::fs::write(&file, "x").unwrap();
        let a = doc_key_for_path(&file);
        let b = doc_key_for_path(&dir.canonicalize().unwrap().join("a.md"));
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
