//! 「备份恢复」窗口：本地版本历史、内容预览与恢复到编辑器缓冲区。
//!
//! 设计约束（见《Markdown编辑器本地备份与恢复_设计规格》）：
//! - 只读展示 `markd-core-backup` 的 `list_versions` / `restore_text`；
//! - 恢复不直接写磁盘源文件，只把内容交回编辑器，保存后才生成新版本；
//! - 所有颜色、圆角、悬停态跟随当前浅色 / 深色主题。

use super::*;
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

    /// 命令入口：打开窗口并加载当前文档的版本列表（不主动生成快照）。
    pub(crate) fn open_for_doc(&mut self, doc: &Document) {
        self.open = true;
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
    pub(crate) fn show(&mut self, ctx: &egui::Context, theme: &Theme) -> Option<RestoreRequest> {
        if !self.open {
            return None;
        }
        let mut open = self.open;
        let mut select = None;
        let mut restore = false;
        let mut retry_store = false;
        let mut refresh_clicked = false;

        let frame = egui::Frame::new()
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(16));

        egui::Window::new("备份恢复")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_size(egui::vec2(860.0, 560.0))
            .min_size(egui::vec2(720.0, 460.0))
            .frame(frame)
            .show(ctx, |ui| {
                // 标题区
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("本地版本备份").size(17.0).strong().color(theme.text));
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("每次保存自动留下历史版本，恢复只写入编辑器缓冲区，保存后才生成新版本。")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.loaded_path.is_some()
                            && ui
                                .add(
                                    egui::Button::new(RichText::new("刷新").size(12.5).color(theme.text))
                                        .fill(theme.bg)
                                        .stroke(Stroke::new(1.0, theme.border))
                                        .corner_radius(8.0)
                                        .min_size(egui::vec2(56.0, 28.0)),
                                )
                                .clicked()
                        {
                            refresh_clicked = true;
                        }
                    });
                });

                ui.add_space(10.0);
                self.paint_body(ui, theme, &mut select, &mut restore, &mut retry_store);
            });

        self.open = open;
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
        theme: &Theme,
        select: &mut Option<u32>,
        restore: &mut bool,
        retry_store: &mut bool,
    ) {
        // 版本库打开失败
        if let Some(err) = self.store_error.clone() {
            egui::Frame::new()
                .fill(theme.quote_bg)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("本地版本库暂时不可用")
                            .size(14.0)
                            .strong()
                            .color(theme.text),
                    );
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.5).color(theme.dim));
                    ui.add_space(8.0);
                    if ui
                        .add(
                            egui::Button::new(RichText::new("重试").color(Color32::WHITE))
                                .fill(theme.accent)
                                .corner_radius(8.0)
                                .min_size(egui::vec2(72.0, 30.0)),
                        )
                        .clicked()
                    {
                        *retry_store = true;
                    }
                });
            return;
        }

        // 当前文档没保存到磁盘
        if self.doc_key.is_none() {
            self.paint_empty(
                ui,
                theme,
                "当前文档尚未保存到磁盘",
                "保存文件后会自动开始留存历史版本，每次保存都会生成可回溯版本。",
            );
            return;
        }

        // 统计概览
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
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(file_name)
                    .size(13.0)
                    .strong()
                    .color(theme.text),
            );
            ui.label(
                RichText::new(format!(
                    "· 共 {count} 个版本 · 原始 {} · 实际占用 {} · 节省 {saved_pct}%",
                    format_bytes(total_raw),
                    format_bytes(total_stored)
                ))
                .size(12.0)
                .color(theme.dim),
            );
        });
        if let Some(err) = self.last_error.clone() {
            ui.add_space(4.0);
            ui.label(
                RichText::new(err)
                    .size(12.0)
                    .color(Color32::from_rgb(220, 72, 72)),
            );
        }
        ui.add_space(8.0);

        if self.versions.is_empty() {
            self.paint_empty(
                ui,
                theme,
                "还没有历史版本",
                "下一次保存时会自动生成第一个版本，之后可以在这里查看和恢复。",
            );
            return;
        }

        let body_h = ui.available_height().clamp(300.0, 460.0);
        ui.horizontal_top(|ui| {
            // 左栏：版本列表
            ui.allocate_ui_with_layout(
                egui::vec2(292.0, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_size(egui::vec2(292.0, body_h));
                    egui::ScrollArea::vertical()
                        .id_salt("backup_version_list")
                        .auto_shrink([false, false])
                        .max_height(body_h)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for meta in &self.versions {
                                let row = paint_version_row(
                                    ui,
                                    theme,
                                    meta,
                                    self.selected == Some(meta.version_no),
                                );
                                if row.clicked() {
                                    *select = Some(meta.version_no);
                                }
                            }
                            ui.add_space(4.0);
                        });
                },
            );

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);

            // 右栏：预览与恢复
            ui.vertical(|ui| {
                ui.set_min_width((ui.available_width() - 4.0).max(300.0));
                let selected_meta = self
                    .selected
                    .and_then(|no| self.versions.iter().find(|v| v.version_no == no))
                    .cloned();

                if let Some(meta) = selected_meta {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("版本 #{} 预览", meta.version_no))
                                .size(14.0)
                                .strong()
                                .color(theme.text),
                        );
                        ui.add_space(4.0);
                        paint_kind_badge(ui, theme, meta.kind);
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "{} · 原始 {} · 存储 {}",
                            format_timestamp(meta.timestamp),
                            format_bytes(meta.raw_size),
                            format_bytes(meta.stored_size)
                        ))
                        .size(11.5)
                        .color(theme.dim),
                    );
                    ui.label(
                        RichText::new(format!("SHA-256  {}", short_hash(&meta.content_hash)))
                            .size(11.0)
                            .monospace()
                            .color(theme.dim),
                    );
                    ui.add_space(8.0);

                    let footer_h = 58.0;
                    let preview_h = (body_h - 78.0).max(140.0);
                    let preview_inner_h = (preview_h - footer_h - 24.0).max(80.0);
                    egui::Frame::new()
                        .fill(theme.code_bg)
                        .stroke(Stroke::new(1.0, theme.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_min_height(preview_h);
                            ui.set_min_width(ui.available_width());
                            match (&self.preview, &self.preview_error, self.preview_for) {
                                (Some(text), _, Some(no)) if no == meta.version_no => {
                                    egui::ScrollArea::both()
                                        .id_salt("backup_preview_scroll")
                                        .auto_shrink([false, false])
                                        .max_height(preview_inner_h)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(text.as_str())
                                                        .size(12.5)
                                                        .color(theme.text),
                                                )
                                                .selectable(true)
                                                .wrap_mode(egui::TextWrapMode::Wrap),
                                            );
                                        });
                                }
                                (_, Some(err), _) => {
                                    ui.label(
                                        RichText::new(err)
                                            .size(12.5)
                                            .color(Color32::from_rgb(220, 72, 72)),
                                    );
                                }
                                _ => {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("正在读取版本内容…")
                                                .size(12.5)
                                                .color(theme.dim),
                                        );
                                    });
                                }
                            }
                        });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("恢复仅写入编辑器，不会覆盖磁盘文件。")
                                .size(11.5)
                                .color(theme.dim),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_restore =
                                self.preview_for == self.selected && self.preview.is_some();
                            let btn =
                                egui::Button::new(RichText::new("恢复到编辑器").size(13.0).color(
                                    if can_restore {
                                        Color32::WHITE
                                    } else {
                                        theme.dim
                                    },
                                ))
                                .fill(if can_restore {
                                    theme.accent
                                } else {
                                    theme.code_bg
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if can_restore {
                                        theme.accent
                                    } else {
                                        theme.border
                                    },
                                ))
                                .corner_radius(8.0)
                                .min_size(egui::vec2(118.0, 32.0));
                            if ui.add_enabled(can_restore, btn).clicked() {
                                *restore = true;
                            }
                        });
                    });
                } else {
                    self.paint_empty(
                        ui,
                        theme,
                        "选择一个版本查看预览",
                        "左侧列出了这篇文档的全部历史版本。",
                    );
                }
            });
        });
    }

    fn paint_empty(&self, ui: &mut egui::Ui, theme: &Theme, title: &str, hint: &str) {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            egui::Frame::new()
                .fill(theme.code_bg)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.set_min_width(320.0);
                    ui.label(RichText::new(title).size(14.0).strong().color(theme.text));
                    ui.add_space(6.0);
                    ui.label(RichText::new(hint).size(12.0).color(theme.dim));
                });
        });
    }
}

