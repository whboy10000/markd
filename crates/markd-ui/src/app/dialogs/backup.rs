//! 「备份恢复」窗口：本地版本历史、内容预览与恢复到编辑器缓冲区。
//!
//! 设计约束（见《Markdown编辑器本地备份与恢复_设计规格》）：
//! - 只读展示 `markd-core-backup` 的 `list_versions` / `restore_text`；
//! - 恢复不直接写磁盘源文件，只把内容交回编辑器，保存后才生成新版本；
//! - 所有颜色、圆角、悬停态跟随当前浅色 / 深色主题。

use super::*;
use crate::app::paint::{lerp_color, paint_gradient_rounded};
use egui::{CornerRadius, Margin, Stroke};
use markd_core::backup::{SaveOutcome, VersionKind, VersionMeta, Versioning, doc_key_for_path};

/// 恢复动作：用户点击「恢复到编辑器」后交给窗口壳层写回缓冲区。
pub(crate) struct RestoreRequest {
    pub version_no: u32,
    pub content: String,
}

/// 备份恢复弹窗状态。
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
    /// 无标题栏窗口被拖动后的左上角位置；`None` 表示居中锚定。
    pos: Option<egui::Pos2>,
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
            pos: None,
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
    /// 窗口正打开当前文档时顺带刷新列表；备份失败不阻塞文档保存，只保留错误供窗口展示。
    pub(crate) fn record_saved(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        self.ensure_store()?;
        let key = doc_key_for_path(path);
        let Some(store) = self.store.as_mut() else {
            return Ok(());
        };
        match store.save_new_version(&key, content.as_bytes()) {
            Ok(SaveOutcome::Saved(_)) | Ok(SaveOutcome::AlreadySaved) => {
                self.last_error = None;
                if self.open && self.loaded_path.as_deref() == Some(path) {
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
        match store.save_new_version(&key, content.as_bytes()) {
            Ok(SaveOutcome::Saved(_)) => {
                self.last_error = None;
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
        if self.ensure_store().is_ok()
            && let Some(store) = self.store.as_mut()
            && let Err(e) = store.prune_older_than_days(days)
        {
            self.last_error = Some(format!("清理过期备份失败：{e}"));
        }
    }

    /// 命令入口：打开窗口并加载当前文档的版本列表（不主动生成快照）。
    pub(crate) fn open_for_doc(&mut self, doc: &Document) {
        self.open = true;
        self.pos = None;
        let path = doc.path.clone();
        if let Err(msg) = self.ensure_store() {
            self.loaded_path = path.clone();
            self.doc_key = path.as_deref().map(doc_key_for_path);
            self.versions.clear();
            self.selected = None;
            self.preview = None;
            self.preview_for = None;
            self.preview_error = Some(msg);
            return;
        }
        self.refresh(path.as_deref());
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
        // 自动保存刷新同一文档时保留用户正在查看的版本，避免预览突然跳到最新版本。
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

    fn select(&mut self, version_no: u32) {
        if self.selected == Some(version_no)
            && (self.preview_for == Some(version_no) || self.preview_error.is_some())
        {
            return;
        }
        self.selected = Some(version_no);
        self.load_preview(version_no);
    }

    /// 绘制窗口；返回 `Some` 表示用户确认恢复。
    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        backup_interval_mins: &mut u64,
    ) -> Option<RestoreRequest> {
        if !self.open {
            return None;
        }
        let pal = BackupPalette::from_theme(theme);
        let mut close_clicked = false;
        let mut select = None;
        let mut restore = false;
        let mut retry_store = false;
        let mut refresh_clicked = false;
        let mut window_drag = egui::Vec2::ZERO;

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close_clicked = true;
        }

        let frame = egui::Frame::new()
            .fill(pal.card_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(0))
            .shadow(egui::epaint::Shadow {
                offset: [0, 14],
                blur: 44,
                spread: 0,
                color: pal.shadow,
            });

        let mut window = egui::Window::new("备份恢复")
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(640.0, 440.0))
            .min_size(egui::vec2(600.0, 360.0))
            .max_size(egui::vec2(820.0, 640.0))
            .fade_in(false)
            .frame(frame);
        window = if let Some(pos) = self.pos {
            window.current_pos(pos)
        } else {
            window.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        };

        let window_resp = window.show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            // ---------------- 自定义标题区（可拖动） ----------------
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 12,
                    top: 9,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let interval_w = 168.0;
                        let refresh_w = 60.0;
                        let close_w = 28.0;
                        let right_w = interval_w + 6.0 + refresh_w + 6.0 + close_w;
                        let drag_w = (ui.available_width().min(820.0) - right_w).max(200.0);
                        let (drag_rect, drag_resp) = ui.allocate_exact_size(
                            egui::vec2(drag_w, 38.0),
                            egui::Sense::click_and_drag(),
                        );
                        if drag_resp.dragged() {
                            window_drag += drag_resp.drag_delta();
                        }
                        let _ = drag_resp
                            .on_hover_cursor(egui::CursorIcon::Grab)
                            .on_hover_text("按住拖动窗口");

                        let mut left_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(drag_rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        left_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        // macOS 窗口使用全尺寸内容视图，系统红绿灯浮在窗口左上角。
                        // 标题栏自身左内边距只有 16px，图标和标题会被红绿灯压住；
                        // 这里再向右让出 62px（总距离 ≈ 78px，与主窗口标题栏一致），
                        // 把图标、主标题和副标题整体推到红绿灯右侧。
                        if cfg!(target_os = "macos") {
                            left_ui.add_space(62.0);
                        }
                        let (icon_rect, _) = left_ui
                            .allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                        paint_backup_icon_box(left_ui.painter(), icon_rect, &pal);
                        left_ui.add_space(10.0);
                        left_ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(
                                RichText::new("备份恢复")
                                    .size(17.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.label(
                                RichText::new("本地版本备份 · 恢复不覆盖磁盘文件")
                                    .size(10.8)
                                    .color(pal.dim),
                            )
                            .on_hover_text("恢复只写入编辑器，不会覆盖磁盘文件");
                        });

                        ui.add_space(6.0);
                        if paint_backup_interval_control(
                            ui,
                            &pal,
                            backup_interval_mins,
                            interval_w,
                            28.0,
                        ) {
                            ctx.request_repaint();
                        }
                        ui.add_space(6.0);
                        if paint_refresh_button(
                            ui,
                            &pal,
                            refresh_w,
                            28.0,
                            self.loaded_path.is_some(),
                        ) {
                            refresh_clicked = true;
                        }
                        ui.add_space(6.0);
                        if paint_close_button(ui, &pal, close_w) {
                            close_clicked = true;
                        }
                    });
                });
            paint_hline(ui, pal.border);

            // ---------------- 内容区 ----------------
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 11,
                    bottom: 13,
                })
                .show(ui, |ui| {
                    self.paint_body(ui, &pal, &mut select, &mut restore, &mut retry_store);
                });
        });

        if let Some(resp) = window_resp
            && window_drag != egui::Vec2::ZERO
        {
            self.pos = Some(resp.response.rect.min + window_drag);
            ctx.request_repaint();
        }
        if close_clicked {
            self.open = false;
        }
        if refresh_clicked {
            let path = self.loaded_path.clone();
            self.refresh(path.as_deref());
        }
        if retry_store {
            self.store = None;
            self.store_error = None;
            self.last_error = None;
            let path = self.loaded_path.clone();
            if self.ensure_store().is_ok() {
                self.refresh(path.as_deref());
            }
        }
        if let Some(no) = select {
            self.select(no);
        }

        // 点击恢复时只接受已经加载完成、且与当前选中版本一致的预览内容。
        if restore && self.preview_for == self.selected {
            if let (Some(version_no), Some(content)) = (self.selected, self.preview.clone()) {
                return Some(RestoreRequest {
                    version_no,
                    content,
                });
            }
        }
        None
    }

    fn paint_body(
        &mut self,
        ui: &mut egui::Ui,
        pal: &BackupPalette,
        select: &mut Option<u32>,
        restore: &mut bool,
        retry_store: &mut bool,
    ) {
        // 版本库打开失败
        if let Some(err) = self.store_error.clone() {
            self.paint_store_error(ui, pal, &err, retry_store);
            return;
        }

        // 当前文档没保存到磁盘
        if self.doc_key.is_none() {
            self.paint_empty(
                ui,
                pal,
                "当前文档尚未保存到磁盘",
                "保存文件后会自动开始留存历史版本，每次保存都会生成可回溯版本。",
            );
            return;
        }

        // 统计概览
        self.paint_summary_card(ui, pal);
        if let Some(err) = self.last_error.clone() {
            ui.add_space(6.0);
            paint_error_banner(ui, pal, &err);
        }
        ui.add_space(9.0);

        if self.versions.is_empty() {
            self.paint_empty(
                ui,
                pal,
                "还没有历史版本",
                "下一次保存时会自动生成第一个版本，之后可以在这里查看和恢复。",
            );
            return;
        }

        let columns_h = ui.available_height().max(200.0);
        let left_w = 248.0;
        let gap = 10.0;
        let right_w = (ui.available_width() - left_w - gap).max(280.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, columns_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(egui::vec2(left_w, columns_h));
                    self.paint_version_list(ui, pal, columns_h, select);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, columns_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(egui::vec2(right_w, columns_h));
                    self.paint_preview_panel(ui, pal, columns_h, restore);
                },
            );
        });
    }

    fn paint_summary_card(&self, ui: &mut egui::Ui, pal: &BackupPalette) {
        let count = self.versions.len();
        let total_raw: u64 = self.versions.iter().map(|v| v.raw_size).sum();
        let total_stored: u64 = self.versions.iter().map(|v| v.stored_size).sum();
        let saved_pct = if total_raw > 0 {
            ((total_raw.saturating_sub(total_stored)) as f64 / total_raw as f64 * 100.0).round()
                as u32
        } else {
            0
        };
        let file_name = self
            .loaded_path
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "未命名".to_string());

        egui::Frame::new()
            .fill(pal.panel_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    paint_doc_icon_box(ui.painter(), icon_rect, pal);
                    ui.add_space(9.0);
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 120.0).max(150.0));
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(file_name).size(12.5).strong().color(pal.text),
                            )
                            .truncate(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "本地历史 · 共 {count} 个版本 · 原始 {} · 实际占用 {}",
                                format_bytes(total_raw),
                                format_bytes(total_stored)
                            ))
                            .size(10.8)
                            .color(pal.dim),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if count > 0 {
                            paint_stat_pill(
                                ui,
                                pal,
                                &format!("节省 {saved_pct}%"),
                                pal.accent,
                                true,
                            );
                        } else {
                            paint_stat_pill(ui, pal, "暂无版本", pal.dim, false);
                        }
                    });
                });
            });
    }

    fn paint_version_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &BackupPalette,
        columns_h: f32,
        select: &mut Option<u32>,
    ) {
        egui::Frame::new()
            .fill(pal.panel_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(
                    ui.available_width(),
                    (columns_h - 16.0).max(120.0),
                ));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("历史版本")
                            .size(12.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        paint_count_pill(ui, pal, self.versions.len());
                    });
                });
                ui.add_space(6.0);
                let list_h = ui.available_height().max(90.0);
                egui::ScrollArea::vertical()
                    .id_salt("backup_version_list")
                    .auto_shrink([false, false])
                    .max_height(list_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for meta in &self.versions {
                            let row = paint_version_row(
                                ui,
                                pal,
                                meta,
                                self.selected == Some(meta.version_no),
                            );
                            if row.clicked() {
                                *select = Some(meta.version_no);
                            }
                        }
                        ui.add_space(2.0);
                    });
            });
    }

    fn paint_preview_panel(
        &self,
        ui: &mut egui::Ui,
        pal: &BackupPalette,
        columns_h: f32,
        restore: &mut bool,
    ) {
        egui::Frame::new()
            .fill(pal.panel_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(
                    ui.available_width(),
                    (columns_h - 24.0).max(120.0),
                ));
                let selected_meta = self
                    .selected
                    .and_then(|no| self.versions.iter().find(|v| v.version_no == no))
                    .cloned();
                let Some(meta) = selected_meta else {
                    paint_empty_inline(
                        ui,
                        pal,
                        "选择一个版本查看预览",
                        "左侧列出了这篇文档的全部历史版本。",
                    );
                    return;
                };

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("版本 #{} 预览", meta.version_no))
                            .size(14.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(6.0);
                    paint_kind_badge(ui, pal, meta.kind);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        paint_stat_pill(ui, pal, "只读预览", pal.dim, false);
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    paint_meta_chip(ui, pal, &format_timestamp(meta.timestamp));
                    paint_meta_chip(ui, pal, &format!("原始 {}", format_bytes(meta.raw_size)));
                    paint_meta_chip(ui, pal, &format!("占用 {}", format_bytes(meta.stored_size)));
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("SHA-256  {}", short_hash(&meta.content_hash)))
                        .size(10.8)
                        .monospace()
                        .color(pal.dim),
                );
                ui.add_space(7.0);

                let footer_h = 34.0;
                let preview_h = (ui.available_height() - footer_h - 6.0).max(100.0);
                egui::Frame::new()
                    .fill(pal.preview_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        let inner_h = (preview_h - 16.0).max(56.0);
                        ui.set_min_size(egui::vec2(ui.available_width(), inner_h));
                        match (&self.preview, &self.preview_error, self.preview_for) {
                            (Some(text), _, Some(no)) if no == meta.version_no => {
                                egui::ScrollArea::both()
                                    .id_salt("backup_preview_scroll")
                                    .auto_shrink([false, false])
                                    .max_height(inner_h)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(text.as_str())
                                                    .size(12.5)
                                                    .color(pal.text),
                                            )
                                            .selectable(true)
                                            .wrap_mode(egui::TextWrapMode::Wrap),
                                        );
                                    });
                            }
                            (_, Some(err), _) => {
                                ui.vertical_centered(|ui| {
                                    ui.add_space((inner_h - 44.0).max(0.0) * 0.35);
                                    let (badge_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(20.0, 20.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_warning_badge(ui.painter(), badge_rect.center(), pal);
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(err).size(12.5).color(pal.danger));
                                });
                            }
                            _ => {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), inner_h),
                                    egui::Sense::hover(),
                                );
                                paint_spinner(
                                    ui.ctx(),
                                    ui.painter(),
                                    egui::pos2(rect.center().x, rect.center().y - 10.0),
                                    pal,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.center().y + 18.0),
                                    egui::Align2::CENTER_CENTER,
                                    "正在读取版本内容…",
                                    egui::FontId::proportional(12.5),
                                    pal.dim,
                                );
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (sh_rect, _) =
                        ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    paint_guard_icon(ui.painter(), sh_rect, pal);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("恢复仅写入编辑器，不会覆盖磁盘文件。")
                            .size(11.0)
                            .color(pal.dim),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_restore =
                            self.preview_for == self.selected && self.preview.is_some();
                        if paint_primary_button(
                            ui,
                            pal,
                            "恢复到编辑器",
                            132.0,
                            34.0,
                            can_restore,
                            true,
                        ) {
                            *restore = true;
                        }
                    });
                });
            });
    }

    fn paint_store_error(
        &self,
        ui: &mut egui::Ui,
        pal: &BackupPalette,
        err: &str,
        retry_store: &mut bool,
    ) {
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(pal.panel_bg)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(13))
                .inner_margin(Margin::symmetric(24, 18))
                .show(ui, |ui| {
                    ui.set_min_width(320.0);
                    ui.vertical_centered(|ui| {
                        paint_error_badge(ui, pal);
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("本地版本库暂时不可用")
                                .size(15.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.0).color(pal.dim));
                        ui.add_space(14.0);
                        if paint_primary_button(ui, pal, "重试", 92.0, 34.0, true, false) {
                            *retry_store = true;
                        }
                    });
                });
        });
    }

    fn paint_empty(&self, ui: &mut egui::Ui, pal: &BackupPalette, title: &str, hint: &str) {
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(pal.panel_bg)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(13))
                .inner_margin(Margin::symmetric(24, 18))
                .show(ui, |ui| {
                    ui.set_min_width(320.0);
                    ui.vertical_centered(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(46.0, 46.0), egui::Sense::hover());
                        paint_empty_icon_box(ui.painter(), rect, pal);
                        ui.add_space(10.0);
                        ui.label(RichText::new(title).size(14.5).strong().color(pal.text));
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(RichText::new(hint).size(12.0).color(pal.dim))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
                });
        });
    }
}

