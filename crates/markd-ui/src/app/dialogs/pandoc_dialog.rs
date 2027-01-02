//! Pandoc 导出弹窗：主题一致的分组卡片布局。
//!
//! 左列按格式分组选择输出类型并填写保存位置，右列配置导出属性（目录、标题编号、
//! 折行、资源路径、额外参数）以及 PDF 排版引擎（自动安装 / 手动安装 / 暂不安装）。
//! 除每次打开的目录与文件名外，其余选项记住在本地 `~/.markd/pandoc_export.json`。

use super::pdf_export_dialog::{field_label, pill_button_with_id, section, themed_button_with_id};
use super::*;
use crate::pandoc::{ExportFormat, FormatGroup, PandocExportOptions, WrapMode};

const DIALOG_ID: &str = "markd_pandoc_dialog";
const ENGINE_AUTO: &str = "auto";
const ENGINE_TYPST: &str = "typst";
const ENGINE_XELATEX: &str = "xelatex";
const ENGINE_WEASYPRINT: &str = "weasyprint";

/// 弹窗状态；除 `dir` / `name` 外的选项会持久化。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct PandocExportDialog {
    #[serde(skip)]
    pub(crate) open: bool,
    /// 选中的格式 id（见 `crate::pandoc::FORMATS`）。
    pub(crate) format_id: String,
    /// 保存目录；空串表示用当前工作目录。每次打开按当前文档重填，不跨文档复用。
    #[serde(skip)]
    pub(crate) dir: String,
    /// 不含扩展名的文件名。
    #[serde(skip)]
    pub(crate) name: String,
    /// 生成目录 / 标题编号 / 折行 / 资源路径。
    #[serde(flatten)]
    pub(crate) options: PandocExportOptions,
    /// 本次导出追加的 pandoc 额外参数，与偏好设置里的参数合并。
    pub(crate) extra_args: String,
    /// PDF 排版引擎偏好：`auto` / `typst` / `xelatex` / `weasyprint`。
    pub(crate) engine_choice: String,
    /// 当前选中的格式分组 tab。
    #[serde(skip)]
    pub(crate) group: String,
    #[serde(skip)]
    pub(crate) error: String,
    /// 用户明确选择了「暂不安装引擎」。
    #[serde(skip)]
    pub(crate) skip_engine_install: bool,
    /// 测试装配里关闭落盘，避免污染用户真实配置。
    #[serde(skip)]
    pub(crate) persist: bool,
    /// 发布前检查窗口点「继续导出」后，下一帧直接走确认导出流程。
    #[serde(skip)]
    pub(crate) confirm_on_next_frame: bool,
}

impl Default for PandocExportDialog {
    fn default() -> Self {
        Self {
            open: false,
            format_id: "html5".to_string(),
            dir: String::new(),
            name: String::new(),
            options: PandocExportOptions::default(),
            extra_args: String::new(),
            engine_choice: ENGINE_AUTO.to_string(),
            group: group_id(FormatGroup::Documents).to_string(),
            error: String::new(),
            skip_engine_install: false,
            persist: false,
            confirm_on_next_frame: false,
        }
    }
}

impl PandocExportDialog {
    pub(crate) fn load() -> Self {
        let mut d = Self::default();
        let path = crate::workspace::Config::dir().join("pandoc_export.json");
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(saved) = serde_json::from_str::<Self>(&text)
        {
            d.format_id = saved.format_id;
            d.options = saved.options;
            d.extra_args = saved.extra_args;
            d.engine_choice = saved.engine_choice;
            if let Some(f) = crate::pandoc::format_by_id(&d.format_id) {
                d.group = group_id(f.group).to_string();
            }
        }
        d.persist = true;
        d
    }

    pub(crate) fn save(&self) {
        if !self.persist {
            return;
        }
        let dir = crate::workspace::Config::dir();
        if std::fs::create_dir_all(&dir).is_ok()
            && let Ok(json) = serde_json::to_string_pretty(self)
        {
            let _ = std::fs::write(dir.join("pandoc_export.json"), json);
        }
    }

