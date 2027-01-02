//! 本地文档自动云同步：记录在 Markd 中打开 / 保存过的本地 Markdown 文档，
//! 按设定间隔检查文件内容，有变化就静默上传到主云盘（再由后台复制队列镜像到启用的备份云盘）。
//!
//! 映射持久化在 `~/.markd/cloud/local_docs.json`：一篇本地文档对应多个云盘目标，
//! 每个目标各自记录 `(provider_id, cloud_parent, cloud_name, file_id)` 与上次成功上传的内容哈希，
//! 重启后再次同步仍是更新同一份云端文件；旧版单目标 JSON 会在加载时自动迁移。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use markd_core_cloud::paths::sha256_hex;
use serde::{Deserialize, Serialize};

/// 某篇本地文档在单个云盘目标上的映射与上次同步状态。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetDocState {
    /// 云盘提供方 id（`official` 或自定义云盘 id）。
    #[serde(default)]
    pub provider_id: String,
    /// 云端所在目录（相对云盘根目录，空串 = 根目录）。
    #[serde(default)]
    pub cloud_parent: String,
    /// 云端文件名（以服务端返回为准）。
    #[serde(default)]
    pub cloud_name: String,
    /// 云端文件 id（上传成功后回填；后续上传优先更新它）。
    #[serde(default)]
    pub file_id: Option<String>,
    /// 上次成功同步的内容 SHA-256（用于判断本地是否有改动）。
    #[serde(default)]
    pub last_hash: String,
    /// 上次成功同步的时间（毫秒时间戳）。
    #[serde(default)]
    pub last_sync_ms: i64,
    /// 上次尝试同步的时间（毫秒时间戳；失败后下个周期重试）。
    #[serde(default)]
    pub last_attempt_ms: i64,
    /// 上次失败原因（成功后清空）。
    #[serde(default)]
    pub last_error: Option<String>,
    /// 手动上传了编辑器里的未保存内容时，记下当时磁盘上的旧内容哈希：
    /// 自动同步跳过这份旧磁盘内容，避免把刚手动上传的新版本覆盖回去；磁盘再次变化后正常上传。
    #[serde(default)]
    pub ignored_disk_hash: Option<String>,
}

/// 某篇本地文档在云端的映射与上次同步状态（按云盘目标分开记录）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalDocEntry {
    /// 目标云盘 id → 该云盘的映射与同步状态。
    #[serde(default)]
    pub targets: BTreeMap<String, TargetDocState>,

    // ── v1 旧字段：仅用于读取旧版 local_docs.json 并迁移，不再写出。 ──
    #[serde(default, skip_serializing)]
    pub provider_id: String,
    #[serde(default, skip_serializing)]
    pub cloud_parent: String,
    #[serde(default, skip_serializing)]
    pub cloud_name: String,
    #[serde(default, skip_serializing)]
    pub file_id: Option<String>,
    #[serde(default, skip_serializing)]
    pub last_hash: String,
    #[serde(default, skip_serializing)]
    pub last_sync_ms: i64,
    #[serde(default, skip_serializing)]
    pub last_attempt_ms: i64,
    #[serde(default, skip_serializing)]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing)]
    pub ignored_disk_hash: Option<String>,
}

impl LocalDocEntry {
    pub fn target(&self, provider_id: &str) -> Option<&TargetDocState> {
        self.targets.get(provider_id)
    }

    pub fn target_mut(&mut self, provider_id: &str) -> &mut TargetDocState {
        self.targets
            .entry(provider_id.to_string())
            .or_insert_with(|| TargetDocState {
                provider_id: provider_id.to_string(),
                ..Default::default()
            })
    }

    /// 把 v1 单目标字段迁移到 targets（不会覆盖已有 targets）。
    fn migrate_legacy(&mut self) {
        if self.targets.is_empty() && !self.provider_id.is_empty() {
            let pid = self.provider_id.clone();
            self.targets.insert(
                pid.clone(),
                TargetDocState {
                    provider_id: pid,
                    cloud_parent: std::mem::take(&mut self.cloud_parent),
                    cloud_name: std::mem::take(&mut self.cloud_name),
                    file_id: self.file_id.take(),
                    last_hash: std::mem::take(&mut self.last_hash),
                    last_sync_ms: self.last_sync_ms,
                    last_attempt_ms: self.last_attempt_ms,
                    last_error: self.last_error.take(),
                    ignored_disk_hash: self.ignored_disk_hash.take(),
                },
            );
        }
    }
}