// ============================================================ 主题化弹窗组件

/// 备份恢复弹窗配色：全部从当前 `Theme` 派生，跟随浅色 / 深色与自定义主题色。
struct BackupPalette {
    dark: bool,
    card_bg: Color32,
    panel_bg: Color32,
    row_bg: Color32,
    preview_bg: Color32,
    border: Color32,
    text: Color32,
    dim: Color32,
    accent: Color32,
    accent2: Color32,
    soft: Color32,
    danger: Color32,
    shadow: Color32,
}

impl BackupPalette {
    fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let accent = theme.brand_purple();
        let accent2 = theme.brand_purple2();
        let panel_bg = if dark {
            lerp_color(theme.bg, Color32::WHITE, 0.045)
        } else {
            lerp_color(theme.bg, theme.panel, 0.55)
        };
        let row_bg = if dark {
            lerp_color(panel_bg, Color32::WHITE, 0.04)
        } else {
            Color32::WHITE
        };
        let preview_bg = if dark {
            lerp_color(theme.bg, Color32::BLACK, 0.15)
        } else {
            Color32::WHITE
        };
        // 次要文字略向正文色收一点，小字号下更清楚，同时保留层次感。
        let dim = lerp_color(theme.dim, theme.text, if dark { 0.10 } else { 0.14 });
        let danger = if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let tint =
            |alpha: u8| Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
        Self {
            dark,
            card_bg: theme.bg,
            panel_bg,
            row_bg,
            preview_bg,
            border: theme.border,
            text: theme.text,
            dim,
            accent,
            accent2,
            soft: tint(if dark { 48 } else { 24 }),
            danger,
            shadow: Color32::from_black_alpha(if dark { 120 } else { 34 }),
        }
    }
}

