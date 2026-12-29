//! 本地版本备份数据层：保存新版本、版本列表、备份历史恢复与备份中心数据。
//!
//! 设计约束（见《Markdown编辑器本地备份与恢复_设计规格》）：
//! - 只读展示 `markd-core-backup` 的 `list_versions` / `restore_text`；
//! - 恢复不直接写磁盘源文件，只把内容交回编辑器，保存后才生成新版本；
//! - 备份中心的窗口绘制在 `backup_center.rs`，这里只保存数据与交互状态。

use super::*;
use markd_core::backup::{SaveOutcome, VersionMeta, Versioning, doc_key_for_path};
use std::collections::{HashMap, HashSet};

/// 恢复动作：用户点击历史版本后交给窗口壳层写回缓冲区。
pub(crate) struct RestoreRequest {
    pub version_no: u32,
    pub content: String,
}

/// 备份中心左栏中的一份文档及其历史版本（最新在前）。
#[derive(Clone)]
pub(crate) struct BackupDocument {
    pub doc_key: String,
    pub path: Option<PathBuf>,
    pub name: String,
    pub versions: Vec<VersionMeta>,
}

/// 备份中心窗口的纯 UI 状态（数据由 `BackupUi` 刷新填充）。
pub(crate) struct BackupCenterState {
    pub docs: Vec<BackupDocument>,
    /// 被折叠的文档键；默认全部展开（与参考原型一致）。
    pub collapsed: HashSet<String>,
    /// 左栏勾选的文档键。
    pub checked: HashSet<String>,
    /// 左栏搜索关键字。
    pub search: String,
    /// 列表滚动偏移（自绘滚动条与 ScrollArea 共用）。
    pub scroll_y: f32,
    /// 窗口被拖动后的左上角位置；`None` 表示居中。
    pub pos: Option<egui::Pos2>,
    pub error: Option<String>,
    loaded: bool,
    loaded_rev: u64,
}

impl Default for BackupCenterState {
    fn default() -> Self {
        Self {
            docs: Vec::new(),
            collapsed: HashSet::new(),
            checked: HashSet::new(),
            search: String::new(),
            scroll_y: 0.0,
            pos: None,
            error: None,
            loaded: false,
            loaded_rev: 0,
        }
    }
}

impl BackupCenterState {
    pub(crate) fn reset(&mut self) {
        self.docs.clear();
        self.collapsed.clear();
        self.checked.clear();
        self.search.clear();
        self.scroll_y = 0.0;
        self.pos = None;
        self.error = None;
        self.loaded = false;
    }
}

/// 备份中心与旧备份逻辑共用的状态。
pub(crate) struct BackupUi {
    pub open: bool,
    /// 是否启用本地版本记录。普通 UI 单测的测试宿主会关闭，避免写入真实用户目录。
    enabled: bool,
    store: Option<Versioning>,
    store_error: Option<String>,
    loaded_path: Option<PathBuf>,
    doc_key: Option<String>,
    versions: Vec<VersionMeta>,
    selected: Option<u32>,
    preview: Option<String>,
    preview_for: Option<u32>,
    preview_error: Option<String>,
    /// 保存时备份失败的话，在窗口里显示最近一次错误；不阻塞文档本身的保存。
    pub last_error: Option<String>,
    /// 数据版本号：每次产生新版本或清理过期版本后递增，备份中心据此刷新列表。
    revision: u64,
    /// 备份中心窗口状态。
    pub(crate) center: BackupCenterState,
}

impl Default for BackupUi {
    fn default() -> Self {
        Self {
            open: false,
            enabled: true,
            store: None,
            store_error: None,
            loaded_path: None,
            doc_key: None,
            versions: Vec::new(),
            selected: None,
            preview: None,
            preview_for: None,
            preview_error: None,
            last_error: None,
            revision: 0,
            center: BackupCenterState::default(),
        }
    }
}

impl BackupUi {
    /// 测试宿主使用：不读写真实 `~/Library/Application Support/mark`，也不发起版本写入。
    #[cfg(test)]
    pub(crate) fn disabled_for_tests() -> Self {
        Self {
            enabled: false,
            ..Default::default()
        }
    }

    /// 备份窗口专项测试使用：指向临时目录的真实 `Versioning` 实例。
    #[cfg(test)]
    pub(crate) fn enable_with_root(&mut self, root: &Path) -> Result<(), String> {
        self.enabled = true;
        let store = Versioning::open(root).map_err(|e| e.to_string())?;
        self.store = Some(store);
        self.store_error = None;
        Ok(())
    }

    fn ensure_store(&mut self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        if self.store.is_none() {
            match Versioning::open_default() {
                Ok(store) => {
                    self.store = Some(store);
                    self.store_error = None;
                }
                Err(e) => {
                    let msg = format!("无法打开本地版本库：{e}");
                    self.store_error = Some(msg.clone());
                    return Err(msg);
                }
            }
        }
        Ok(())
    }

