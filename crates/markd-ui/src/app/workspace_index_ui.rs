//! P2-A 本地工作区索引的 UI 胶水：设置读取、索引实例构建、检索浮层与定位。

use super::*;
use markd_acp::markd_ai::{MarkdAiSettings, WorkspaceIndexSettings};
use markd_core_index::WorkspaceIndex;
use markd_ui_acp::WorkspaceSearchHit;
use std::path::{Path, PathBuf};

/// 工作区检索浮层状态。
#[derive(Default)]
pub(super) struct WorkspaceSearchUi {
    /// 浮层是否打开。
    pub open: bool,
    /// 当前工作区根（标记所属工作区）。
    pub root: Option<PathBuf>,
    /// 尚未启用索引时展示首次启用确认卡。
    pub confirm_enable: bool,
    pub query: String,
    pub path_glob: String,
    pub tag: String,
    pub hits: Vec<WorkspaceSearchHit>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub indexed_documents: usize,
    pub last_indexed_at: Option<String>,
    /// 检索过且无命中时展示空态提示。
    pub searched: bool,
}

impl MarkdApp {
    /// 当前工作区根：显式打开的工作区根优先，其次当前文档目录、配置目录与 HOME。
    pub(super) fn workspace_root(&self) -> PathBuf {
        if let Some(root) = self.root.as_ref().filter(|p| p.is_dir()) {
            return root.clone();
        }
        if let Some(dir) = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
        {
            return dir.to_path_buf();
        }
        if let Some(dir) = self
            .config
            .workspace
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            return dir;
        }
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// 若设置中已为 `root` 启用索引，则构造索引句柄（不自动全量构建）。
    pub(super) fn workspace_index_for(
        &self,
        root: &Path,
        settings: &MarkdAiSettings,
    ) -> Option<WorkspaceIndex> {
        if !settings.workspace_index.is_enabled_for(root) {
            return None;
        }
        WorkspaceIndex::new(root, settings.workspace_index.excluded.clone()).ok()
    }

    /// 读取当前设置并返回当前工作区索引（未启用时 None）。
    pub(super) fn current_workspace_index(&self, root: &Path) -> Option<WorkspaceIndex> {
        let settings = MarkdAiSettings::load();
        self.workspace_index_for(root, &settings)
    }

    /// 文档保存后增量更新已启用的工作区索引。
    pub(super) fn update_workspace_index_after_save(&mut self, path: &Path) {
        let root = self.workspace_root();
        let Some(index) = self.current_workspace_index(&root) else {
            return;
        };
        if path.starts_with(&root) {
            let _ = index.update_file(path);
        }
    }

    /// 命令面板「AI：在工作区中查找相关笔记」：已启用则直接打开检索浮层，
    /// 未启用先弹首次启用确认卡（默认不索引）。
    pub(super) fn open_workspace_search_palette(&mut self) {
        let root = self.workspace_root();
        let settings = MarkdAiSettings::load();
        let enabled = settings.workspace_index.is_enabled_for(&root);
        {
            let ui = &mut self.workspace_search;
            ui.open = true;
            ui.root = Some(root);
            ui.confirm_enable = !enabled;
            ui.error = None;
            ui.notice = None;
            ui.searched = false;
            ui.hits.clear();
            if !enabled {
                ui.indexed_documents = 0;
                ui.last_indexed_at = None;
            }
        }
        if enabled {
            self.refresh_workspace_search_stats();
        }
    }

    fn refresh_workspace_search_stats(&mut self) {
        let Some(root) = self.workspace_search.root.clone() else {
            return;
        };
        let settings = MarkdAiSettings::load();
        let stats_or_err = match self.workspace_index_for(&root, &settings) {
            Some(index) => Some(index.stats()),
            None => None,
        };
        let ui = &mut self.workspace_search;
        match stats_or_err {
            Some(Ok(stats)) => {
                ui.indexed_documents = stats.indexed_documents;
                ui.last_indexed_at = stats.last_indexed_at;
                ui.error = None;
            }
            Some(Err(err)) => ui.error = Some(format!("读取索引状态失败：{err}")),
            None => {
                ui.indexed_documents = 0;
                ui.last_indexed_at = None;
            }
        }
    }

    /// 确认启用当前工作区的本地索引并完成首次全量构建。
    pub(super) fn enable_workspace_index(&mut self, root: &Path) -> Result<(), String> {
        let mut settings = MarkdAiSettings::load();
        settings.workspace_index.set_enabled_for(root, true);
        let index = WorkspaceIndex::new(root, settings.workspace_index.excluded.clone())?;
        let stats = index.rebuild()?;
        settings.save_files()?;
        let ui = &mut self.workspace_search;
        ui.confirm_enable = false;
        ui.indexed_documents = stats.indexed_documents;
        ui.last_indexed_at = stats.last_indexed_at;
        ui.error = None;
        ui.notice = Some(format!(
            "已启用当前工作区索引：共索引 {} 篇笔记（仅保存在用户目录）",
            stats.indexed_documents
        ));
        Ok(())
    }