fn paint_hline(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

/// 历史版本 / 恢复图标：逆时针回转箭头 + 时钟指针。
fn paint_history_glyph(p: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let r = size * 0.30;
    let stroke = Stroke::new((size * 0.085).max(1.5), color);
    let n = 30;
    let start = -0.40_f32 * std::f32::consts::PI;
    let sweep = 1.72_f32 * std::f32::consts::PI;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = start + sweep * i as f32 / n as f32;
        pts.push(egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    p.add(egui::Shape::line(pts.clone(), stroke));
    // 箭头落在弧线起点（左上方）
    let tip = pts[0];
    let a = start;
    let tangent = egui::vec2(-a.sin(), a.cos());
    let normal = egui::vec2(a.cos(), a.sin());
    let back = tangent * size * 0.14;
    let wing = normal * size * 0.11;
    p.line_segment([tip, tip - back + wing], stroke);
    p.line_segment([tip, tip - back - wing], stroke);
    // 时钟指针
    p.line_segment([center, egui::pos2(center.x, center.y - r * 0.55)], stroke);
    p.line_segment(
        [center, egui::pos2(center.x + r * 0.40, center.y + r * 0.18)],
        stroke,
    );
}

fn paint_backup_icon_box(p: &egui::Painter, rect: egui::Rect, pal: &BackupPalette) {
    p.rect_filled(rect, CornerRadius::same(12), pal.soft);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, lerp_color(pal.border, pal.accent, 0.25)),
        egui::StrokeKind::Inside,
    );
    paint_history_glyph(p, rect.center(), rect.width() * 0.58, pal.accent);
}

