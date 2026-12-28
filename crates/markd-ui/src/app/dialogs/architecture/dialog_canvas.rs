use super::*;
use markd_ui_architecture::{ArchitectureStyle, CanvasWatermark};

/// 画布背景颜色选择结果。
pub(crate) enum BgPick {
    /// 跟随当前主题背景色。
    Themed,
    Color(egui::Color32),
}

const CANVAS_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 120, 255);

/// 画布尺寸预设（宽, 高，世界坐标像素）。
const CANVAS_SIZE_PRESETS: [(&str, f32, f32); 6] = [
    ("A4 横向", 1123.0, 794.0),
    ("A4 纵向", 794.0, 1123.0),
    ("A3 横向", 1587.0, 1123.0),
    ("A5 横向", 874.0, 620.0),
    ("16:9 演示", 1280.0, 720.0),
    ("4:3 演示", 1024.0, 768.0),
];

/// 背景颜色下拉里的预设色板。
const BG_SWATCHES: [(&str, egui::Color32); 10] = [
    ("纯白", egui::Color32::from_rgb(0xFF, 0xFF, 0xFF)),
    ("浅灰", egui::Color32::from_rgb(0xF5, 0xF6, 0xF8)),
    ("米黄", egui::Color32::from_rgb(0xFD, 0xF6, 0xE3)),
    ("浅蓝", egui::Color32::from_rgb(0xEE, 0xF5, 0xFF)),
    ("浅绿", egui::Color32::from_rgb(0xEF, 0xF8, 0xF1)),
    ("浅粉", egui::Color32::from_rgb(0xFD, 0xF0, 0xF3)),
    ("浅紫", egui::Color32::from_rgb(0xF3, 0xF0, 0xFF)),
    ("深灰", egui::Color32::from_rgb(0x2B, 0x30, 0x38)),
    ("深蓝", egui::Color32::from_rgb(0x1E, 0x29, 0x3B)),
    ("墨绿", egui::Color32::from_rgb(0x16, 0x2B, 0x24)),
];

/// 网格大小下拉里的可选间距（世界坐标像素）。
const GRID_STEPS: [f32; 4] = [10.0, 20.0, 40.0, 80.0];