    /// 重建或清除设置窗口里的工作区索引（不改变开关状态）。
    pub(super) fn rebuild_workspace_index_with(
        &mut self,
        root: &Path,
        excluded: &[String],
    ) -> Result<markd_core_index::IndexStats, String> {
        let index = WorkspaceIndex::new(root, excluded.to_vec())?;
        index.rebuild()
    }

    pub(super) fn clear_workspace_index_with(&mut self, root: &Path) -> Result<(), String> {
        let settings = MarkdAiSettings::load();
        let index = if settings.workspace_index.is_enabled_for(root) {
            WorkspaceIndex::new(root, settings.workspace_index.excluded.clone())?
        } else {
            WorkspaceIndex::new(root, Vec::new())?
        };
        index.clear()
    }

    fn run_workspace_search(&mut self) {
        let Some(root) = self.workspace_search.root.clone() else {
            return;
        };
        let query = self.workspace_search.query.trim().to_string();
        if query.is_empty() {
            let ui = &mut self.workspace_search;
            ui.error = Some("请输入要检索的关键词".into());
            ui.hits.clear();
            ui.searched = false;
            return;
        }
        let settings = MarkdAiSettings::load();
        let Some(index) = self.workspace_index_for(&root, &settings) else {
            self.workspace_search.error = Some("当前工作区索引尚未启用".into());
            return;
        };
        if !index.exists() {
            if let Err(err) = index.rebuild() {
                self.workspace_search.error = Some(format!("构建索引失败：{err}"));
                return;
            }
        }
        let path_glob = {
            let g = self.workspace_search.path_glob.trim().to_string();
            (!g.is_empty()).then_some(g)
        };
        let tag = {
            let t = self.workspace_search.tag.trim().to_string();
            (!t.is_empty()).then_some(t)
        };
        let indexed_documents = index
            .stats()
            .map(|s| s.indexed_documents)
            .unwrap_or(self.workspace_search.indexed_documents);
        let result = index.search(&query, 12, path_glob.as_deref(), tag.as_deref());
        let ui = &mut self.workspace_search;
        ui.indexed_documents = indexed_documents;
        ui.searched = true;
        match result {
            Ok(hits) => {
                ui.error = None;
                ui.hits = hits
                    .into_iter()
                    .map(|h| WorkspaceSearchHit {
                        path: h.path,
                        title: h.title,
                        heading: h.heading,
                        line: h.line,
                        char_start: h.char_start,
                        snippet: h
                            .snippet
                            .chars()
                            .take(markd_core_index::MAX_SNIPPET_CHARS)
                            .collect(),
                        score: h.score,
                        updated_at: h.updated_at,
                    })
                    .collect();
            }
            Err(err) => {
                ui.hits.clear();
                ui.error = Some(format!("检索失败：{err}"));
            }
        }
    }

    /// 打开检索命中并定位到命中章节所在块（行号兜底）。
    pub(super) fn open_workspace_search_hit(&mut self, hit: &WorkspaceSearchHit) {
        let root = self
            .workspace_search
            .root
            .clone()
            .unwrap_or_else(|| self.workspace_root());
        let path = {
            let p = PathBuf::from(&hit.path);
            if p.is_absolute() { p } else { root.join(p) }
        };
        self.workspace_search.open = false;
        self.open_file(path);
        let mut byte_acc = 0usize;
        let mut found: Option<usize> = None;
        for (idx, block) in self.doc.blocks.iter().enumerate() {
            let src = block.source();
            let chars = src.chars().count();
            if hit.char_start >= byte_acc && hit.char_start <= byte_acc + chars {
                found = Some(idx);
                break;
            }
            byte_acc += chars + 1;
        }
        if found.is_none() && hit.line > 0 {
            let mut line = 1usize;
            for (idx, block) in self.doc.blocks.iter().enumerate() {
                let lines = block.source().matches('\n').count() + 1;
                if hit.line < line + lines {
                    found = Some(idx);
                    break;
                }
                line += lines;
            }
        }
        if let Some(block) = found {
            self.jump_to_block(block);
        }
        self.status = format!("已打开检索结果：{}", hit.path);
    }