fn paint_doc_icon_box(p: &egui::Painter, rect: egui::Rect, pal: &BackupPalette) {
    p.rect_filled(rect, CornerRadius::same(9), pal.soft);
    let c = rect.center();
    let w = rect.width() * 0.36;
    let h = rect.height() * 0.46;
    let doc = egui::Rect::from_center_size(c, egui::vec2(w, h));
    p.rect_stroke(
        doc,
        CornerRadius::same(2),
        Stroke::new(1.5, pal.accent),
        egui::StrokeKind::Inside,
    );
    for i in 0..2 {
        let y = doc.top() + h * (0.38 + 0.22 * i as f32);
        p.line_segment(
            [
                egui::pos2(doc.left() + w * 0.22, y),
                egui::pos2(doc.right() - w * 0.22, y),
            ],
            Stroke::new(1.2, pal.accent),
        );
    }
}

fn paint_empty_icon_box(p: &egui::Painter, rect: egui::Rect, pal: &BackupPalette) {
    p.rect_filled(rect, CornerRadius::same(14), pal.soft);
    paint_history_glyph(p, rect.center(), rect.width() * 0.56, pal.accent);
}

fn paint_guard_icon(p: &egui::Painter, rect: egui::Rect, pal: &BackupPalette) {
    let c = rect.center();
    let color = lerp_color(pal.dim, pal.accent, 0.35);
    let w = rect.width() * 0.78;
    let h = rect.height() * 0.86;
    let pts = vec![
        egui::pos2(c.x, c.y - h * 0.5),
        egui::pos2(c.x + w * 0.5, c.y - h * 0.32),
        egui::pos2(c.x + w * 0.46, c.y + h * 0.08),
        egui::pos2(c.x, c.y + h * 0.5),
        egui::pos2(c.x - w * 0.46, c.y + h * 0.08),
        egui::pos2(c.x - w * 0.5, c.y - h * 0.32),
    ];
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.3, color)));
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.18, c.y - h * 0.02),
            egui::pos2(c.x - w * 0.02, c.y + h * 0.14),
        ],
        Stroke::new(1.3, color),
    );
    p.line_segment(
        [
            egui::pos2(c.x - w * 0.02, c.y + h * 0.14),
            egui::pos2(c.x + w * 0.22, c.y - h * 0.16),
        ],
        Stroke::new(1.3, color),
    );
}