fn paint_version_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    meta: &VersionMeta,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width().max(240.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 76.0), egui::Sense::click());
    let p = ui.painter().with_clip_rect(rect);
    let fill = if selected {
        theme.accent.gamma_multiply(0.13)
    } else if resp.hovered() {
        theme.border.gamma_multiply(0.45)
    } else {
        theme.bg
    };
    let stroke_color = if selected {
        theme.accent.gamma_multiply(0.8)
    } else if resp.hovered() {
        theme.border
    } else {
        theme.border.gamma_multiply(0.7)
    };
    p.rect_filled(rect, 8.0, fill);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );

    // 选中态左侧强调条
    if selected {
        let bar =
            egui::Rect::from_min_size(rect.min + egui::vec2(5.0, 14.0), egui::vec2(3.0, 48.0));
        p.rect_filled(bar, 2.0, theme.accent);
    }

    let left = rect.left() + 16.0;
    p.text(
        egui::pos2(left, rect.top() + 10.0),
        egui::Align2::LEFT_TOP,
        format!("版本 #{}", meta.version_no),
        egui::FontId::proportional(13.5),
        if selected { theme.accent } else { theme.text },
    );
    // 类型胶囊放在右上角
    let (label, badge_color) = match meta.kind {
        VersionKind::Snapshot => ("快照", theme.accent),
        VersionKind::Diff => ("增量", theme.link),
    };
    let badge_w = 40.0;
    let badge_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - badge_w - 10.0, rect.top() + 8.0),
        egui::vec2(badge_w, 20.0),
    );
    p.rect_filled(badge_rect, 5.0, badge_color.gamma_multiply(0.14));
    p.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.5),
        badge_color,
    );

    p.text(
        egui::pos2(left, rect.top() + 32.0),
        egui::Align2::LEFT_TOP,
        format_timestamp(meta.timestamp),
        egui::FontId::proportional(11.5),
        theme.dim,
    );
    p.text(
        egui::pos2(left, rect.top() + 50.0),
        egui::Align2::LEFT_TOP,
        format!(
            "原始 {} · 占用 {}",
            format_bytes(meta.raw_size),
            format_bytes(meta.stored_size)
        ),
        egui::FontId::proportional(10.5),
        theme.dim.gamma_multiply(0.9),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_kind_badge(ui: &mut egui::Ui, theme: &Theme, kind: VersionKind) {
    let (label, color) = match kind {
        VersionKind::Snapshot => ("锚点快照", theme.accent),
        VersionKind::Diff => ("增量版本", theme.link),
    };
    let text = RichText::new(label).size(10.5).color(color);
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| ui.label(text));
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