    /// 打开弹窗：格式来自偏好设置默认值，目录与文件名按当前文档预填。
    pub(crate) fn open_with_document(&mut self, format_id: &str, dir: String, name: String) {
        self.format_id = format_id.to_string();
        self.dir = dir;
        self.name = name;
        if let Some(f) = crate::pandoc::format_by_id(format_id) {
            self.group = group_id(f.group).to_string();
        }
        self.error.clear();
        self.skip_engine_install = false;
        self.open = true;
    }

    /// 把弹窗里的额外参数合并到偏好设置里的全局参数。
    pub(crate) fn merged_extra_args(&self, config_args: &str) -> Vec<String> {
        config_args
            .split_whitespace()
            .chain(self.extra_args.split_whitespace())
            .map(str::to_string)
            .collect()
    }
}

fn group_id(group: FormatGroup) -> &'static str {
    match group {
        FormatGroup::Documents => "documents",
        FormatGroup::Presentation => "presentation",
        FormatGroup::Web => "web",
        FormatGroup::Ebook => "ebook",
        FormatGroup::Markup => "markup",
        FormatGroup::Academic => "academic",
        FormatGroup::Data => "data",
        FormatGroup::Wiki => "wiki",
    }
}

const ALL_GROUPS: [FormatGroup; 8] = [
    FormatGroup::Documents,
    FormatGroup::Presentation,
    FormatGroup::Web,
    FormatGroup::Ebook,
    FormatGroup::Markup,
    FormatGroup::Academic,
    FormatGroup::Data,
    FormatGroup::Wiki,
];

pub(crate) fn engine_kind_from_choice(choice: &str) -> Option<crate::engine::PdfEngineKind> {
    match choice {
        ENGINE_TYPST => Some(crate::engine::PdfEngineKind::Typst),
        ENGINE_XELATEX => Some(crate::engine::PdfEngineKind::Xelatex),
        ENGINE_WEASYPRINT => Some(crate::engine::PdfEngineKind::Weasyprint),
        _ => None,
    }
}

fn engine_choice_label(choice: &str) -> &'static str {
    match choice {
        ENGINE_TYPST => "Typst",
        ENGINE_XELATEX => "XeLaTeX",
        ENGINE_WEASYPRINT => "WeasyPrint",
        _ => "自动检测",
    }
}