fn paint_refresh_glyph(p: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    let stroke = Stroke::new(1.5, color);
    let n = 22;
    let start = -0.35_f32 * std::f32::consts::PI;
    let sweep = 1.55_f32 * std::f32::consts::PI;
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = start + sweep * i as f32 / n as f32;
            egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r)
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
    let tip = egui::pos2(center.x + start.cos() * r, center.y + start.sin() * r);
    p.line_segment([tip, tip + egui::vec2(-size * 0.12, -size * 0.06)], stroke);
    p.line_segment([tip, tip + egui::vec2(-size * 0.02, size * 0.14)], stroke);
}

fn paint_refresh_button(
    ui: &mut egui::Ui,
    pal: &BackupPalette,
    width: f32,
    height: f32,
    enabled: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, height),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let id = resp.id;
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(id.with("hover"), resp.hovered() && enabled, 0.14);
    let press_t = ui.ctx().animate_bool_with_time(
        id.with("press"),
        resp.is_pointer_button_down_on() && enabled,
        0.08,
    );
    let draw_rect = rect.translate(egui::vec2(0.0, 0.7 * press_t));
    let fill = if enabled {
        lerp_color(pal.row_bg, pal.soft, 0.25 + 0.65 * hover_t)
    } else {
        lerp_color(pal.panel_bg, pal.border, 0.12)
    };
    let stroke_col = if enabled {
        lerp_color(pal.border, pal.accent, 0.55 * hover_t)
    } else {
        pal.border
    };
    let p = ui.painter();
    p.rect_filled(draw_rect, CornerRadius::same(9), fill);
    p.rect_stroke(
        draw_rect,
        CornerRadius::same(9),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );
    let fg = if enabled {
        lerp_color(pal.text, pal.accent, hover_t * 0.75)
    } else {
        pal.dim
    };
    let icon_c = egui::pos2(draw_rect.left() + 18.0, draw_rect.center().y);
    paint_refresh_glyph(p, icon_c, 15.0, fg);
    p.text(
        egui::pos2(icon_c.x + 12.0, draw_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "刷新",
        egui::FontId::proportional(12.5),
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("重新读取当前文档的历史版本")
            .clicked()
    } else {
        false
    }
}

