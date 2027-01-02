//! 工具页「PDF 导出」的配置弹窗。
//!
//! 用户点击按钮后先在这里设置页面、页边距、字体字号、页眉页脚与导出路径，
//! 再点击「开始导出」交给后台浏览器打印；选项记住在本地，下次打开自动回填。
//! 外观沿用 PDF 进度卡片与提示弹窗的居中圆角卡片 + 主题色强调。

use super::*;
use crate::pdf::{FONT_PRESETS, PaperSize, PdfOptions};

/// 最近编辑的页眉 / 页脚字段，供占位符快捷按钮追加。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HeaderFooterField {
    Header,
    #[default]
    Footer,
}

/// 弹窗状态；`options` 持久化到 `~/.markd/pdf_export.json`。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct PdfExportDialog {
    #[serde(default)]
    pub(crate) options: PdfOptions,
    #[serde(skip)]
    pub(crate) open: bool,
    #[serde(skip)]
    pub(crate) target: String,
    #[serde(skip)]
    pub(crate) error: String,
    /// 测试装配里关闭落盘，避免污染用户真实配置。
    #[serde(skip)]
    pub(crate) persist: bool,
    #[serde(skip)]
    custom_font: bool,
    #[serde(skip)]
    focused_hf: HeaderFooterField,
    /// 发布前检查窗口点「继续导出」后，下一帧直接走确认导出流程。
    #[serde(skip)]
    pub(crate) confirm_on_next_frame: bool,
}

impl Default for PdfExportDialog {
    fn default() -> Self {
        let options = PdfOptions::default();
        let custom_font = !FONT_PRESETS
            .iter()
            .any(|(_, stack)| *stack == options.font_family.trim());
        Self {
            options,
            open: false,
            target: String::new(),
            error: String::new(),
            persist: false,
            custom_font,
            focused_hf: HeaderFooterField::Footer,
            confirm_on_next_frame: false,
        }
    }
}

impl PdfExportDialog {
    /// 真实启动时读取上次保存的配置。
    pub(crate) fn load() -> Self {
        let mut dialog = Self::default();
        let path = crate::workspace::Config::dir().join("pdf_export.json");
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(options) = serde_json::from_str::<PdfOptions>(&text)
        {
            dialog.options = options;
            dialog.custom_font = !FONT_PRESETS
                .iter()
                .any(|(_, stack)| *stack == dialog.options.font_family.trim());
        }
        dialog.persist = true;
        dialog
    }

    pub(crate) fn save(&self) {
        if !self.persist {
            return;
        }
        let dir = crate::workspace::Config::dir();
        if std::fs::create_dir_all(&dir).is_ok()
            && let Ok(json) = serde_json::to_string_pretty(&self.options)
        {
            let _ = std::fs::write(dir.join("pdf_export.json"), json);
        }
    }

    /// 打开弹窗并预填目标路径。
    pub(crate) fn open_with_target(&mut self, target: PathBuf) {
        self.target = target.to_string_lossy().to_string();
        self.error.clear();
        self.open = true;
    }

    /// 默认导出路径：与当前文档同目录、同名，扩展名换成 `.pdf`。
    pub(crate) fn default_target(doc: &crate::document::Document) -> PathBuf {
        match doc.path.as_deref() {
            Some(p) => p.with_extension("pdf"),
            None => std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("untitled.pdf"),
        }
    }
}

pub(super) fn lighten(c: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(amount),
        c.g().saturating_add(amount),
        c.b().saturating_add(amount),
    )
}

pub(super) fn section_bg(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0x2b, 0x26, 0x3d)
    } else {
        Color32::from_rgb(0xf7, 0xf7, 0xfb)
    }
}

/// 带主题色小标记的分组卡片。
pub(super) fn section<R>(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    dark: bool,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(section_bg(dark))
        .stroke(egui::Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                theme.border.r(),
                theme.border.g(),
                theme.border.b(),
                130,
            ),
        ))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 11,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, theme.accent);
                ui.add_space(3.0);
                ui.label(RichText::new(title).strong().color(theme.text));
            });
            ui.add_space(7.0);
            add_contents(ui)
        })
        .inner
}

pub(super) fn field_label(ui: &mut egui::Ui, theme: &crate::theme::Theme, text: &str) {
    ui.label(RichText::new(text).small().color(theme.dim));
}