/// 已经发给后台线程、尚未收到 `DocUploaded` 结果的上传。
#[derive(Clone, Debug)]
pub struct PendingLocalUpload {
    pub hash: String,
    pub parent: String,
    pub name: String,
    /// 手动上传编辑器里未保存内容时，当时磁盘上的旧内容哈希（自动上传为 `None`）。
    pub stale_disk_hash: Option<String>,
}

/// 待执行的本地文档自动上传任务。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoUploadJob {
    pub local_path: String,
    pub provider_id: String,
    pub parent: String,
    pub name: String,
    pub file_id: Option<String>,
    pub data: Vec<u8>,
    pub hash: String,
}

#[derive(Default, Serialize, Deserialize)]
struct RegistryFile {
    #[serde(default)]
    entries: HashMap<String, LocalDocEntry>,
}

/// 本地文档同步登记表（带磁盘持久化）。
pub struct LocalDocRegistry {
    path: PathBuf,
    entries: HashMap<String, LocalDocEntry>,
}

impl LocalDocRegistry {
    /// 从 `local_docs.json` 读取；文件不存在或损坏时以空表启动，不阻塞云盘功能。
    pub fn load(path: PathBuf) -> Self {
        let mut entries = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<RegistryFile>(&s).ok())
            .map(|f| f.entries)
            .unwrap_or_default();
        for entry in entries.values_mut() {
            entry.migrate_legacy();
        }
        Self { path, entries }
    }

    /// 开始跟踪一个本地文件；返回是否是本次新加入的路径。
    pub fn observe(&mut self, local_path: &Path) -> bool {
        let key = path_key(local_path);
        if self.entries.contains_key(&key) {
            return false;
        }
        self.entries.insert(key, LocalDocEntry::default());
        true
    }

    pub fn mapping(&self, local_path: &Path) -> Option<&LocalDocEntry> {
        self.entries.get(&path_key(local_path))
    }

    /// 某篇本地文档在指定云盘目标上的映射。
    pub fn target(&self, local_path: &Path, provider_id: &str) -> Option<&TargetDocState> {
        self.mapping(local_path).and_then(|e| e.target(provider_id))
    }

    /// 某篇本地文档在所有云盘目标上的映射（用于判断是否全部对齐）。
    pub fn targets_of(&self, local_path: &Path) -> Option<&BTreeMap<String, TargetDocState>> {
        self.mapping(local_path).map(|e| &e.targets)
    }

    /// 按云盘目标与 file_id 反查本地文档路径（用于云盘右键 AI 只作用于本地副本）。
    pub fn local_path_for_file(&self, provider_id: &str, file_id: &str) -> Option<PathBuf> {
        for (path, entry) in &self.entries {
            if entry
                .targets
                .values()
                .any(|t| t.provider_id == provider_id && t.file_id.as_deref() == Some(file_id))
            {
                return Some(PathBuf::from(path));
            }
        }
        None
    }

    pub fn has_entries(&self) -> bool {
        !self.entries.is_empty()
    }

    #[cfg(test)]
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// 上传成功：记录该云盘目标的映射、内容哈希与同步时间。
    #[allow(clippy::too_many_arguments)]
    pub fn record_success(
        &mut self,
        local_path: &Path,
        provider_id: &str,
        parent: &str,
        name: &str,
        file_id: Option<String>,
        hash: &str,
        now_ms: i64,
    ) {
        let e = self.entries.entry(path_key(local_path)).or_default();
        let t = e.target_mut(provider_id);
        let provider_changed = t.provider_id != provider_id;
        t.provider_id = provider_id.to_string();
        t.cloud_parent = parent.to_string();
        t.cloud_name = name.to_string();
        // 同云盘下若服务端未回传 id（老提供方），保留原有映射；换云盘时必须清掉旧 id。
        if file_id.is_some() || provider_changed {
            t.file_id = file_id;
        }
        t.last_hash = hash.to_string();
        t.last_sync_ms = now_ms;
        t.last_attempt_ms = now_ms;
        t.last_error = None;
        t.ignored_disk_hash = None;
    }

    /// 云端把文件移动 / 重命名后，同步更新本地映射里的云端目录与文件名，
    /// 下一次自动同步继续更新移动后的同一份文件，不在旧目录重建。
    /// 返回是否修改了任何映射（调用方据此决定是否保存）。
    pub fn update_cloud_location(
        &mut self,
        provider_id: &str,
        file_id: &str,
        parent: &str,
        name: &str,
    ) -> bool {
        let mut changed = false;
        for entry in self.entries.values_mut() {
            for t in entry.targets.values_mut() {
                if t.provider_id == provider_id && t.file_id.as_deref() == Some(file_id) {
                    if t.cloud_parent != parent || t.cloud_name != name {
                        t.cloud_parent = parent.to_string();
                        t.cloud_name = name.to_string();
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// 手动上传了内存里未保存的新内容：忽略当时磁盘上的旧内容，避免周期同步把它回传覆盖云端。
    pub fn ignore_disk_hash(&mut self, local_path: &Path, provider_id: &str, hash: &str) {
        let e = self.entries.entry(path_key(local_path)).or_default();
        e.target_mut(provider_id).ignored_disk_hash = Some(hash.to_string());
    }

    /// 上传失败：记录该目标的错误与尝试时间，下个周期自动重试。
    pub fn record_failure(
        &mut self,
        local_path: &Path,
        provider_id: &str,
        message: &str,
        now_ms: i64,
    ) {
        let e = self.entries.entry(path_key(local_path)).or_default();
        let t = e.target_mut(provider_id);
        t.last_attempt_ms = now_ms;
        t.last_error = Some(message.to_string());
    }

    /// 后台复制任务成功：按主云盘 `file_id` 找回本地文档，回填备份目标映射。
    /// 返回受影响的本地路径列表（用于决定是否推送「全部目标已对齐」）。
    #[allow(clippy::too_many_arguments)]
    pub fn record_replica_success(
        &mut self,
        primary_provider: &str,
        primary_file_id: &str,
        target_provider: &str,
        rel_path: &str,
        target_file_id: Option<String>,
        hash: &str,
        now_ms: i64,
    ) -> Vec<String> {
        let (parent, name) = markd_core_cloud::model::split_rel(rel_path);
        let mut affected = Vec::new();
        for (path, entry) in self.entries.iter_mut() {
            let Some(primary) = entry.target(primary_provider) else {
                continue;
            };
            if primary.file_id.as_deref() != Some(primary_file_id) {
                continue;
            }
            let primary_parent = primary.cloud_parent.clone();
            let primary_name = primary.cloud_name.clone();
            let t = entry.target_mut(target_provider);
            t.provider_id = target_provider.to_string();
            // 本地文档上传到根目录时，备份端沿用主云盘目录/文件名；云端文件被移动/重命名时用复制任务里的最新路径。
            if rel_path.is_empty() {
                t.cloud_parent = primary_parent;
                t.cloud_name = primary_name;
            } else {
                t.cloud_parent = parent.clone();
                t.cloud_name = name.clone();
            }
            if target_file_id.is_some() {
                t.file_id = target_file_id.clone();
            }
            // 删除 / 跳过的复制任务 hash 为空：不覆盖该目标原本已对齐的内容哈希。
            if !hash.is_empty() {
                t.last_hash = hash.to_string();
            }
            t.last_sync_ms = now_ms;
            t.last_attempt_ms = now_ms;
            t.last_error = None;
            affected.push(path.clone());
        }
        affected
    }

    /// 后台复制任务失败：记录备份目标的错误与尝试时间。
    pub fn record_replica_failure(
        &mut self,
        primary_provider: &str,
        primary_file_id: &str,
        target_provider: &str,
        message: &str,
        now_ms: i64,
    ) -> Vec<String> {
        let mut affected = Vec::new();
        for (path, entry) in self.entries.iter_mut() {
            let Some(primary) = entry.target(primary_provider) else {
                continue;
            };
            if primary.file_id.as_deref() != Some(primary_file_id) {
                continue;
            }
            let t = entry.target_mut(target_provider);
            t.provider_id = target_provider.to_string();
            t.last_attempt_ms = now_ms;
            t.last_error = Some(message.to_string());
            affected.push(path.clone());
        }
        affected
    }

    /// 某篇本地文档是否在所有给定目标上都已经对齐到 `hash`。
    pub fn all_targets_aligned(&self, local_path: &Path, targets: &[String], hash: &str) -> bool {
        let Some(entry) = self.mapping(local_path) else {
            return false;
        };
        targets.iter().all(|pid| {
            entry
                .target(pid)
                .map(|t| t.last_error.is_none() && t.last_hash == hash && t.last_sync_ms > 0)
                .unwrap_or(false)
        })
    }

    /// 统计某篇本地文档在当前启用目标中尚未对齐的目标名（用于云朵提示）。
    pub fn pending_target_names(
        &self,
        local_path: &Path,
        targets: &[String],
        hash: &str,
    ) -> Vec<String> {
        let Some(entry) = self.mapping(local_path) else {
            return targets.to_vec();
        };
        targets
            .iter()
            .filter(|pid| {
                entry
                    .target(pid)
                    .map(|t| !(t.last_error.is_none() && t.last_hash == hash && t.last_sync_ms > 0))
                    .unwrap_or(true)
            })
            .cloned()
            .collect()
    }

    /// 选出本周期需要上传到指定云盘目标的本地文档：
    /// - 文件不存在 / 读不到时静默跳过（保留登记，文件恢复后继续同步）；
    /// - 该目标内容哈希与上次成功一致且没有遗留错误时跳过；
    /// - 已在「上传中」队列里的路径跳过，避免重复请求；
    /// - 目标云盘变化（或新增目标）时清空旧的 `file_id` / 目录，上传到该云盘根目录。
    pub fn collect_due(
        &self,
        active_provider: &str,
        pending: &HashMap<(String, u64), PendingLocalUpload>,
    ) -> Vec<AutoUploadJob> {
        self.collect_due_with_default(active_provider, pending, "")
    }

    /// 同上；`default_parent` 只用于**首次同步（尚无目标映射）**的文档，
    /// 已有映射的文档继续保持各自 `cloud_parent`（包括旧版的根目录）。
    pub fn collect_due_with_default(
        &self,
        active_provider: &str,
        pending: &HashMap<(String, u64), PendingLocalUpload>,
        default_parent: &str,
    ) -> Vec<AutoUploadJob> {
        let mut paths: Vec<&String> = self.entries.keys().collect();
        paths.sort();
        let mut jobs = Vec::new();
        for path in paths {
            let entry = &self.entries[path];
            if pending.keys().any(|(p, _)| p == path) {
                continue;
            }
            let p = Path::new(path);
            let Ok(data) = std::fs::read(p) else { continue };
            let hash = sha256_hex(&data);
            let target = entry.target(active_provider);
            let known_hash = target
                .map(|t| {
                    t.last_hash == hash || t.ignored_disk_hash.as_deref() == Some(hash.as_str())
                })
                .unwrap_or(false);
            let same_provider = target.is_some();
            // 换云盘 / 新目标后即便内容没变也要上传一份；同云盘才按内容哈希跳过。
            if same_provider
                && target
                    .map(|t| t.last_error.is_none() && t.last_sync_ms > 0)
                    .unwrap_or(false)
                && known_hash
            {
                continue;
            }
            let Some(name) = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.is_empty())
            else {
                continue;
            };
            let (parent, file_id) = match target {
                Some(t) if same_provider => (t.cloud_parent.clone(), t.file_id.clone()),
                _ => (default_parent.trim().trim_matches('/').to_string(), None),
            };
            jobs.push(AutoUploadJob {
                local_path: path.clone(),
                provider_id: active_provider.to_string(),
                parent,
                name,
                file_id,
                data,
                hash,
            });
        }
        jobs
    }

    /// 写回 `local_docs.json`（先建目录；失败只记日志，不影响同步）。
    pub fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = RegistryFile {
            entries: self.entries.clone(),
        };
        match serde_json::to_string_pretty(&file) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&self.path, json) {
                    eprintln!("[cloud] 保存本地文档同步记录失败：{e}");
                }
            }
            Err(e) => eprintln!("[cloud] 序列化本地文档同步记录失败：{e}"),
        }
    }
}