/// 标题区的自动备份间隔步进控件：`自动备份 [−] 每 5 分钟 [+]`。
/// 0 表示关闭定时备份；每次加减按 5 分钟调整，范围 0–120 分钟。
fn paint_backup_interval_control(
    ui: &mut egui::Ui,
    pal: &BackupPalette,
    value: &mut u64,
    width: f32,
    height: f32,
) -> bool {
    let (rect, hover_resp) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let cy = rect.center().y;
    let p = ui.painter().clone();
    p.rect_filled(
        rect,
        CornerRadius::same(9),
        lerp_color(pal.panel_bg, pal.row_bg, 0.35),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(rect.left() + 9.0, cy),
        egui::Align2::LEFT_CENTER,
        "自动备份",
        egui::FontId::proportional(10.5),
        pal.dim,
    );

    let plus_rect =
        egui::Rect::from_center_size(egui::pos2(rect.right() - 15.0, cy), egui::vec2(20.0, 20.0));
    let value_rect = egui::Rect::from_min_max(
        egui::pos2(plus_rect.left() - 60.0, rect.top() + 3.0),
        egui::pos2(plus_rect.left() - 4.0, rect.bottom() - 3.0),
    );
    let minus_rect = egui::Rect::from_center_size(
        egui::pos2(value_rect.left() - 11.0, cy),
        egui::vec2(20.0, 20.0),
    );
    let minus_resp = ui.interact(
        minus_rect,
        ui.make_persistent_id("backup_interval_minus"),
        egui::Sense::click(),
    );
    let plus_resp = ui.interact(
        plus_rect,
        ui.make_persistent_id("backup_interval_plus"),
        egui::Sense::click(),
    );

    let cur = (*value).min(719);
    let text = if cur == 0 {
        "关闭".to_string()
    } else {
        format!("每 {cur} 分钟")
    };
    p.text(
        value_rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(10.8),
        if cur == 0 { pal.dim } else { pal.accent },
    );

    let mut changed = false;
    for (btn_rect, resp, glyph, enabled, delta) in [
        (minus_rect, &minus_resp, "−", cur > 0, -1_i32),
        (plus_rect, &plus_resp, "+", cur < 719, 1_i32),
    ] {
        let hovered = enabled && resp.hovered();
        if hovered {
            p.rect_filled(btn_rect, CornerRadius::same(6), pal.soft);
        }
        let color = if !enabled {
            pal.dim.gamma_multiply(0.38)
        } else if hovered {
            pal.accent
        } else {
            pal.dim
        };
        p.text(
            btn_rect.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(14.0),
            color,
        );
        if enabled && resp.clicked() {
            let next = if delta > 0 {
                (((cur / 5) + 1) * 5).min(120)
            } else {
                cur.saturating_sub(5)
            };
            if next != cur {
                *value = next;
                changed = true;
            }
        }
        if hovered {
            resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    let _ = hover_resp.on_hover_text(
        "自动备份间隔：每隔多久把当前文档记入本地版本库；关闭后手动保存仍会立即生成版本",
    );
    changed
}

fn paint_close_button(ui: &mut egui::Ui, pal: &BackupPalette, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    let id = resp.id;
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), resp.hovered(), 0.14);
    let draw_rect = rect.translate(egui::vec2(
        0.0,
        0.7 * resp.is_pointer_button_down_on() as i32 as f32,
    ));
    let p = ui.painter();
    if hover_t > 0.01 {
        p.rect_filled(
            draw_rect,
            CornerRadius::same(9),
            lerp_color(Color32::TRANSPARENT, pal.soft, hover_t),
        );
    }
    let c = draw_rect.center();
    let col = lerp_color(pal.dim, pal.accent, hover_t * 0.8);
    let stroke = Stroke::new(1.6, col);
    let d = 5.0;
    p.line_segment(
        [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
        stroke,
    );
    p.line_segment(
        [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
        stroke,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("关闭（Esc）")
        .clicked()
}

fn paint_primary_button(
    ui: &mut egui::Ui,
    pal: &BackupPalette,
    label: &str,
    width: f32,
    height: f32,
    enabled: bool,
    restore_icon: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, height),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let id = resp.id;
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(id.with("hover"), resp.hovered() && enabled, 0.15);
    let press_t = ui.ctx().animate_bool_with_time(
        id.with("press"),
        resp.is_pointer_button_down_on() && enabled,
        0.08,
    );
    let lift = if enabled { 1.2 * hover_t } else { 0.0 };
    let draw_rect = rect
        .translate(egui::vec2(0.0, -lift + 0.8 * press_t))
        .shrink(0.5 * press_t);
    let p = ui.painter();
    if enabled {
        // 柔和主题色投影 + 悬停上浮
        let glow_a = (36.0 + 34.0 * hover_t) as u8;
        p.add(egui::Shape::Rect(
            egui::epaint::RectShape::filled(
                draw_rect.translate(egui::vec2(0.0, 4.0)),
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    glow_a,
                ),
            )
            .with_blur_width(10.0),
        ));
        let c0 = lerp_color(pal.accent, pal.accent2, 0.25 + 0.35 * hover_t);
        let c1 = lerp_color(pal.accent2, Color32::WHITE, 0.12 * hover_t);
        paint_gradient_rounded(p, draw_rect, 10, c0, c1);
    } else {
        p.rect_filled(
            draw_rect,
            CornerRadius::same(10),
            lerp_color(pal.panel_bg, pal.border, 0.16),
        );
        p.rect_stroke(
            draw_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
    }
    let fg = if enabled {
        Color32::WHITE
    } else {
        lerp_color(pal.dim, pal.border, 0.25)
    };
    let icon_w = if restore_icon { 18.0 } else { 0.0 };
    let galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(13.0), fg);
    let total_w = galley.size().x + icon_w;
    let left = draw_rect.center().x - total_w * 0.5;
    if restore_icon {
        paint_refresh_glyph(p, egui::pos2(left + 6.0, draw_rect.center().y), 14.0, fg);
    }
    p.galley(
        egui::pos2(left + icon_w, draw_rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("把选中版本写回编辑器缓冲区（不会覆盖磁盘文件）")
            .clicked()
    } else {
        false
    }
}

fn paint_stat_pill(
    ui: &mut egui::Ui,
    pal: &BackupPalette,
    label: &str,
    color: Color32,
    accent: bool,
) {
    let font = egui::FontId::proportional(10.8);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let w = galley.size().x + 18.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
    let bg = if accent {
        lerp_color(pal.row_bg, pal.accent, 0.12)
    } else {
        pal.row_bg
    };
    let stroke = if accent {
        lerp_color(pal.border, pal.accent, 0.25)
    } else {
        pal.border
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(11), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

fn paint_count_pill(ui: &mut egui::Ui, pal: &BackupPalette, n: usize) {
    let label = n.to_string();
    let font = egui::FontId::proportional(10.8);
    let galley = ui.painter().layout_no_wrap(label, font, pal.accent);
    let w = (galley.size().x + 16.0).max(24.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), pal.soft);
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        pal.accent,
    );
}

fn paint_meta_chip(ui: &mut egui::Ui, pal: &BackupPalette, label: &str) {
    let font = egui::FontId::proportional(10.8);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, pal.dim);
    let w = galley.size().x + 14.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 21.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), pal.row_bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0, lerp_color(pal.border, pal.row_bg, 0.25)),
        egui::StrokeKind::Inside,
    );
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        pal.dim,
    );
}