/// 画布页「背景颜色」下拉按钮。
pub(crate) fn canvas_background_button(
    ui: &mut egui::Ui,
    current: Option<egui::Color32>,
    style: &ArchitectureStyle,
    size: egui::Vec2,
) -> Option<BgPick> {
    menu_ribbon_button(
        ui,
        "arch_canvas_bg_menu",
        "canvas-bg",
        "背景颜色",
        size,
        |ui| {
            ui.set_width(224.0);
            ui.label(
                egui::RichText::new("背景颜色")
                    .strong()
                    .color(ui.visuals().text_color()),
            );
            ui.add_space(2.0);
            let mut picked: Option<BgPick> = None;
            if ui
                .selectable_label(current.is_none(), "默认（跟随主题背景）")
                .clicked()
            {
                picked = Some(BgPick::Themed);
                ui.close();
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for (name, color) in BG_SWATCHES {
                    let selected = current == Some(color);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(30.0, 26.0), egui::Sense::click());
                    let visuals = ui.visuals().clone();
                    let painter = ui.painter();
                    if resp.hovered() {
                        painter.rect_filled(rect.expand(2.0), 5.0, visuals.widgets.hovered.bg_fill);
                    }
                    painter.rect_filled(rect.shrink(3.0), 4.0, color);
                    painter.rect_stroke(
                        rect.shrink(3.0),
                        4.0,
                        egui::Stroke::new(
                            if selected { 2.0 } else { 1.0 },
                            if selected {
                                CANVAS_ACCENT
                            } else {
                                visuals.widgets.noninteractive.bg_stroke.color
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let resp = resp.on_hover_text(name);
                    if resp.clicked() {
                        picked = Some(BgPick::Color(color));
                        ui.close();
                    }
                }
            });
            ui.separator();
            let mut custom = current.unwrap_or(style.background);
            ui.horizontal(|ui| {
                ui.label("自定义");
                if markd_ui_color_picker::color_button_rgba(
                    ui,
                    ("arch_canvas_bg_custom",),
                    &picker_theme(ui),
                    &mut custom,
                )
                .changed
                {
                    picked = Some(BgPick::Color(custom));
                }
            });
            picked
        },
    )
    .flatten()
}

/// 画布页「网格大小」下拉按钮。
pub(crate) fn canvas_grid_size_button(
    ui: &mut egui::Ui,
    current: f32,
    size: egui::Vec2,
) -> Option<f32> {
    menu_ribbon_button(
        ui,
        "arch_canvas_grid_step_menu",
        "canvas-grid-size",
        "网格大小",
        size,
        |ui| {
            ui.set_width(150.0);
            ui.label(
                egui::RichText::new("网格大小")
                    .strong()
                    .color(ui.visuals().text_color()),
            );
            ui.separator();
            let mut picked = None;
            for step in GRID_STEPS {
                let selected = (current - step).abs() < 0.5;
                let label = format!("{} px{}", step, if selected { "  ✓" } else { "" });
                if ui.selectable_label(selected, label).clicked() {
                    picked = Some(step);
                    ui.close();
                }
            }
            picked
        },
    )
    .flatten()
}

impl ArchitectureDialog {
    /// 打开「画布大小」弹窗，带入当前页面尺寸。
    pub(crate) fn open_canvas_size_dialog(&mut self) {
        self.canvas_size_w = self.canvas.page_size.x;
        self.canvas_size_h = self.canvas.page_size.y;
        self.canvas_size_dialog = true;
    }

    /// 打开「水印设置」弹窗，带入当前水印配置。
    pub(crate) fn open_canvas_watermark_dialog(&mut self) {
        self.canvas_watermark_draft = self.canvas.watermark.clone();
        self.canvas_watermark_dialog = true;
    }

    /// 「画布大小」模态弹窗：预设尺寸 + 自定义宽高。
    pub(crate) fn draw_canvas_size_modal(&mut self, ctx: &egui::Context) {
        if !self.canvas_size_dialog {
            return;
        }
        let mut open = true;
        let mut w = self.canvas_size_w;
        let mut h = self.canvas_size_h;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new("画布大小")
            .id(egui::Id::NULL.with("markd_architecture_canvas_size"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(360.0, 280.0))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("选择预设尺寸")
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (name, pw, ph) in CANVAS_SIZE_PRESETS {
                        let selected = (w - pw).abs() < 0.5 && (h - ph).abs() < 0.5;
                        if ui
                            .selectable_label(selected, format!("{name}  {pw:.0}×{ph:.0}"))
                            .clicked()
                        {
                            w = pw;
                            h = ph;
                        }
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new("自定义尺寸（像素）")
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("宽");
                    ui.add(
                        egui::DragValue::new(&mut w)
                            .range(200.0..=8000.0)
                            .speed(2.0)
                            .suffix(" px"),
                    );
                    ui.add_space(8.0);
                    ui.label("高");
                    ui.add(
                        egui::DragValue::new(&mut h)
                            .range(200.0..=8000.0)
                            .speed(2.0)
                            .suffix(" px"),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "确定后会在画布上显示页面边框，并作为打印分隔线的分页尺寸。",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            });

        if confirm {
            let pw = w.clamp(200.0, 8000.0);
            let ph = h.clamp(200.0, 8000.0);
            self.canvas.page_size = egui::vec2(pw, ph);
            self.canvas.show_page_border = true;
            self.canvas_size_dialog = false;
            self.image_notice = Some(format!("画布大小：{pw:.0} × {ph:.0} px"));
        } else if cancel || !open {
            self.canvas_size_dialog = false;
        } else {
            self.canvas_size_w = w;
            self.canvas_size_h = h;
        }
    }

    /// 「水印设置」模态弹窗：文字、字号、颜色、不透明度、角度，确认后写入画布水印。
    pub(crate) fn draw_canvas_watermark_modal(&mut self, ctx: &egui::Context) {
        if !self.canvas_watermark_dialog {
            return;
        }
        let mut open = true;
        let mut draft: CanvasWatermark = self.canvas_watermark_draft.clone();
        let mut confirm = false;
        let mut cancel = false;
        let mut clear = false;

        egui::Window::new("水印设置")
            .id(egui::Id::NULL.with("markd_architecture_canvas_watermark"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(400.0, 300.0))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.checkbox(&mut draft.enabled, "显示画布水印");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("水印文字");
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.text)
                            .hint_text("例如：内部资料 / 草稿")
                            .desired_width(240.0),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("字号");
                    ui.add(
                        egui::DragValue::new(&mut draft.size)
                            .range(12.0..=160.0)
                            .speed(0.5)
                            .suffix(" px"),
                    );
                    ui.add_space(10.0);
                    ui.label("颜色");
                    markd_ui_color_picker::color_button_rgba(
                        ui,
                        ("arch_watermark_color",),
                        &picker_theme(ui),
                        &mut draft.color,
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("不透明度");
                    ui.add(
                        egui::Slider::new(&mut draft.opacity, 0.03..=1.0)
                            .show_value(true)
                            .fixed_decimals(2),
                    );
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label("倾斜角度");
                    ui.add(
                        egui::Slider::new(&mut draft.angle, -90.0..=90.0)
                            .suffix("°")
                            .show_value(true),
                    );
                });
                ui.add_space(6.0);
                // 小预览条：用画布底色预览水印的透明度与颜色。
                let (preview_rect, _) =
                    ui.allocate_exact_size(egui::vec2(360.0, 46.0), egui::Sense::hover());
                let painter = ui.painter().with_clip_rect(preview_rect);
                painter.rect_filled(preview_rect, 4.0, ui.visuals().extreme_bg_color);
                if draft.enabled && !draft.text.trim().is_empty() {
                    let color = draft.color.gamma_multiply(draft.opacity.clamp(0.03, 1.0));
                    let galley = painter.layout_no_wrap(
                        draft.text.clone(),
                        egui::FontId::proportional(draft.size.clamp(12.0, 40.0)),
                        color,
                    );
                    let pos = preview_rect.center() - galley.size() * 0.5;
                    let mut shape = egui::epaint::TextShape::new(pos, galley, color);
                    shape.angle = draft.angle.clamp(-90.0, 90.0).to_radians();
                    painter.add(egui::Shape::Text(shape));
                } else {
                    painter.text(
                        preview_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "水印预览",
                        egui::FontId::proportional(11.0),
                        ui.visuals().weak_text_color(),
                    );
                }
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("清除水印").clicked() {
                        clear = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            });

        if confirm {
            draft.size = draft.size.clamp(12.0, 160.0);
            draft.opacity = draft.opacity.clamp(0.03, 1.0);
            draft.angle = draft.angle.clamp(-90.0, 90.0);
            if draft.enabled && draft.text.trim().is_empty() {
                self.image_notice = Some("请输入水印文字".to_string());
                self.canvas_watermark_draft = draft;
            } else {
                self.canvas.watermark = draft.clone();
                self.canvas_watermark_draft = draft;
                self.canvas_watermark_dialog = false;
                self.image_notice = Some(if self.canvas.watermark.enabled {
                    format!("已设置水印：{}", self.canvas.watermark.text.trim())
                } else {
                    "已关闭水印".to_string()
                });
            }
        } else if clear {
            self.canvas.watermark.enabled = false;
            self.canvas.watermark.text.clear();
            self.canvas_watermark_draft = self.canvas.watermark.clone();
            self.canvas_watermark_dialog = false;
            self.image_notice = Some("已清除水印".to_string());
        } else if cancel || !open {
            self.canvas_watermark_dialog = false;
        } else {
            self.canvas_watermark_draft = draft;
        }
    }
}