    /// 绘制工作区检索浮层（首次启用确认卡 / 检索与结果列表）。
    pub(super) fn show_workspace_search_window(&mut self, ctx: &egui::Context) {
        if !self.workspace_search.open {
            return;
        }
        let theme = self.theme.clone();
        let mut open = true;
        let mut confirm_clicked = false;
        let mut cancel_confirm = false;
        let mut search_clicked = false;
        let mut clicked_hit: Option<WorkspaceSearchHit> = None;
        let root = self
            .workspace_search
            .root
            .clone()
            .unwrap_or_else(|| self.workspace_root());
        let ui_state = &mut self.workspace_search;
        egui::Window::new("工作区笔记检索")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .default_height(520.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if ui_state.confirm_enable {
                    ui.label(
                        egui::RichText::new("启用当前工作区的本地索引？")
                            .size(14.0)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(format!("工作区：{}", root.display()));
                    ui.label(
                        "索引仅保存在当前用户目录（~/.markd/agent/workspace-index），不会写入工作区，也不会上传；\n会跳过 .gitignore / .markdignore 排除的路径、隐藏目录与超过 2 MB 的文件。",
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("启用并建立索引").clicked() {
                            confirm_clicked = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel_confirm = true;
                        }
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(format!("工作区：{}", root.display()));
                    ui.label(
                        egui::RichText::new(format!(
                            "已索引 {} 篇{}",
                            ui_state.indexed_documents,
                            ui_state
                                .last_indexed_at
                                .as_ref()
                                .map(|t| format!(" · 最近索引 {t}"))
                                .unwrap_or_default()
                        ))
                        .size(11.5)
                        .color(theme.dim),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut ui_state.query)
                            .hint_text("输入关键词，例如：冒泡排序")
                            .desired_width(260.0),
                    );
                    if ui.button("检索").clicked()
                        || (resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        search_clicked = true;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.path_glob)
                            .hint_text("路径 glob（可选）")
                            .desired_width(130.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.tag)
                            .hint_text("标签（可选）")
                            .desired_width(100.0),
                    );
                });
                if let Some(err) = &ui_state.error {
                    ui.label(
                        egui::RichText::new(err)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(210, 70, 70)),
                    );
                }
                if let Some(notice) = &ui_state.notice {
                    ui.label(
                        egui::RichText::new(notice)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(34, 150, 94)),
                    );
                }
                ui.separator();
                if ui_state.hits.is_empty() {
                    if ui_state.searched {
                        ui.label(
                            egui::RichText::new("没有找到相关笔记，可尝试更短的关键词或调整路径/标签过滤。")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("输入关键词后回车，在当前工作区的本地索引中查找相关笔记。")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    }
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(340.0)
                        .show(ui, |ui| {
                            for hit in &ui_state.hits {
                                let resp = ui.push_id(
                                    ("ws-hit", hit.path.as_str(), hit.line),
                                    |ui| {
                                        egui::Frame::group(ui.style()).show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            let title = if hit.title.trim().is_empty() {
                                                hit.path.clone()
                                            } else {
                                                hit.title.clone()
                                            };
                                            let heading = if hit.heading.trim().is_empty() {
                                                String::new()
                                            } else {
                                                format!(" · {}", hit.heading)
                                            };
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        egui::RichText::new(format!(
                                                            "{title}{heading}"
                                                        ))
                                                        .strong(),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                )
                                                .clicked()
                                            {
                                                clicked_hit = Some(hit.clone());
                                            }
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        egui::RichText::new(format!(
                                                            "{}:{} · {}",
                                                            hit.path, hit.line, hit.updated_at
                                                        ))
                                                        .size(11.0)
                                                        .color(theme.dim),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                )
                                                .clicked()
                                            {
                                                clicked_hit = Some(hit.clone());
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&hit.snippet).size(12.0),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    },
                                );
                                let _ = resp;
                            }
                        });
                }
            });
        if confirm_clicked {
            match self.enable_workspace_index(&root) {
                Ok(()) => {
                    self.status = "已启用本地工作区索引".into();
                }
                Err(err) => {
                    self.workspace_search.confirm_enable = true;
                    self.workspace_search.error = Some(format!("启用索引失败：{err}"));
                }
            }
        }
        if cancel_confirm {
            self.workspace_search.open = false;
            self.workspace_search.confirm_enable = false;
        }
        if search_clicked {
            self.run_workspace_search();
        }
        if let Some(hit) = clicked_hit {
            self.open_workspace_search_hit(&hit);
        }
        if !open {
            self.workspace_search.open = false;
        }
    }

    /// 设置窗口里「工作区索引」分区的状态摘要：返回 (是否启用, 文档数, 索引大小, 最后索引时间)。
    pub(super) fn workspace_index_settings_summary(
        root: &Path,
        settings: &WorkspaceIndexSettings,
    ) -> (bool, usize, u64, Option<String>) {
        let enabled = settings.is_enabled_for(root);
        let Ok(index) = WorkspaceIndex::new(root, settings.excluded.clone()) else {
            return (enabled, 0, 0, None);
        };
        match index.stats() {
            Ok(stats) => (
                enabled,
                stats.indexed_documents,
                stats.size_bytes,
                stats.last_indexed_at,
            ),
            Err(_) => (enabled, 0, 0, None),
        }
    }
}