/// 带圆角与主题色选中态的格式卡片。
fn format_card(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    dark: bool,
    f: &ExportFormat,
    selected: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(format!("{DIALOG_ID}_format_{}", f.id)),
        egui::Sense::click(),
    );
    let p = ui.painter();
    let bg = if selected {
        Color32::from_rgba_unmultiplied(
            theme.accent.r(),
            theme.accent.g(),
            theme.accent.b(),
            if dark { 62 } else { 36 },
        )
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 14 } else { 90 })
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, 8.0, bg);
    if selected {
        p.rect_stroke(
            rect,
            8.0,
            egui::Stroke::new(1.0, theme.accent),
            egui::StrokeKind::Inside,
        );
        let dot_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 10.0, rect.center().y - 3.0),
            egui::vec2(6.0, 6.0),
        );
        p.circle_filled(dot_rect.center(), 3.0, theme.accent);
    }
    p.text(
        egui::pos2(
            rect.left() + if selected { 23.0 } else { 12.0 },
            rect.center().y,
        ),
        egui::Align2::LEFT_CENTER,
        f.label,
        egui::FontId::proportional(12.5),
        if selected {
            if dark {
                super::pdf_export_dialog::lighten(theme.accent, 26)
            } else {
                theme.accent
            }
        } else {
            theme.text
        },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

impl MarkdApp {
    /// 窗口壳层里调用：居中、主题一致的 Pandoc 导出配置弹窗。
    pub(crate) fn pandoc_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.pandoc_dialog.open {
            return;
        }
        let theme = self.theme.clone();
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let frame = self.pdf_modal_frame(egui::Margin {
            left: 22,
            right: 22,
            top: 18,
            bottom: 18,
        });
        let backdrop = self.pdf_modal_backdrop();
        let screen = ctx.content_rect();
        let max_h = (screen.height() - 240.0).clamp(260.0, 560.0);
        let fixed_h = max_h + 140.0;
        let selected = crate::pandoc::format_by_id(&self.pandoc_dialog.format_id)
            .copied()
            .unwrap_or_else(|| *crate::pandoc::format_by_id("html5").unwrap());
        let preview = Self::pandoc_export_target(
            &self.pandoc_dialog.dir,
            &self.pandoc_dialog.name,
            &selected,
        )
        .display()
        .to_string();
        let busy = self.pdf_engine_install.is_busy();
        let engine = if selected.id == "pdf" {
            match engine_kind_from_choice(&self.pandoc_dialog.engine_choice) {
                Some(kind) => crate::engine::detect_engine_kind(&self.config.pdf_engine_path, kind),
                None => crate::engine::detect_engine(&self.config.pdf_engine_path),
            }
        } else {
            None
        };

        let mut confirm = std::mem::take(&mut self.pandoc_dialog.confirm_on_next_frame);
        let mut cancel = false;
        let mut reset = false;
        let mut ai_precheck = false;
        let mut pick_dir = false;
        let mut install_auto = false;
        let mut open_manual = false;
        let mut skip_engine = false;

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !busy {
            cancel = true;
        }

        // 自绘遮罩拦截背景输入，与 PDF 导出配置弹窗保持一致的视觉。
        egui::Area::new(egui::Id::unique("markd_pandoc_dialog_backdrop"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Middle)
            .interactable(true)
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, backdrop);
                let resp = ui.interact(
                    rect,
                    egui::Id::unique("markd_pandoc_dialog_backdrop_click"),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    cancel = true;
                }
            });

        let mut open = true;
        egui::Window::new("Pandoc 导出")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(880.0)
            .min_height(fixed_h)
            .max_height(fixed_h)
            .constrain(true)
            .frame(frame)
            .show(ctx, |ui| {
                let p = ui.painter();
                let hdr_y = ui.cursor().top();
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(ui.min_rect().left(), hdr_y),
                    egui::vec2(30.0, 30.0),
                );
                p.rect_filled(
                    icon_rect,
                    9.0,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        if dark { 46 } else { 28 },
                    ),
                );
                let bx = icon_rect.left() + 8.0;
                let by = icon_rect.top() + 7.0;
                p.rect_stroke(
                    egui::Rect::from_min_size(egui::pos2(bx, by), egui::vec2(14.0, 16.0)),
                    2.0,
                    egui::Stroke::new(1.4, theme.accent),
                    egui::StrokeKind::Inside,
                );
                for k in 0..3 {
                    let y = by + 4.0 + k as f32 * 3.6;
                    p.line_segment(
                        [egui::pos2(bx + 3.0, y), egui::pos2(bx + 11.0, y)],
                        egui::Stroke::new(1.1, theme.accent),
                    );
                }
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 1.0),
                    egui::Align2::LEFT_TOP,
                    "Pandoc 导出",
                    egui::FontId::proportional(16.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "选择输出格式、设置排版属性与保存位置",
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                // 右上角关闭按钮。
                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(ui.min_rect().right() - 26.0, hdr_y + 2.0),
                    egui::vec2(24.0, 24.0),
                );
                let close_resp = ui.interact(
                    close_rect,
                    egui::Id::unique("markd_pandoc_dialog_close"),
                    egui::Sense::click(),
                );
                if close_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    p.rect_filled(close_rect, 7.0, super::pdf_export_dialog::section_bg(dark));
                }
                p.text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    egui::FontId::proportional(16.0),
                    if close_resp.hovered() {
                        theme.text
                    } else {
                        theme.dim
                    },
                );
                if close_resp.clicked() {
                    cancel = true;
                }
                ui.add_space(40.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(max_h)
                    .show(ui, |ui| {
                        let d = &mut self.pandoc_dialog;
                        ui.columns(2, |columns| {
                            // 左列：格式分组 + 保存位置
                            {
                                let ui = &mut columns[0];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);

                                section(ui, &theme, dark, "导出格式", |ui| {
                                    // 两行分组胶囊，替代原来平铺的全部格式列表。
                                    for row in ALL_GROUPS.chunks(4) {
                                        ui.horizontal(|ui| {
                                            for g in row {
                                                if pill_button_with_id(
                                                    ui,
                                                    &theme,
                                                    dark,
                                                    DIALOG_ID,
                                                    g.label(),
                                                    d.group == group_id(*g),
                                                ) {
                                                    d.group = group_id(*g).to_string();
                                                }
                                                ui.add_space(4.0);
                                            }
                                        });
                                    }
                                    ui.add_space(7.0);
                                    let active_group = ALL_GROUPS
                                        .iter()
                                        .copied()
                                        .find(|g| group_id(*g) == d.group)
                                        .unwrap_or(FormatGroup::Documents);
                                    egui::ScrollArea::vertical()
                                        .auto_shrink([false, false])
                                        .max_height(160.0)
                                        .show(ui, |ui| {
                                            for f in crate::pandoc::FORMATS {
                                                if f.group == active_group
                                                    && format_card(ui, &theme, dark, f, f.id == d.format_id)
                                                {
                                                    d.format_id = f.id.to_string();
                                                }
                                            }
                                        });
                                    if !selected.hint.is_empty() {
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new(selected.hint)
                                                .small()
                                                .color(theme.dim),
                                        );
                                    }
                                });
                                ui.add_space(8.0);

                                section(ui, &theme, dark, "保存位置", |ui| {
                                    field_label(ui, &theme, "目录");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut d.dir)
                                                .hint_text("留空则用当前工作目录")
                                                .desired_width(ui.available_width() - 76.0),
                                        );
                                        if ui.button("浏览…").clicked() {
                                            pick_dir = true;
                                        }
                                    });
                                    ui.add_space(4.0);
                                    field_label(ui, &theme, "文件名称");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut d.name)
                                            .hint_text("不含扩展名")
                                            .desired_width(ui.available_width()),
                                    );
                                    if !d.error.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(d.error.clone())
                                                .small()
                                                .color(theme.accent),
                                        );
                                    }
                                });
                            }

                            // 右列：导出属性 + PDF 引擎 + 预览
                            {
                                let ui = &mut columns[1];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);

                                section(ui, &theme, dark, "导出属性", |ui| {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut d.options.toc, "生成目录");
                                        ui.add_space(10.0);
                                        ui.checkbox(
                                            &mut d.options.number_sections,
                                            "标题自动编号",
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "折行");
                                        for wrap in WrapMode::ALL {
                                            if pill_button_with_id(
                                                ui,
                                                &theme,
                                                dark,
                                                DIALOG_ID,
                                                wrap.label(),
                                                d.options.wrap == wrap,
                                            ) {
                                                d.options.wrap = wrap;
                                            }
                                            ui.add_space(3.0);
                                        }
                                    });
                                    ui.add_space(4.0);
                                    field_label(ui, &theme, "资源搜索路径（多个用 : 分隔）");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut d.options.resource_path)
                                            .hint_text("相对图片除文档目录外还去哪里找")
                                            .desired_width(ui.available_width()),
                                    );
                                    ui.add_space(4.0);
                                    field_label(ui, &theme, "额外参数（追加到偏好设置）");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut d.extra_args)
                                            .hint_text("如 --highlight-style=tango")
                                            .desired_width(ui.available_width()),
                                    );
                                });
                                ui.add_space(8.0);

                                if selected.id == "pdf" {
                                    section(ui, &theme, dark, "PDF 排版引擎", |ui| {
                                        ui.horizontal(|ui| {
                                            field_label(ui, &theme, "首选引擎");
                                            for (id, label) in [
                                                (ENGINE_AUTO, "自动"),
                                                (ENGINE_TYPST, "Typst"),
                                                (ENGINE_XELATEX, "XeLaTeX"),
                                                (ENGINE_WEASYPRINT, "WeasyPrint"),
                                            ] {
                                                if pill_button_with_id(
                                                    ui,
                                                    &theme,
                                                    dark,
                                                    DIALOG_ID,
                                                    label,
                                                    d.engine_choice == id,
                                                ) {
                                                    d.engine_choice = id.to_string();
                                                    d.skip_engine_install = false;
                                                }
                                                ui.add_space(3.0);
                                            }
                                        });
                                        ui.add_space(6.0);
                                        match &engine {
                                            Some(e) => {
                                                ui.horizontal(|ui| {
                                                    let dot = egui::Rect::from_min_size(
                                                        ui.cursor().left_top(),
                                                        egui::vec2(7.0, 7.0),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dot.center(),
                                                        3.5,
                                                        theme.accent,
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "已就绪：{}{}",
                                                            e.kind.label(),
                                                            e.version
                                                                .as_deref()
                                                                .map(|v| format!(" · {v}"))
                                                                .unwrap_or_default()
                                                        ))
                                                        .small()
                                                        .strong()
                                                        .color(theme.text),
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(e.path.clone())
                                                        .small()
                                                        .color(theme.dim),
                                                );
                                            }
                                            None => {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "未检测到 {}，选择如何处理：",
                                                        engine_choice_label(&d.engine_choice)
                                                    ))
                                                    .small()
                                                    .color(theme.accent),
                                                );
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    if themed_button_with_id(
                                                        ui,
                                                        ctx,
                                                        &theme,
                                                        dark,
                                                        DIALOG_ID,
                                                        "一键安装 Typst",
                                                        true,
                                                    ) {
                                                        install_auto = true;
                                                    }
                                                    ui.add_space(5.0);
                                                    if themed_button_with_id(
                                                        ui,
                                                        ctx,
                                                        &theme,
                                                        dark,
                                                        DIALOG_ID,
                                                        "手动安装",
                                                        false,
                                                    ) {
                                                        open_manual = true;
                                                    }
                                                    ui.add_space(5.0);
                                                    if themed_button_with_id(
                                                        ui,
                                                        ctx,
                                                        &theme,
                                                        dark,
                                                        DIALOG_ID,
                                                        "暂不安装",
                                                        false,
                                                    ) {
                                                        skip_engine = true;
                                                    }
                                                });
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(
                                                        "不装引擎也能改用工具页「PDF 导出」（浏览器打印）或先导出 HTML。",
                                                    )
                                                    .small()
                                                    .color(theme.dim),
                                                );
                                            }
                                        }
                                        if busy {
                                            ui.add_space(6.0);
                                            ui.add(
                                                egui::ProgressBar::new(
                                                    self.pdf_engine_dialog.progress_ratio,
                                                )
                                                .text(if self.pdf_engine_dialog.progress_text.is_empty() {
                                                    "正在准备下载 Typst…".to_string()
                                                } else {
                                                    self.pdf_engine_dialog.progress_text.clone()
                                                })
                                                .show_percentage(),
                                            );
                                            if ui.button("取消安装").clicked() {
                                                self.pdf_engine_install.cancel();
                                                self.pdf_engine_dialog.progress_text.clear();
                                            }
                                        }
                                        if !self.pdf_engine_dialog.error.is_empty() {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(self.pdf_engine_dialog.error.clone())
                                                    .small()
                                                    .color(theme.accent),
                                            );
                                        }
                                    });
                                    ui.add_space(8.0);
                                }

                                section(ui, &theme, dark, "导出预览", |ui| {
                                    ui.label(
                                        RichText::new(format!("格式：{}", selected.label))
                                            .small()
                                            .color(theme.text),
                                    );
                                    ui.label(
                                        RichText::new(format!("文件：{preview}"))
                                            .small()
                                            .color(theme.dim),
                                    );
                                    let mut props = Vec::new();
                                    if d.options.toc {
                                        props.push("目录");
                                    }
                                    if d.options.number_sections {
                                        props.push("编号");
                                    }
                                    if d.options.wrap != WrapMode::Auto {
                                        props.push(d.options.wrap.label());
                                    }
                                    if !props.is_empty() {
                                        ui.label(
                                            RichText::new(format!("属性：{}", props.join(" · ")))
                                                .small()
                                                .color(theme.dim),
                                        );
                                    }
                                    if selected.id == "pdf" {
                                        let info = match &engine {
                                            Some(e) => format!("{}（{}）", e.kind.label(), e.path),
                                            None => "未检测到，需先安装或选择本地引擎".to_string(),
                                        };
                                        ui.label(
                                            RichText::new(format!("引擎：{info}"))
                                                .small()
                                                .color(if engine.is_some() {
                                                    theme.dim
                                                } else {
                                                    theme.accent
                                                }),
                                        );
                                    }
                                });
                            }
                        });
                    });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("恢复默认")).clicked() {
                        reset = true;
                    }
                    if ui
                        .add(egui::Button::new("✦ AI 发布前检查"))
                        .on_hover_text("先做本地检查，不耗 token；可通过 AI 提案修复后再导出")
                        .clicked()
                    {
                        ai_precheck = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if themed_button_with_id(ui, ctx, &theme, dark, DIALOG_ID, "导出", true) {
                            confirm = true;
                        }
                        ui.add_space(8.0);
                        if themed_button_with_id(ui, ctx, &theme, dark, DIALOG_ID, "取消", false) {
                            cancel = true;
                        }
                    });
                });
            });

        let pending_target = {
            let name = self.pandoc_dialog.name.trim();
            if name.is_empty() {
                None
            } else {
                Some(Self::pandoc_export_target(
                    &self.pandoc_dialog.dir,
                    name,
                    &selected,
                ))
            }
        };

        if reset {
            let d = &mut self.pandoc_dialog;
            let saved_format = d.format_id.clone();
            let saved_dir = d.dir.clone();
            let saved_name = d.name.clone();
            *d = PandocExportDialog {
                format_id: saved_format,
                dir: saved_dir,
                name: saved_name,
                open: true,
                persist: d.persist,
                ..Default::default()
            };
            d.save();
        }
        if skip_engine {
            self.pandoc_dialog.skip_engine_install = true;
            self.pandoc_dialog.save();
        }
        if install_auto || open_manual {
            if let Some(target) = pending_target.clone() {
                self.pandoc_dialog.save();
                self.pdf_engine_dialog = PdfEngineInstallDialog {
                    open: true,
                    show_manual: open_manual,
                    pending_target: Some(target.clone()),
                    pending_options: Some(self.pandoc_dialog.options.clone()),
                    ..Default::default()
                };
                if install_auto {
                    self.pandoc_dialog.error.clear();
                    self.pdf_engine_dialog.progress_text = "正在准备下载 Typst…".to_string();
                    self.pdf_engine_install.start(ctx);
                }
            } else {
                self.pandoc_dialog.error = "请先填写文件名称".to_string();
            }
        }
        // 原生对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
        if pick_dir
            && let Some(path) = rfd::FileDialog::new()
                .set_title("选择导出目录")
                .pick_folder()
        {
            self.pandoc_dialog.dir = path.to_string_lossy().to_string();
            self.pandoc_dialog.error.clear();
        }
        if ai_precheck {
            self.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::Pandoc);
        }
        if confirm {
            let name = self.pandoc_dialog.name.trim().to_string();
            if name.is_empty() {
                self.pandoc_dialog.error = "请填写文件名称".to_string();
            } else if crate::pandoc::detect_pandoc(&self.config.pandoc_path).is_none() {
                // 安装包不内置 Pandoc：未检测到时先弹引导安装/选择本地程序。
                let target = pending_target.unwrap();
                self.pandoc_dialog.save();
                self.pandoc_dialog.open = false;
                self.pandoc_install_dialog = PandocInstallDialog {
                    open: true,
                    pending_target: Some(target),
                    pending_format: Some(selected),
                    pending_options: Some(self.pandoc_dialog.options.clone()),
                    error: String::new(),
                };
                self.status =
                    "Pandoc 导出需要先安装 Pandoc，请按引导安装或选择本地程序".to_string();
            } else if selected.id == "pdf"
                && engine.is_none()
                && !self.pandoc_dialog.skip_engine_install
            {
                // 让用户在专门的引擎引导弹窗里明确选择「一键安装 / 手动安装 / 暂不安装」。
                let target = pending_target.unwrap();
                self.pandoc_dialog.save();
                self.pdf_engine_dialog = PdfEngineInstallDialog {
                    open: true,
                    pending_target: Some(target),
                    pending_options: Some(self.pandoc_dialog.options.clone()),
                    ..Default::default()
                };
                self.pandoc_dialog.open = false;
                self.status = "导出 PDF 需要排版引擎，请选择安装方式".to_string();
            } else {
                let target = pending_target.unwrap();
                let options = self.pandoc_dialog.options.clone();
                let engine_path = engine.map(|e| e.path);
                self.pandoc_dialog.save();
                self.pandoc_dialog.open = false;
                self.export_with_pandoc_options(ctx, selected, target, options, engine_path);
            }
        }
        if cancel || !open {
            self.pandoc_dialog.open = false;
        }
    }
}