/// 与进度 / 提示弹窗一致的主题色按钮；`primary` 为主操作渐变按钮。
pub(super) fn themed_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    dark: bool,
    label: &str,
    primary: bool,
) -> bool {
    themed_button_with_id(ui, ctx, theme, dark, "markd_pdf_dialog", label, primary)
}

/// 可指定 `id_salt` 的主题色按钮，供多个弹窗复用同一套视觉。
pub(super) fn themed_button_with_id(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    dark: bool,
    id_salt: &str,
    label: &str,
    primary: bool,
) -> bool {
    let width = if label.chars().count() > 6 {
        108.0
    } else {
        84.0
    };
    let height = 34.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(format!("{id_salt}_btn_{label}")),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let r = if resp.hovered() {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    };
    if primary {
        let accent2 = lighten(theme.accent, if dark { 34 } else { 42 });
        super::super::paint::paint_gradient_rounded(p, r, 10, theme.accent, accent2);
    } else {
        let bg = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                14,
            )
        };
        p.rect_filled(r, 10.0, bg);
        p.rect_stroke(
            r,
            10.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if primary {
        Color32::WHITE
    } else {
        if dark {
            lighten(theme.text, 10)
        } else {
            theme.text
        }
    };
    let galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.5), ink);
    p.galley(
        egui::pos2(
            r.center().x - galley.size().x * 0.5,
            r.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    resp.clicked()
}

/// 小尺寸胶囊选择按钮（纸张、方向、边距预设）。
pub(super) fn pill_button(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    dark: bool,
    label: &str,
    selected: bool,
) -> bool {
    pill_button_with_id(ui, theme, dark, "markd_pdf_dialog", label, selected)
}

/// 可指定 `id_salt` 的胶囊选择按钮，供多个弹窗复用。
pub(super) fn pill_button_with_id(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    dark: bool,
    id_salt: &str,
    label: &str,
    selected: bool,
) -> bool {
    let width = (label.chars().count() as f32 * 8.0 + 20.0).max(44.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(format!("{id_salt}_pill_{label}")),
        egui::Sense::click(),
    );
    let p = ui.painter();
    if selected {
        p.rect_filled(
            rect,
            9.0,
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                if dark { 70 } else { 42 },
            ),
        );
        p.rect_stroke(
            rect,
            9.0,
            egui::Stroke::new(1.0, theme.accent),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(
            rect,
            9.0,
            Color32::from_rgba_unmultiplied(
                theme.accent.r(),
                theme.accent.g(),
                theme.accent.b(),
                if dark { 18 } else { 10 },
            ),
        );
        p.rect_stroke(
            rect,
            9.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if selected { theme.accent } else { theme.dim };
    let galley = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(11.5), ink);
    p.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        ink,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 把占位符替换成演示文本，供弹窗里的纸面预览卡片使用。
fn preview_text(text: &str, title: &str) -> String {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    text.replace("{title}", title)
        .replace("{date}", &today)
        .replace("{page}", "1")
        .replace("{total}", "N")
}

impl MarkdApp {
    /// 窗口壳层里调用：居中、阻塞、跟随主题的 PDF 导出配置弹窗。
    pub(super) fn pdf_export_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.pdf_export_dialog.open {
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
        let mut confirm = std::mem::take(&mut self.pdf_export_dialog.confirm_on_next_frame);
        let mut cancel = false;
        let mut reset = false;
        let mut ai_precheck = false;
        let mut browse = false;
        let mut pick_placeholder: Option<&'static str> = None;
        let screen = ctx.content_rect();
        let doc_title = self.doc.title();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }

        // 自绘遮罩拦截背景输入；弹窗本体用固定宽度的无标题栏 Window，
        // 避免 auto-sized Modal 与两列 ScrollArea 的尺寸反馈。
        egui::Area::new(egui::Id::unique("markd_pdf_export_dialog_backdrop"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Middle)
            .interactable(true)
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                let screen_rect = ctx.content_rect();
                ui.painter().rect_filled(screen_rect, 0.0, backdrop);
                let resp = ui.interact(
                    screen_rect,
                    egui::Id::unique("markd_pdf_export_dialog_backdrop_click"),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    cancel = true;
                }
            });
        let mut open = true;
        egui::Window::new("导出 PDF")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(780.0)
            .constrain(true)
            .frame(frame)
            .show(ctx, |ui| {
                let p = ui.painter();
                let hdr_y = ui.cursor().top();

                // 头部：淡色圆角文档图标 + 标题 / 副标题。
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
                let lx = icon_rect.left() + 9.0;
                let ly = icon_rect.top() + 7.0;
                p.rect_stroke(
                    egui::Rect::from_min_size(egui::pos2(lx, ly), egui::vec2(12.0, 16.0)),
                    2.0,
                    egui::Stroke::new(1.4, theme.accent),
                    egui::StrokeKind::Inside,
                );
                for k in 0..3 {
                    let y = ly + 4.0 + k as f32 * 3.4;
                    p.line_segment(
                        [egui::pos2(lx + 3.0, y), egui::pos2(lx + 9.0, y)],
                        egui::Stroke::new(1.1, theme.accent),
                    );
                }
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 1.0),
                    egui::Align2::LEFT_TOP,
                    "导出 PDF",
                    egui::FontId::proportional(16.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "设置页面、字体与页眉页脚，再保存到本地",
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                ui.add_space(40.0);

                let max_h = (screen.height() - 190.0).clamp(280.0, 620.0);
                egui::ScrollArea::vertical()
                    .max_height(max_h)
                    .show(ui, |ui| {
                        let d = &mut self.pdf_export_dialog;
                        let o = &mut d.options;
                        ui.columns(2, |columns| {
                            // 左列：路径、页面与页边距
                            {
                                let ui = &mut columns[0];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);

                                section(ui, &theme, dark, "导出位置", |ui| {
                                    ui.horizontal(|ui| {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut d.target)
                                                .hint_text("输入完整路径，如 ~/Documents/报告.pdf")
                                                .desired_width(ui.available_width() - 70.0),
                                        );
                                        if resp.has_focus() {
                                            d.focused_hf = HeaderFooterField::Footer;
                                        }
                                        if ui.button("浏览…").clicked() {
                                            browse = true;
                                        }
                                    });
                                    if !d.error.is_empty() {
                                        ui.add_space(3.0);
                                        ui.label(
                                            RichText::new(d.error.clone())
                                                .small()
                                                .color(theme.accent),
                                        );
                                    }
                                });
                                ui.add_space(8.0);

                                section(ui, &theme, dark, "页面", |ui| {
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "纸张");
                                        egui::ComboBox::from_id_salt("markd_pdf_paper")
                                            .selected_text(o.paper.label())
                                            .width(90.0)
                                            .show_ui(ui, |ui| {
                                                for paper in PaperSize::ALL {
                                                    if ui
                                                        .selectable_label(
                                                            o.paper == *paper,
                                                            paper.label(),
                                                        )
                                                        .clicked()
                                                    {
                                                        o.paper = *paper;
                                                    }
                                                }
                                            });
                                        ui.add_space(12.0);
                                        field_label(ui, &theme, "方向");
                                        if pill_button(ui, &theme, dark, "纵向", !o.landscape) {
                                            o.landscape = false;
                                        }
                                        ui.add_space(3.0);
                                        if pill_button(ui, &theme, dark, "横向", o.landscape) {
                                            o.landscape = true;
                                        }
                                    });
                                    ui.add_space(5.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "缩放");
                                        ui.add(
                                            egui::Slider::new(&mut o.scale, 0.5..=2.0)
                                                .show_value(false),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{:.0}%",
                                                o.clamped_scale() * 100.0
                                            ))
                                            .small()
                                            .color(theme.dim),
                                        );
                                    });
                                });
                                ui.add_space(8.0);

                                section(ui, &theme, dark, "页边距（毫米）", |ui| {
                                    let mut synced = None;
                                    ui.horizontal(|ui| {
                                        for (label, value) in [
                                            ("上", &mut o.margin_top),
                                            ("下", &mut o.margin_bottom),
                                        ] {
                                            field_label(ui, &theme, label);
                                            let resp = ui.add_sized(
                                                [86.0, 0.0],
                                                egui::DragValue::new(value)
                                                    .range(0.0..=50.0)
                                                    .speed(0.5)
                                                    .suffix(" mm")
                                                    .fixed_decimals(0),
                                            );
                                            if resp.changed() {
                                                synced = Some((*value).clamp(0.0, 50.0));
                                            }
                                            ui.add_space(10.0);
                                        }
                                        ui.checkbox(&mut o.sync_margins, "四边同步");
                                    });
                                    ui.horizontal(|ui| {
                                        for (label, value) in [
                                            ("左", &mut o.margin_left),
                                            ("右", &mut o.margin_right),
                                        ] {
                                            field_label(ui, &theme, label);
                                            let resp = ui.add_sized(
                                                [86.0, 0.0],
                                                egui::DragValue::new(value)
                                                    .range(0.0..=50.0)
                                                    .speed(0.5)
                                                    .suffix(" mm")
                                                    .fixed_decimals(0),
                                            );
                                            if resp.changed() {
                                                synced = Some((*value).clamp(0.0, 50.0));
                                            }
                                            ui.add_space(10.0);
                                        }
                                    });
                                    if let Some(v) = synced
                                        && o.sync_margins
                                    {
                                        o.margin_top = v;
                                        o.margin_bottom = v;
                                        o.margin_left = v;
                                        o.margin_right = v;
                                    }
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "快捷预设");
                                        for (label, mm) in [
                                            ("紧凑 10", 10.0),
                                            ("标准 18", 18.0),
                                            ("宽松 28", 28.0),
                                        ] {
                                            if pill_button(
                                                ui,
                                                &theme,
                                                dark,
                                                label,
                                                (o.margin_top - mm).abs() < 0.01
                                                    && (o.margin_left - mm).abs() < 0.01,
                                            ) {
                                                o.margin_top = mm;
                                                o.margin_bottom = mm;
                                                o.margin_left = mm;
                                                o.margin_right = mm;
                                            }
                                            ui.add_space(3.0);
                                        }
                                    });
                                });
                            }
                            // 右列：字体排版与页眉页脚
                            {
                                let ui = &mut columns[1];
                                ui.style_mut().spacing.item_spacing = egui::vec2(8.0, 6.0);

                                section(ui, &theme, dark, "字体与排版", |ui| {
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "字体");
                                        let current = FONT_PRESETS
                                            .iter()
                                            .position(|(_, stack)| *stack == o.font_family.trim());
                                        let mut selected = current.unwrap_or(FONT_PRESETS.len());
                                        let labels: Vec<&str> = FONT_PRESETS
                                            .iter()
                                            .map(|(name, _)| *name)
                                            .chain(std::iter::once("自定义字体栈"))
                                            .collect();
                                        let mut changed = false;
                                        egui::ComboBox::from_id_salt("markd_pdf_font_preset")
                                            .selected_text(labels[selected])
                                            .width(160.0)
                                            .show_ui(ui, |ui| {
                                                for (idx, label) in labels.iter().enumerate() {
                                                    if ui
                                                        .selectable_label(selected == idx, *label)
                                                        .clicked()
                                                    {
                                                        selected = idx;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        if changed {
                                            d.custom_font = selected == FONT_PRESETS.len();
                                            if !d.custom_font {
                                                o.font_family =
                                                    FONT_PRESETS[selected].1.to_string();
                                            }
                                        }
                                    });
                                    if d.custom_font {
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::TextEdit::singleline(&mut o.font_family)
                                                .hint_text("CSS font-family，如 Georgia,serif")
                                                .desired_width(ui.available_width()),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "字号");
                                        ui.add(
                                            egui::DragValue::new(&mut o.font_size)
                                                .range(8.0..=28.0)
                                                .speed(0.2)
                                                .suffix(" pt")
                                                .fixed_decimals(0),
                                        );
                                        ui.add_space(12.0);
                                        field_label(ui, &theme, "行距");
                                        ui.add(
                                            egui::DragValue::new(&mut o.line_height)
                                                .range(1.0..=2.6)
                                                .speed(0.02)
                                                .fixed_decimals(2),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut o.include_toc, "包含目录");
                                        ui.add_space(12.0);
                                        ui.checkbox(&mut o.print_background, "打印背景");
                                    });
                                });
                                ui.add_space(8.0);

                                section(ui, &theme, dark, "页眉与页脚", |ui| {
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "页眉");
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut o.header)
                                                .hint_text("{title} · {date}")
                                                .desired_width(ui.available_width()),
                                        );
                                        if r.has_focus() {
                                            d.focused_hf = HeaderFooterField::Header;
                                        }
                                    });
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "页脚");
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut o.footer)
                                                .hint_text("{title} · 第 {page} / {total} 页")
                                                .desired_width(ui.available_width()),
                                        );
                                        if r.has_focus() {
                                            d.focused_hf = HeaderFooterField::Footer;
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "页眉字号");
                                        ui.add(
                                            egui::DragValue::new(&mut o.header_font_size)
                                                .range(7.0..=16.0)
                                                .speed(0.2)
                                                .suffix(" pt")
                                                .fixed_decimals(0),
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("每页自动重复").small().color(theme.dim),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        field_label(ui, &theme, "插入变量");
                                        for token in ["{title}", "{date}", "{page}", "{total}"] {
                                            if pill_button(ui, &theme, dark, token, false) {
                                                pick_placeholder = Some(token);
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });
                                    ui.add_space(7.0);
                                    egui::Frame::new()
                                        .fill(if dark {
                                            Color32::from_rgb(0x23, 0x1e, 0x33)
                                        } else {
                                            Color32::WHITE
                                        })
                                        .stroke(egui::Stroke::new(1.0, theme.border))
                                        .corner_radius(egui::CornerRadius::same(8))
                                        .inner_margin(egui::Margin::symmetric(12, 8))
                                        .show(ui, |ui| {
                                            let h = preview_text(&o.header, &doc_title);
                                            if !h.trim().is_empty() {
                                                ui.label(RichText::new(h).small().color(theme.dim));
                                                ui.separator();
                                            }
                                            ui.label(
                                                RichText::new("正文预览：标题、段落、代码与图片")
                                                    .small()
                                                    .color(theme.text),
                                            );
                                            let f = preview_text(&o.footer, &doc_title);
                                            if !f.trim().is_empty() {
                                                ui.separator();
                                                ui.label(RichText::new(f).small().color(theme.dim));
                                            }
                                        });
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
                        if themed_button(ui, ctx, &theme, dark, "开始导出", true) {
                            confirm = true;
                        }
                        ui.add_space(8.0);
                        if themed_button(ui, ctx, &theme, dark, "取消", false) {
                            cancel = true;
                        }
                    });
                });
            });

        if let Some(token) = pick_placeholder {
            let d = &mut self.pdf_export_dialog;
            let field = match d.focused_hf {
                HeaderFooterField::Header => &mut d.options.header,
                HeaderFooterField::Footer => &mut d.options.footer,
            };
            if !field.contains(token) {
                if !field.is_empty() && !field.ends_with(' ') {
                    field.push(' ');
                }
                field.push_str(token);
            }
        }
        if reset {
            self.pdf_export_dialog.options = PdfOptions::default();
            self.pdf_export_dialog.custom_font = false;
            self.pdf_export_dialog.error.clear();
            self.pdf_export_dialog.save();
        }
        // 原生对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
        if browse {
            let name = Self::pdf_default_file_stem(&self.doc);
            if let Some(path) = rfd::FileDialog::new()
                .set_title("保存 PDF")
                .set_file_name(format!("{name}.pdf"))
                .add_filter("PDF 文档", &["pdf"])
                .save_file()
            {
                self.pdf_export_dialog.target = path.to_string_lossy().to_string();
                self.pdf_export_dialog.error.clear();
            }
        }
        if ai_precheck {
            self.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::Pdf);
        }
        if confirm {
            let target = self.pdf_export_dialog.target.trim().to_string();
            let mut target = PathBuf::from(target);
            if target.as_os_str().is_empty() {
                self.pdf_export_dialog.error = "请填写导出路径".to_string();
            } else {
                if target.extension().and_then(|e| e.to_str()) != Some("pdf") {
                    target.set_extension("pdf");
                }
                if let Some(parent) = target.parent()
                    && !parent.as_os_str().is_empty()
                    && let Err(e) = std::fs::create_dir_all(parent)
                {
                    self.pdf_export_dialog.error = format!("无法创建目标目录：{e}");
                } else {
                    let options = self.pdf_export_dialog.options.clone();
                    self.pdf_export_dialog.open = false;
                    self.pdf_export_dialog.error.clear();
                    self.pdf_export_dialog.save();
                    self.export_pdf_to(ctx, target, options);
                }
            }
        }
        if cancel || !open {
            self.pdf_export_dialog.open = false;
        }
    }
}