/// 本地路径的登记键：尽量规整为绝对路径，避免同一文件因相对 / 绝对写法被登记两次。
fn path_key(path: &Path) -> String {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    p.to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_registry(root: &Path) -> LocalDocRegistry {
        LocalDocRegistry::load(root.join("local_docs.json"))
    }

    #[test]
    fn due_uploads_skip_unchanged_and_persist_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("周报.md");
        std::fs::write(&file, b"v1").unwrap();
        let reg_path = dir.path().join("local_docs.json");
        let mut reg = LocalDocRegistry::load(reg_path.clone());
        assert!(reg.observe(&file), "首次打开应登记");
        assert!(!reg.observe(&file), "重复打开不重复登记");
        assert_eq!(reg.entry_count(), 1);

        // 首次：待上传，无 file_id
        let jobs = reg.collect_due("official", &HashMap::new());
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, "周报.md");
        assert_eq!(jobs[0].parent, "");
        assert_eq!(jobs[0].file_id, None);
        assert_eq!(jobs[0].data, b"v1");
        let hash1 = jobs[0].hash.clone();

        // 上传成功 → 回填 file_id / 目录 / 哈希，保存后可重新加载
        reg.record_success(
            &file,
            "official",
            "笔记",
            "周报.md",
            Some("fid-1".into()),
            &hash1,
            1_000,
        );
        reg.save();
        let reg = LocalDocRegistry::load(reg_path.clone());
        assert_eq!(reg.entry_count(), 1);
        assert!(
            reg.collect_due("official", &HashMap::new()).is_empty(),
            "内容未变不应重复上传"
        );

        // 本地修改 → 继续更新同一份云端文件（带原 file_id 与原目录）
        std::fs::write(&file, b"v2-edited").unwrap();
        let jobs = reg.collect_due("official", &HashMap::new());
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_id.as_deref(), Some("fid-1"));
        assert_eq!(jobs[0].parent, "笔记");
        assert_eq!(jobs[0].data, b"v2-edited");
    }

    #[test]
    fn pending_upload_is_not_queued_twice_and_failure_retries() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, b"hello").unwrap();
        let mut reg = temp_registry(dir.path());
        reg.observe(&file);
        let jobs = reg.collect_due("official", &HashMap::new());
        let mut pending = HashMap::new();
        pending.insert(
            (jobs[0].local_path.clone(), 0u64),
            PendingLocalUpload {
                hash: jobs[0].hash.clone(),
                parent: String::new(),
                name: jobs[0].name.clone(),
                stale_disk_hash: None,
            },
        );
        assert!(
            reg.collect_due("official", &pending).is_empty(),
            "上传中的文档不应重复排队"
        );

        // 失败后即便内容没变，下个周期也要重试
        reg.record_failure(&file, "official", "网络错误", 2_000);
        let jobs = reg.collect_due("official", &HashMap::new());
        assert_eq!(jobs.len(), 1);
        assert!(reg.target(&file, "official").unwrap().last_error.is_some());
    }

    #[test]
    fn manual_unsaved_upload_does_not_let_periodic_sync_overwrite_old_disk() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.md");
        std::fs::write(&file, b"old-disk").unwrap();
        let disk_hash = sha256_hex(b"old-disk");
        let uploaded_hash = sha256_hex(b"new-editor-unsaved");
        let mut reg = temp_registry(dir.path());
        reg.observe(&file);
        reg.record_success(
            &file,
            "official",
            "",
            "c.md",
            Some("fid".into()),
            &uploaded_hash,
            100,
        );
        reg.ignore_disk_hash(&file, "official", &disk_hash);
        assert!(
            reg.collect_due("official", &HashMap::new()).is_empty(),
            "手动上传了未保存的新内容后，自动同步不应把旧磁盘内容再传一遍"
        );
        // 用户把刚上传的内容保存到磁盘 → 云端已是同一版本，不必重复上传
        std::fs::write(&file, b"new-editor-unsaved").unwrap();
        assert!(reg.collect_due("official", &HashMap::new()).is_empty());
        // 磁盘进一步出现更新的内容 → 自动同步照常上传
        std::fs::write(&file, b"newer").unwrap();
        assert_eq!(reg.collect_due("official", &HashMap::new()).len(), 1);
    }

    #[test]
    fn switching_provider_keeps_other_target_mapping_and_uploads_to_new_target() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("b.md");
        std::fs::write(&file, b"content").unwrap();
        let mut reg = temp_registry(dir.path());
        reg.observe(&file);
        let jobs = reg.collect_due("official", &HashMap::new());
        reg.record_success(
            &file,
            "official",
            "笔记",
            "b.md",
            Some("old-fid".into()),
            &jobs[0].hash,
            100,
        );
        // 换到另一个云盘：不应把旧云盘的 file_id / 目录带过去，但旧目标映射保留
        let jobs = reg.collect_due("custom-disk", &HashMap::new());
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].parent, "");
        assert_eq!(jobs[0].file_id, None);
        assert_eq!(jobs[0].provider_id, "custom-disk");
        assert_eq!(
            reg.target(&file, "official").unwrap().file_id.as_deref(),
            Some("old-fid")
        );
    }

    #[test]
    fn v1_single_target_json_migrates_into_targets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("local_docs.json");
        let key = dir.path().join("old.md").to_string_lossy().to_string();
        std::fs::write(
            &path,
            format!(
                r#"{{"entries":{{"{key}":{{"provider_id":"official","cloud_parent":"笔记","cloud_name":"old.md","file_id":"f1","last_hash":"h1","last_sync_ms":42}}}}}}"#
            ),
        )
        .unwrap();
        let reg = LocalDocRegistry::load(path);
        let t = reg.target(Path::new(&key), "official").unwrap();
        assert_eq!(t.file_id.as_deref(), Some("f1"));
        assert_eq!(t.cloud_parent, "笔记");
        assert_eq!(t.last_sync_ms, 42);
    }

    #[test]
    fn replica_success_and_failure_update_backup_targets() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("d.md");
        std::fs::write(&file, b"data").unwrap();
        let mut reg = temp_registry(dir.path());
        reg.observe(&file);
        let hash = sha256_hex(b"data");
        reg.record_success(
            &file,
            "official",
            "",
            "d.md",
            Some("fid-p".into()),
            &hash,
            100,
        );
        let affected = reg.record_replica_failure("official", "fid-p", "nas", "离线", 200);
        assert_eq!(affected.len(), 1);
        assert!(reg.target(&file, "nas").unwrap().last_error.is_some());
        assert!(!reg.all_targets_aligned(&file, &["official".into(), "nas".into()], &hash));
        let affected = reg.record_replica_success(
            "official",
            "fid-p",
            "nas",
            "d.md",
            Some("fid-n".into()),
            &hash,
            300,
        );
        assert_eq!(affected.len(), 1);
        assert!(reg.all_targets_aligned(&file, &["official".into(), "nas".into()], &hash));
        let t = reg.target(&file, "nas").unwrap();
        assert_eq!(t.file_id.as_deref(), Some("fid-n"));
        assert!(t.last_error.is_none());
    }

    #[test]
    fn cloud_move_updates_local_mapping_to_new_location() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("报告.md");
        std::fs::write(&file, b"v1").unwrap();
        let mut reg = temp_registry(dir.path());
        reg.observe(&file);
        let hash = sha256_hex(b"v1");
        reg.record_success(
            &file,
            "official",
            "旧目录",
            "报告.md",
            Some("f1".into()),
            &hash,
            10,
        );
        assert!(!reg.update_cloud_location("official", "other", "新目录", "报告.md"));
        assert!(reg.update_cloud_location("official", "f1", "项目/新目录", "报告-改名.md"));

        // 修改本地内容后自动同步：应更新到移动后的同一份文件
        std::fs::write(&file, b"v2").unwrap();
        let jobs = reg.collect_due_with_default("official", &HashMap::new(), "本地文档");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_id.as_deref(), Some("f1"));
        assert_eq!(jobs[0].parent, "项目/新目录");
        assert_eq!(jobs[0].name, "报告.md");
    }

    #[test]
    fn new_docs_use_default_folder_while_existing_mappings_keep_their_parent() {
        let dir = tempfile::tempdir().unwrap();
        let old_file = dir.path().join("旧文档.md");
        let new_file = dir.path().join("新文档.md");
        std::fs::write(&old_file, b"old").unwrap();
        std::fs::write(&new_file, b"new").unwrap();
        let mut reg = temp_registry(dir.path());
        reg.observe(&old_file);
        reg.observe(&new_file);
        let old_hash = sha256_hex(b"old");
        reg.record_success(
            &old_file,
            "official",
            "",
            "旧文档.md",
            Some("f-old".into()),
            &old_hash,
            100,
        );
        let pending = HashMap::new();
        let jobs = reg.collect_due_with_default("official", &pending, "本地文档");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, "新文档.md");
        assert_eq!(jobs[0].parent, "本地文档");
        assert_eq!(jobs[0].file_id, None);
        let new_hash = sha256_hex(b"new");
        reg.record_success(
            &new_file,
            "official",
            "本地文档",
            "新文档.md",
            Some("f-new".into()),
            &new_hash,
            100,
        );

        // 旧文档修改后继续更新原位置（根目录），不会被搬到默认目录
        std::fs::write(&old_file, b"old-v2").unwrap();
        let jobs = reg.collect_due_with_default("official", &pending, "本地文档");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, "旧文档.md");
        assert_eq!(jobs[0].parent, "");
        assert_eq!(jobs[0].file_id.as_deref(), Some("f-old"));
    }
}