fn paint_error_banner(ui: &mut egui::Ui, pal: &BackupPalette, msg: &str) {
    let bg = lerp_color(pal.panel_bg, pal.danger, 0.09);
    let stroke = lerp_color(pal.border, pal.danger, 0.35);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                paint_warning_badge_at(ui.painter(), r.center(), 8.0, pal.danger);
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(RichText::new(msg).size(11.8).color(pal.danger))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
            });
        });
}

fn paint_warning_badge(p: &egui::Painter, center: egui::Pos2, pal: &BackupPalette) {
    paint_warning_badge_at(p, center, 10.0, pal.danger);
}

fn paint_warning_badge_at(p: &egui::Painter, center: egui::Pos2, r: f32, color: Color32) {
    p.circle_filled(center, r, color);
    let s = egui::Stroke::new((r * 0.18).max(1.3), Color32::WHITE);
    p.line_segment(
        [
            egui::pos2(center.x, center.y - r * 0.45),
            egui::pos2(center.x, center.y + r * 0.08),
        ],
        s,
    );
    p.circle_filled(
        egui::pos2(center.x, center.y + r * 0.42),
        (r * 0.12).max(1.0),
        Color32::WHITE,
    );
}

fn paint_error_badge(ui: &mut egui::Ui, pal: &BackupPalette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(12),
        lerp_color(pal.soft, pal.danger, 0.18),
    );
    paint_warning_badge_at(ui.painter(), rect.center(), 10.0, pal.danger);
}

fn paint_spinner(ctx: &egui::Context, p: &egui::Painter, center: egui::Pos2, pal: &BackupPalette) {
    let t = ctx.input(|i| i.time);
    let angle = (t * 4.2) as f32;
    let r = 10.0;
    let n = 22;
    let sweep = 1.45_f32 * std::f32::consts::PI;
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = angle + sweep * i as f32 / n as f32;
            egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r)
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.2, pal.accent)));
    ctx.request_repaint();
}

fn paint_kind_badge(ui: &mut egui::Ui, pal: &BackupPalette, kind: VersionKind) {
    let (label, color) = match kind {
        VersionKind::Snapshot => ("锚点快照", pal.accent),
        VersionKind::Diff => ("增量版本", pal.accent2),
    };
    let font = egui::FontId::proportional(10.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 14.0, 21.0),
        egui::Sense::hover(),
    );
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(7),
        lerp_color(pal.row_bg, color, 0.14),
    );
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