    /// 手动保存 / 另存为 / 自动保存 / 退出保存成功后记录一个新版本。
    /// 备份失败不阻塞文档保存，只保留错误供窗口展示。
    pub(crate) fn record_saved(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        self.ensure_store()?;
        let key = doc_key_for_path(path);
        let Some(store) = self.store.as_mut() else {
            return Ok(());
        };
        let _ = store.remember_doc_path(&key, path);
        match store.save_new_version(&key, content.as_bytes()) {
            Ok(SaveOutcome::Saved(_)) => {
                self.last_error = None;
                self.revision = self.revision.wrapping_add(1);
                if self.open {
                    self.refresh(Some(path));
                }
                Ok(())
            }
            Ok(SaveOutcome::AlreadySaved) => {
                self.last_error = None;
                if self.open {
                    self.refresh(Some(path));
                }
                Ok(())
            }
            Err(e) => {
                let msg = format!("版本备份失败：{e}");
                self.last_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// 手动备份：立即把当前文档内容记为本地版本（不受自动/定时/关闭模式影响）。
    /// 返回 `Ok(true)` 表示新建了版本，`Ok(false)` 表示内容与最新版本一致。
    pub(crate) fn manual_backup(&mut self, path: &Path, content: &str) -> Result<bool, String> {
        if self.enabled {
            self.ensure_store()?;
        }
        let key = doc_key_for_path(path);
        let Some(store) = self.store.as_mut() else {
            return Ok(false);
        };
        let _ = store.remember_doc_path(&key, path);
        match store.save_new_version(&key, content.as_bytes()) {
            Ok(SaveOutcome::Saved(_)) => {
                self.last_error = None;
                self.revision = self.revision.wrapping_add(1);
                if self.open {
                    self.refresh(Some(path));
                }
                Ok(true)
            }
            Ok(SaveOutcome::AlreadySaved) => Ok(false),
            Err(e) => {
                let msg = format!("版本备份失败：{e}");
                self.last_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// 按「仅保存最近 N 天」清理过期版本；失败只记录错误，不打断当前操作。
    pub(crate) fn prune_old_versions(&mut self, days: u32) {
        if !self.enabled {
            return;
        }
        if self.ensure_store().is_err() {
            return;
        }
        let result = self
            .store
            .as_mut()
            .map(|store| store.prune_older_than_days(days));
        match result {
            Some(Ok(removed)) => {
                if removed > 0 {
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            Some(Err(e)) => {
                self.last_error = Some(format!("清理过期备份失败：{e}"));
            }
            None => {}
        }
    }

    /// 命令入口 / 状态栏入口：打开备份中心并加载当前文档的版本列表（不主动生成快照）。
    pub(crate) fn open_for_doc(&mut self, doc: &Document) {
        self.open = true;
        self.center.reset();
        let path = doc.path.clone();
        if let Err(msg) = self.ensure_store() {
            self.loaded_path = path.clone();
            self.doc_key = path.as_deref().map(doc_key_for_path);
            self.versions.clear();
            self.selected = None;
            self.preview = None;
            self.preview_for = None;
            self.preview_error = Some(msg.clone());
            self.center.error = Some(msg);
            return;
        }
        self.refresh(path.as_deref());
    }

    /// 关闭备份中心窗口（保留数据缓存，下次打开会重新读取最新版本）。
    pub(crate) fn close_center(&mut self) {
        self.open = false;
    }

    /// 备份中心需要刷新时，读取全部文档及版本；按源文件路径映射分组。
    pub(crate) fn refresh_center_docs(&mut self, known_paths: &[PathBuf]) {
        if !self.enabled || !self.open {
            return;
        }
        if self.center.loaded && self.center.loaded_rev == self.revision {
            return;
        }
        if let Err(msg) = self.ensure_store() {
            self.center.error = Some(msg);
            self.center.docs.clear();
            self.center.loaded = false;
            return;
        }
        let Some(store) = self.store.as_ref() else {
            self.center.error = Some("本地版本库尚未就绪".to_string());
            self.center.docs.clear();
            self.center.loaded = false;
            return;
        };
        let versions = match store.all_versions() {
            Ok(list) => list,
            Err(e) => {
                self.center.error = Some(format!("读取备份列表失败：{e}"));
                self.center.docs.clear();
                self.center.loaded = false;
                return;
            }
        };
        let mut paths: HashMap<String, PathBuf> = store
            .doc_paths()
            .unwrap_or_default()
            .into_iter()
            .map(|(k, p)| (k, PathBuf::from(p)))
            .collect();
        for p in known_paths {
            let key = doc_key_for_path(p);
            paths.entry(key).or_insert_with(|| {
                std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())
            });
        }

        let mut grouped: HashMap<String, Vec<VersionMeta>> = HashMap::new();
        for v in versions {
            grouped.entry(v.doc_key.clone()).or_default().push(v);
        }
        let mut docs: Vec<BackupDocument> = grouped
            .into_iter()
            .map(|(key, mut versions)| {
                versions.sort_by(|a, b| {
                    (b.timestamp, b.version_no).cmp(&(a.timestamp, a.version_no))
                });
                let path = paths.get(&key).cloned();
                let name = path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| format!("备份文档 {}", &key[..key.len().min(8)]));
                BackupDocument {
                    doc_key: key,
                    path,
                    name,
                    versions,
                }
            })
            .collect();
        docs.sort_by(|a, b| {
            let at = a.versions.first().map(|v| v.timestamp).unwrap_or(0);
            let bt = b.versions.first().map(|v| v.timestamp).unwrap_or(0);
            bt.cmp(&at).then_with(|| a.name.cmp(&b.name))
        });

        let valid: HashSet<String> = docs.iter().map(|d| d.doc_key.clone()).collect();
        self.center.checked.retain(|k| valid.contains(k));
        self.center.collapsed.retain(|k| valid.contains(k));
        self.center.docs = docs;
        self.center.error = None;
        self.center.loaded = true;
        self.center.loaded_rev = self.revision;
    }

    /// 按文档键和版本号读取历史版本正文，不写磁盘。
    pub(crate) fn restore_version_text(
        &self,
        doc_key: &str,
        version_no: u32,
    ) -> Result<String, String> {
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| "本地版本库尚未就绪".to_string())?;
        store
            .restore_text(doc_key, version_no)
            .map_err(|e| format!("无法读取版本 #{version_no}：{e}"))
    }

    #[cfg(test)]
    pub(crate) fn version_numbers_for_test(&self) -> Vec<u32> {
        self.versions.iter().map(|v| v.version_no).collect()
    }

    #[cfg(test)]
    pub(crate) fn preview_for_test(&self) -> Option<&str> {
        self.preview.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn select_for_test(&mut self, version_no: u32) -> Option<String> {
        self.select(version_no);
        self.preview.clone()
    }

    #[cfg(test)]
    pub(crate) fn store_error_for_test(&self) -> Option<&str> {
        self.store_error.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn last_error_for_test(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    fn refresh(&mut self, path: Option<&Path>) {
        // 自动保存刷新同一文档时保留用户正在查看的版本。
        let same_doc = self.loaded_path.as_deref() == path;
        let keep_selected = same_doc.then_some(self.selected).flatten();
        let keep_preview = if keep_selected.is_some() && self.preview_for == keep_selected {
            self.preview.clone()
        } else {
            None
        };

        self.loaded_path = path.map(Path::to_path_buf);
        self.doc_key = path.map(doc_key_for_path);
        self.versions.clear();
        self.selected = None;
        self.preview = None;
        self.preview_for = None;
        self.preview_error = None;

        let Some(path) = path else {
            return;
        };
        let Some(key) = self.doc_key.clone() else {
            return;
        };
        let Some(store) = self.store.as_ref() else {
            return;
        };
        match store.list_versions(&key) {
            Ok(list) => {
                self.versions = list;
                if let Some(prev) =
                    keep_selected.filter(|no| self.versions.iter().any(|v| v.version_no == *no))
                {
                    self.selected = Some(prev);
                    if keep_preview.is_some() {
                        self.preview = keep_preview;
                        self.preview_for = Some(prev);
                    }
                } else {
                    self.selected = self.versions.first().map(|v| v.version_no);
                }
            }
            Err(e) => {
                self.last_error = Some(format!("读取版本列表失败（{}）：{e}", path.display()));
            }
        }
        if let Some(no) = self.selected
            && self.preview_for != Some(no)
        {
            self.load_preview(no);
        }
    }

    fn load_preview(&mut self, version_no: u32) {
        self.preview = None;
        self.preview_for = None;
        self.preview_error = None;
        let (Some(key), Some(store)) = (self.doc_key.clone(), self.store.as_ref()) else {
            return;
        };
        match store.restore_text(&key, version_no) {
            Ok(text) => {
                self.preview = Some(text);
                self.preview_for = Some(version_no);
            }
            Err(e) => {
                self.preview_error = Some(format!("无法读取版本 #{version_no}：{e}"));
            }
        }
    }

    #[cfg(test)]
    fn select(&mut self, version_no: u32) {
        if self.selected == Some(version_no)
            && (self.preview_for == Some(version_no) || self.preview_error.is_some())
        {
            return;
        }
        self.selected = Some(version_no);
        self.load_preview(version_no);
    }
}