fn paint_empty_inline(ui: &mut egui::Ui, pal: &BackupPalette, title: &str, hint: &str) {
    ui.add_space(30.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
        paint_empty_icon_box(ui.painter(), rect, pal);
        ui.add_space(10.0);
        ui.label(RichText::new(title).size(14.0).strong().color(pal.text));
        ui.add_space(5.0);
        ui.add(
            egui::Label::new(RichText::new(hint).size(12.0).color(pal.dim))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
    });
}

fn paint_version_row(
    ui: &mut egui::Ui,
    pal: &BackupPalette,
    meta: &VersionMeta,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width().max(210.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 72.0), egui::Sense::hover());
    let id = ui.make_persistent_id(("backup_version_row", meta.version_no));
    let resp = ui.interact(rect, id, egui::Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), resp.hovered(), 0.14);
    let press_t =
        ui.ctx()
            .animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.08);
    let sel_t = ui
        .ctx()
        .animate_bool_with_time(id.with("selected"), selected, 0.18);
    let draw_rect = rect.shrink2(egui::vec2(0.0, 0.5 * press_t));
    let settle = 1.0 - sel_t;
    let hover_eff = hover_t * settle;
    let fill = lerp_color(
        pal.row_bg,
        pal.accent,
        sel_t * if pal.dark { 0.15 } else { 0.09 } + hover_eff * 0.05,
    );
    let border = lerp_color(
        pal.border,
        pal.accent,
        (sel_t * 0.72 + hover_eff * 0.32).min(1.0),
    );
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(draw_rect, CornerRadius::same(10), fill);
    p.rect_stroke(
        draw_rect,
        CornerRadius::same(10),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // 选中态左侧强调条（随选中动画渐显）
    if sel_t > 0.01 {
        let bar = egui::Rect::from_min_size(
            draw_rect.min + egui::vec2(1.0, 10.0),
            egui::vec2(3.0, draw_rect.height() - 20.0),
        );
        let a = (sel_t * 255.0) as u8;
        p.rect_filled(
            bar,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), a),
        );
    }

    let left = draw_rect.left() + 13.0;
    let title_color = lerp_color(pal.text, pal.accent, sel_t);
    p.text(
        egui::pos2(left, draw_rect.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        format!("版本 #{}", meta.version_no),
        egui::FontId::proportional(13.0),
        title_color,
    );
    let (label, badge_color) = match meta.kind {
        VersionKind::Snapshot => ("快照", pal.accent),
        VersionKind::Diff => ("增量", pal.accent2),
    };
    let badge_text = p.layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(10.5),
        badge_color,
    );
    let badge_rect = egui::Rect::from_min_size(
        egui::pos2(
            draw_rect.right() - badge_text.size().x - 22.0,
            draw_rect.top() + 4.0,
        ),
        egui::vec2(badge_text.size().x + 14.0, 19.0),
    );
    p.rect_filled(
        badge_rect,
        CornerRadius::same(6),
        lerp_color(fill, badge_color, 0.14),
    );
    p.galley(
        egui::pos2(
            badge_rect.center().x - badge_text.size().x * 0.5,
            badge_rect.center().y - badge_text.size().y * 0.5,
        ),
        badge_text,
        badge_color,
    );

    p.text(
        egui::pos2(left, draw_rect.top() + 34.0),
        egui::Align2::LEFT_CENTER,
        format_timestamp(meta.timestamp),
        egui::FontId::proportional(11.0),
        pal.dim,
    );
    p.text(
        egui::pos2(left, draw_rect.top() + 53.0),
        egui::Align2::LEFT_CENTER,
        format!(
            "原始 {} · 占用 {}",
            format_bytes(meta.raw_size),
            format_bytes(meta.stored_size)
        ),
        egui::FontId::proportional(10.3),
        lerp_color(pal.dim, pal.accent, 0.12),
    );
    if sel_t > 0.02 {
        let col = lerp_color(fill, pal.accent, sel_t);
        p.text(
            egui::pos2(draw_rect.right() - 12.0, draw_rect.top() + 53.0),
            egui::Align2::RIGHT_CENTER,
            "正在预览",
            egui::FontId::proportional(10.0),
            col,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("点击预览这个版本")
}

fn format_timestamp(ts: i64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(ts, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => format!("时间戳 {ts}"),
    }
}

fn format_bytes(n: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if n as f64 >= MB {
        format!("{:.2} MB", n as f64 / MB)
    } else if n as f64 >= KB {
        format!("{:.1} KB", n as f64 / KB)
    } else {
        format!("{n} B")
    }
}

fn short_hash(hash: &str) -> String {
    if hash.len() > 16 {
        format!("{}…{}", &hash[..8], &hash[hash.len() - 4..])
    } else {
        hash.to_string()
    }
}
