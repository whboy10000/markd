//! 「编辑文档元数据」弹窗：1:1 对齐参考页 `markdown-toolbar.html` 的 `.yfm-dlg`。
//!
//! 结构：头部（图标 / 标题 / 强类型胶囊 / 关闭）+ AI 属性预留横条 +
//! 左侧四段表单（核心信息 / 分类与检索 / 发布与模板 / 自定义属性）+
//! 右侧实时预览卡片与 YAML 源码 + 底部取消 / 插入·更新按钮。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::super::*;
use super::image_insert::paint_soft_shadow;
use crate::render::{YfmIcon, draw_yfm_icon, yfm_preview_card};
use crate::yfm::{YfmCustom, YfmState};
use egui::{Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Clone)]
pub struct YfmModal {
    pub editing: bool,
    pub state: YfmState,
    pub tag_input: String,
    pub cat_input: String,
    pub alias_input: String,
    pub chip_focus: [bool; 3],
    pub custom_focus: Option<usize>,
    pub focus_title: bool,
    pub copied_until: Option<f64>,
}

impl YfmModal {
    pub fn new(editing: bool, state: YfmState) -> Self {
        Self {
            editing,
            state: state.normalize(),
            tag_input: String::new(),
            cat_input: String::new(),
            alias_input: String::new(),
            chip_focus: [false; 3],
            custom_focus: None,
            focus_title: true,
            copied_until: None,
        }
    }

    fn flush_chips(&mut self) {
        for (i, input) in [
            &mut self.tag_input,
            &mut self.cat_input,
            &mut self.alias_input,
        ]
        .into_iter()
        .enumerate()
        {
            commit_chips(input, chip_vec_mut(&mut self.state, i));
        }
    }
}

pub enum YfmAction {
    None,
    Close,
    Toast(String),
    Commit { editing: bool, state: YfmState },
}

fn chip_vec_mut(st: &mut YfmState, idx: usize) -> &mut Vec<String> {
    match idx {
        0 => &mut st.tags,
        1 => &mut st.categories,
        _ => &mut st.aliases,
    }
}

fn commit_chips(input: &mut String, vec: &mut Vec<String>) {
    if input.trim().is_empty() {
        input.clear();
        return;
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch == ',' || ch == '，' || ch == '\n' {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    parts.push(cur);
    for p in parts {
        let p = p.trim().to_string();
        if p.is_empty() || vec.contains(&p) {
            continue;
        }
        if vec.len() >= 30 {
            break;
        }
        vec.push(p);
    }
    input.clear();
}

struct YfmPal {
    card: Color32,
    pill: Color32,
    line: Color32,
    line_strong: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    a: Color32,
    a2: Color32,
    y_ink: Color32,
    mask: Color32,
    err: Color32,
    dark: bool,
}

impl YfmPal {
    fn new(dark: bool) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                card: rgba(22, 28, 47, 255),
                pill: rgba(255, 255, 255, 15),
                line: rgba(255, 255, 255, 18),
                line_strong: rgba(255, 255, 255, 33),
                ink: rgba(231, 235, 245, 255),
                ink_soft: rgba(170, 180, 204, 255),
                muted: rgba(107, 119, 150, 255),
                a: rgba(139, 92, 246, 255),
                a2: rgba(167, 139, 250, 255),
                y_ink: rgba(216, 180, 254, 255),
                mask: rgba(3, 5, 14, 194),
                err: rgba(244, 63, 94, 255),
                dark: true,
            }
        } else {
            Self {
                card: rgba(255, 255, 255, 255),
                pill: rgba(239, 242, 249, 255),
                line: rgba(20, 30, 60, 18),
                line_strong: rgba(20, 30, 60, 31),
                ink: rgba(27, 34, 51, 255),
                ink_soft: rgba(90, 100, 120, 255),
                muted: rgba(154, 163, 184, 255),
                a: rgba(109, 40, 217, 255),
                a2: rgba(167, 139, 250, 255),
                y_ink: rgba(109, 40, 217, 255),
                mask: rgba(11, 17, 40, 117),
                err: rgba(225, 29, 72, 255),
                dark: false,
            }
        }
    }
    fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_unmultiplied(
            f(a.r(), b.r()),
            f(a.g(), b.g()),
            f(a.b(), b.b()),
            f(a.a(), b.a()),
        )
    }
    fn alpha(c: Color32, a: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
    }
}

fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

fn mono(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Monospace)
}

fn wrap_text(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
    lh: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_w;
    // egui 的 line_height 是物理像素，不是倍率，漏乘字号会导致多行文字叠成一团。
    let lh_px = (font.size * lh).max(font.size);
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color,
            line_height: Some(lh_px),
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

fn rich_line(
    painter: &egui::Painter,
    parts: &[(String, FontId, Color32)],
    max_w: f32,
    lh: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_w;
    for (text, font, color) in parts {
        // line_height 是物理像素，这里把 1.55 这类倍率换算成行高。
        let lh_px = (font.size * lh).max(font.size);
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: font.clone(),
                color: *color,
                line_height: Some(lh_px),
                ..Default::default()
            },
        );
    }
    painter.layout_job(job)
}

fn dashed_rect(painter: &egui::Painter, rect: Rect, radius: f32, color: Color32) {
    // 手绘虚线圆角边框：沿四条边按 4px 实 / 3px 空排布，四角用短折线连接。
    let p = painter;
    let r = radius.min(rect.height() * 0.5);
    let mut x = rect.left() + r;
    while x < rect.right() - r {
        let x2 = (x + 4.0).min(rect.right() - r);
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x2, rect.top())],
            Stroke::new(1.0, color),
        );
        p.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x2, rect.bottom())],
            Stroke::new(1.0, color),
        );
        x += 7.0;
    }
    let mut y = rect.top() + r;
    while y < rect.bottom() - r {
        let y2 = (y + 4.0).min(rect.bottom() - r);
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.left(), y2)],
            Stroke::new(1.0, color),
        );
        p.line_segment(
            [Pos2::new(rect.right(), y), Pos2::new(rect.right(), y2)],
            Stroke::new(1.0, color),
        );
        y += 7.0;
    }
    // 圆角弧线
    for (cx, cy, a0) in [
        (rect.left() + r, rect.top() + r, std::f32::consts::PI),
        (rect.right() - r, rect.top() + r, std::f32::consts::PI * 1.5),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (
            rect.left() + r,
            rect.bottom() - r,
            std::f32::consts::FRAC_PI_2,
        ),
    ] {
        let pts: Vec<Pos2> = (0..=4)
            .map(|k| {
                let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / 4.0;
                Pos2::new(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(1.0, color)));
    }
}

fn section_header(ui: &mut egui::Ui, pal: &YfmPal, title: &str, hint: &str) {
    let p = ui.painter();
    let tg = p.layout_no_wrap(title.to_string(), bold(11.5), pal.ink);
    let hg = p.layout_no_wrap(hint.to_string(), FontId::proportional(9.0), pal.muted);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, tg.size().y.max(15.0)), Sense::hover());
    let p = ui.painter();
    p.galley(
        Pos2::new(rect.left(), rect.center().y - tg.size().y * 0.5),
        tg,
        pal.ink,
    );
    p.galley(
        Pos2::new(
            rect.right() - hg.size().x,
            rect.center().y - hg.size().y * 0.5,
        ),
        hg,
        pal.muted,
    );
    ui.add_space(7.0);
}

fn field_label(ui: &mut egui::Ui, pal: &YfmPal, label: &str) {
    let p = ui.painter();
    let lg = p.layout_no_wrap(label.to_string(), bold(9.5), pal.ink_soft);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, lg.size().y.max(12.0)), Sense::hover());
    let p = ui.painter();
    p.galley(
        Pos2::new(rect.left(), rect.center().y - lg.size().y * 0.5),
        lg,
        pal.ink_soft,
    );
    ui.add_space(4.0);
}

fn text_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    text: &mut String,
    placeholder: &str,
    pal: &YfmPal,
    title_style: bool,
    mono_style: bool,
) -> egui::Response {
    let id = ui.make_persistent_id(("yfm_field", id_salt));
    let font = if title_style {
        bold(13.0)
    } else if mono_style {
        mono(10.5)
    } else {
        FontId::proportional(11.5)
    };
    let frame = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line_strong))
        .corner_radius(9.0)
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 4,
            bottom: 4,
        });
    let resp = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let inner_h = if title_style { 24.0 } else { 23.0 };
            ui.add_sized(
                Vec2::new(ui.available_width(), inner_h),
                egui::TextEdit::singleline(text)
                    .id(id)
                    .font(font)
                    .text_color(pal.ink)
                    .hint_text(placeholder)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::same(0)),
            )
        })
        .inner;
    let rect = resp.rect.expand2(Vec2::new(10.0, 4.0));
    if resp.has_focus() {
        let p = ui.painter();
        p.rect_stroke(
            rect,
            9.0,
            Stroke::new(1.0, pal.a),
            egui::StrokeKind::Outside,
        );
        p.rect_stroke(
            rect.expand(4.0),
            12.0,
            Stroke::new(3.0, YfmPal::alpha(pal.y_ink, 0.13)),
            egui::StrokeKind::Outside,
        );
    }
    resp
}

fn description_field(ui: &mut egui::Ui, text: &mut String, pal: &YfmPal) -> egui::Response {
    let id = ui.make_persistent_id("yfm_description");
    let frame = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line_strong))
        .corner_radius(9.0)
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 6,
            bottom: 6,
        });
    let resp = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::TextEdit::multiline(text)
                    .id(id)
                    .font(FontId::proportional(11.0))
                    .text_color(pal.ink)
                    .hint_text("文章摘要或描述，常用于搜索与列表页展示")
                    .desired_rows(2)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::same(0))
                    .desired_width(f32::INFINITY),
            )
        })
        .inner;
    let rect = resp.rect.expand2(Vec2::new(10.0, 6.0));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            9.0,
            Stroke::new(1.0, pal.a),
            egui::StrokeKind::Outside,
        );
    }
    resp
}

fn chip_style(kind: usize, pal: &YfmPal) -> Color32 {
    match kind {
        0 => pal.y_ink,
        1 => pal.y_ink,
        _ => pal.y_ink,
    }
}

fn chip_input(ui: &mut egui::Ui, pal: &YfmPal, modal: &mut YfmModal, kind: usize) -> bool {
    let placeholder = match kind {
        0 => "输入标签后按回车，如 Rust, EGUI",
        1 => "输入分类后按回车，如 技术笔记",
        _ => "双链跳转使用的替代名称",
    };
    let input_id = ui.make_persistent_id(("yfm_chip_input", kind));
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;
    let frame = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line_strong))
        .corner_radius(10.0)
        .inner_margin(Margin {
            left: 6,
            right: 6,
            top: 3,
            bottom: 3,
        });
    let box_resp = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
            let vec = chip_vec_mut(&mut modal.state, kind);
            for (i, val) in vec.iter().enumerate() {
                let f = bold(10.0);
                let g = ui
                    .painter()
                    .layout_no_wrap(val.clone(), f, chip_style(kind, pal));
                let w = (g.size().x + 8.0 + 18.0).max(34.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 23.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(
                    rect,
                    6.0,
                    YfmPal::mix(pal.card, pal.y_ink, if pal.dark { 0.16 } else { 0.09 }),
                );
                p.rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(
                        1.0,
                        YfmPal::mix(pal.card, pal.y_ink, if pal.dark { 0.24 } else { 0.15 }),
                    ),
                    egui::StrokeKind::Inside,
                );
                p.galley(
                    Pos2::new(rect.left() + 8.0, rect.center().y - g.size().y * 0.5),
                    g,
                    chip_style(kind, pal),
                );
                let x_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - 18.0, rect.top() + 3.5),
                    Vec2::splat(16.0),
                );
                let xr = ui.interact(x_rect, input_id.with(("chip_del", kind, i)), Sense::click());
                if xr.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().circle_filled(
                        x_rect.center(),
                        8.0,
                        YfmPal::alpha(pal.y_ink, 0.15),
                    );
                }
                let xc =
                    YfmPal::alpha(chip_style(kind, pal), if xr.hovered() { 1.0 } else { 0.55 });
                draw_yfm_icon(
                    ui.painter(),
                    YfmIcon::X,
                    Rect::from_center_size(x_rect.center(), Vec2::splat(9.0)),
                    xc,
                );
                if xr.clicked() {
                    remove_idx = Some(i);
                }
            }
            let input = match kind {
                0 => &mut modal.tag_input,
                1 => &mut modal.cat_input,
                _ => &mut modal.alias_input,
            };
            let inp_resp = ui
                .horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new(130.0, 23.0),
                        egui::TextEdit::singleline(input)
                            .id(input_id)
                            .font(FontId::proportional(11.0))
                            .text_color(pal.ink)
                            .hint_text(placeholder)
                            .frame(egui::Frame::NONE)
                            .margin(Margin::same(0)),
                    )
                })
                .inner;
            if inp_resp.has_focus() {
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let comma = ui.input(|i| {
                    i.events.iter().any(|e| match e {
                        egui::Event::Text(t) => t.contains(',') || t.contains('，'),
                        _ => false,
                    })
                });
                if enter || comma {
                    let vec = chip_vec_mut(&mut modal.state, kind);
                    commit_chips(input, vec);
                    changed = true;
                } else if ui.input(|i| i.key_pressed(egui::Key::Backspace)) && input.is_empty() {
                    let vec = chip_vec_mut(&mut modal.state, kind);
                    if vec.pop().is_some() {
                        changed = true;
                    }
                }
            }
            let now = inp_resp.has_focus();
            if modal.chip_focus[kind] && !now && !input.trim().is_empty() {
                let vec = chip_vec_mut(&mut modal.state, kind);
                commit_chips(input, vec);
                changed = true;
            }
            modal.chip_focus[kind] = now;
        });
    });
    if let Some(i) = remove_idx {
        let vec = chip_vec_mut(&mut modal.state, kind);
        if i < vec.len() {
            vec.remove(i);
            changed = true;
        }
    }
    let box_rect = box_resp.response.rect;
    let focused = ui.ctx().memory(|m| m.has_focus(input_id));
    if focused {
        ui.painter().rect_stroke(
            box_rect,
            10.0,
            Stroke::new(1.0, pal.a),
            egui::StrokeKind::Outside,
        );
        ui.painter().rect_stroke(
            box_rect.expand(4.0),
            13.0,
            Stroke::new(3.0, YfmPal::alpha(pal.y_ink, 0.13)),
            egui::StrokeKind::Outside,
        );
    }
    if box_resp.response.clicked() {
        ui.ctx().memory_mut(|m| m.request_focus(input_id));
    }
    changed
}

fn status_segmented(ui: &mut egui::Ui, pal: &YfmPal, state: &mut YfmState) -> bool {
    let mut changed = false;
    let w = 190.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 33.0), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, pal.pill);
    ui.painter().rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0, pal.line),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(3.0);
    let bw = (inner.width() - 2.0) * 0.5;
    for (i, (label, val)) in [("已发布", "published"), ("草稿", "draft")]
        .iter()
        .enumerate()
    {
        let br = Rect::from_min_size(
            Pos2::new(inner.left() + i as f32 * (bw + 2.0), inner.top()),
            Vec2::new(bw, inner.height()),
        );
        let resp = ui.interact(br, ui.make_persistent_id(("yfm_status", i)), Sense::click());
        let on = state.status == *val;
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if on {
            paint_crisp_rounded_fill(ui.painter(), br, 7, pal.card);
        }
        let fg = if on { pal.y_ink } else { pal.ink_soft };
        let p = ui.painter();
        p.circle_filled(
            Pos2::new(br.left() + 13.0, br.center().y),
            2.5,
            YfmPal::alpha(fg, if on { 1.0 } else { 0.45 }),
        );
        let g = p.layout_no_wrap(label.to_string(), bold(10.5), fg);
        p.galley(
            Pos2::new(br.left() + 20.0, br.center().y - g.size().y * 0.5),
            g,
            fg,
        );
        if resp.clicked() && !on {
            state.status = val.to_string();
            changed = true;
        }
    }
    changed
}

fn custom_row(
    ui: &mut egui::Ui,
    pal: &YfmPal,
    index: usize,
    row: &mut YfmCustom,
    focus: bool,
) -> bool {
    let mut changed = false;
    let key_id = ui.make_persistent_id(("yfm_ckey", index));
    let val_id = ui.make_persistent_id(("yfm_cval", index));
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
    let del_w = 27.0;
    let key_w = ((w - 6.0 - 6.0 - del_w) * 0.35).max(70.0);
    let val_w = (w - key_w - 6.0 - 6.0 - del_w).max(80.0);
    let mk_frame = || {
        egui::Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(8.0)
            .inner_margin(Margin {
                left: 9,
                right: 9,
                top: 3,
                bottom: 3,
            })
    };
    let key_rect = Rect::from_min_size(rect.left_top(), Vec2::new(key_w, 30.0));
    let mut kh = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(key_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    kh.set_width(key_w);
    let resp_k = mk_frame().show(&mut kh, |ui| {
        ui.set_width(key_w - 18.0);
        ui.add_sized(
            Vec2::new(key_w - 18.0, 24.0),
            egui::TextEdit::singleline(&mut row.key)
                .id(key_id)
                .font(mono(10.5))
                .text_color(pal.ink)
                .hint_text("属性名")
                .frame(egui::Frame::NONE)
                .margin(Margin::same(0)),
        )
    });
    let kr = resp_k.inner;
    if focus {
        kr.request_focus();
    }
    if kr.has_focus() {
        ui.painter().rect_stroke(
            key_rect,
            8.0,
            Stroke::new(1.0, pal.a),
            egui::StrokeKind::Outside,
        );
    }
    let val_rect = Rect::from_min_size(
        Pos2::new(rect.left() + key_w + 6.0, rect.top()),
        Vec2::new(val_w, 30.0),
    );
    let mut vh = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(val_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    vh.set_width(val_w);
    let resp_v = mk_frame().show(&mut vh, |ui| {
        ui.set_width(val_w - 18.0);
        ui.add_sized(
            Vec2::new(val_w - 18.0, 24.0),
            egui::TextEdit::singleline(&mut row.value)
                .id(val_id)
                .font(mono(10.5))
                .text_color(pal.ink)
                .hint_text("属性值")
                .frame(egui::Frame::NONE)
                .margin(Margin::same(0)),
        )
    });
    let vr = resp_v.inner;
    if vr.has_focus() {
        ui.painter().rect_stroke(
            val_rect,
            8.0,
            Stroke::new(1.0, pal.a),
            egui::StrokeKind::Outside,
        );
    }
    if kr.changed() || vr.changed() {
        changed = true;
    }
    let del_rect = Rect::from_min_size(
        Pos2::new(rect.right() - del_w, rect.top() + 1.5),
        Vec2::splat(27.0),
    );
    let dr = ui.interact(
        del_rect,
        ui.make_persistent_id(("yfm_cdel", index)),
        Sense::click(),
    );
    if dr.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(del_rect, 7.0, YfmPal::alpha(pal.err, 0.09));
    }
    draw_yfm_icon(
        ui.painter(),
        YfmIcon::Trash,
        Rect::from_center_size(del_rect.center(), Vec2::splat(12.0)),
        if dr.hovered() { pal.err } else { pal.muted },
    );
    let _ = changed;
    dr.clicked()
}

fn gradient_button(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    rect: Rect,
    pal: &YfmPal,
    icon: Option<YfmIcon>,
    font_size: f32,
) -> bool {
    let resp = ui.interact(
        rect,
        ui.make_persistent_id(("yfm_gbtn", id)),
        Sense::click(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let r = if resp.hovered() {
        rect.translate(Vec2::new(0.0, -1.0))
    } else {
        rect
    };
    paint_soft_shadow(
        ui.painter(),
        r,
        9,
        YfmPal::alpha(pal.a, if resp.hovered() { 0.62 } else { 0.46 }),
        7.0,
        16.0,
    );
    paint_gradient_rounded(ui.painter(), r, 9, pal.a, pal.a2);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), bold(font_size), Color32::WHITE);
    let content_w = g.size().x + icon.map(|_| 17.0).unwrap_or(0.0);
    let start_x = r.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        draw_yfm_icon(
            ui.painter(),
            ic,
            Rect::from_center_size(Pos2::new(start_x + 6.5, r.center().y), Vec2::splat(13.0)),
            Color32::WHITE,
        );
    }
    ui.painter().galley(
        Pos2::new(
            start_x + icon.map(|_| 17.0).unwrap_or(0.0),
            r.center().y - g.size().y * 0.5,
        ),
        g,
        Color32::WHITE,
    );
    resp.clicked()
}

fn yaml_markup(
    ui: &mut egui::Ui,
    pal: &YfmPal,
    yaml: &str,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let line_h = 10.0 * 1.75;
    let mut add = |s: &str, font: FontId, color: Color32| {
        job.append(
            s,
            0.0,
            egui::text::TextFormat {
                font_id: font,
                color,
                line_height: Some(line_h),
                ..Default::default()
            },
        );
    };
    for (i, line) in yaml.lines().enumerate() {
        if i > 0 {
            add("\n", mono(10.0), pal.ink_soft);
        }
        if line == "---" {
            add(line, mono(10.0), pal.muted);
            continue;
        }
        if let Some(rest) = line.trim_start().strip_prefix('-') {
            let lead = &line[..line.len() - rest.len()];
            add(lead, mono(10.0), pal.muted);
            add("- ", mono(10.0), pal.muted);
            add(rest.trim_start(), mono(10.0), pal.ink_soft);
            continue;
        }
        if let Some(colon) = line.find(':') {
            let key = &line[..colon];
            if !key.trim().is_empty() {
                add(key, mono(10.0), pal.y_ink);
                add(":", mono(10.0), pal.muted);
                add(&line[colon + 1..], mono(10.0), pal.ink_soft);
                continue;
            }
        }
        add(line, mono(10.0), pal.ink_soft);
    }
    let _ = max_w;
    ui.painter().layout_job(job)
}

fn section(ui: &mut egui::Ui, pal: &YfmPal, add: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::new()
        .fill(YfmPal::mix(pal.card, pal.pill, 0.40))
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(14.0)
        .inner_margin(Margin {
            left: 11,
            right: 11,
            top: 10,
            bottom: 10,
        });
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
        add(ui);
    });
    ui.add_space(8.0);
}

pub(super) fn show_yfm_modal(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    modal: &mut YfmModal,
) -> YfmAction {
    let dark = theme.kind.is_dark();
    let pal = YfmPal::new(dark);
    let screen = ctx.content_rect();
    let open_t = ctx.input(|i| i.time);
    let anim = ctx.animate_bool_with_time(egui::Id::unique("yfm_modal_open_anim"), true, 0.35);
    let card_w = (screen.width() - 40.0).clamp(560.0, 1010.0);
    let card_h = (screen.height() - 28.0).clamp(420.0, 840.0);
    let mut action = YfmAction::None;

    // 遮罩（点击关闭）
    let mask = egui::Area::new(egui::Id::unique("yfm_modal_mask"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                r,
                0.0,
                Color32::from_rgba_unmultiplied(
                    pal.mask.r(),
                    pal.mask.g(),
                    pal.mask.b(),
                    (pal.mask.a() as f32 * anim) as u8,
                ),
            );
            resp.clicked()
        });
    if mask.inner {
        action = YfmAction::Close;
    }

    // 弹窗卡片
    let y_off = (1.0 - anim) * 16.0;
    let card = egui::Area::new(egui::Id::unique("yfm_modal_card"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.center() + Vec2::new(0.0, y_off))
        .pivot(egui::Align2::CENTER_CENTER)
        .show(ctx, |ui| {
            ui.set_opacity(0.35 + 0.65 * anim);
            let shadow = egui::epaint::Shadow {
                offset: [0, 34],
                blur: 88,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 190)
                } else {
                    Color32::from_rgba_unmultiplied(24, 34, 80, 105)
                },
            };
            let frame = egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.line_strong))
                .corner_radius(24.0)
                .inner_margin(Margin::same(0))
                .shadow(shadow);
            let inner = frame.show(ui, |ui| {
                let (card_rect, _) =
                    ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                let p = ui.painter();
                // 卡片顶部的微光边
                p.line_segment(
                    [
                        Pos2::new(card_rect.left() + card_w * 0.12, card_rect.top() + 0.5),
                        Pos2::new(card_rect.right() - card_w * 0.12, card_rect.top() + 0.5),
                    ],
                    Stroke::new(1.0, YfmPal::alpha(pal.a, 0.5)),
                );

                let head_h = 74.0;
                let ai_h = 46.0;
                let foot_h = 56.0;
                let head_rect = Rect::from_min_size(card_rect.min, Vec2::new(card_w, head_h));
                let ai_rect = Rect::from_min_size(
                    Pos2::new(card_rect.left(), head_rect.bottom()),
                    Vec2::new(card_w, ai_h),
                );
                let foot_rect = Rect::from_min_size(
                    Pos2::new(card_rect.left(), card_rect.bottom() - foot_h),
                    Vec2::new(card_w, foot_h),
                );
                let body_rect = Rect::from_min_max(
                    Pos2::new(card_rect.left(), ai_rect.bottom()),
                    Pos2::new(card_rect.right(), foot_rect.top()),
                );

                // ---------- 头部 ----------
                let head_fill = YfmPal::mix(pal.card, pal.a, if dark { 0.12 } else { 0.08 });
                ui.painter().rect_filled(
                    head_rect,
                    CornerRadius {
                        nw: 24,
                        ne: 24,
                        sw: 0,
                        se: 0,
                    },
                    head_fill,
                );
                ui.painter().line_segment(
                    [head_rect.left_bottom(), head_rect.right_bottom()],
                    Stroke::new(1.0, pal.line),
                );
                let mut hui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(head_rect.shrink2(Vec2::new(20.0, 0.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                hui.set_clip_rect(head_rect);
                let (mic_rect, _) =
                    hui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                paint_soft_shadow(
                    ui.painter(),
                    mic_rect,
                    12,
                    YfmPal::alpha(pal.a, 0.5),
                    6.0,
                    14.0,
                );
                paint_gradient_rounded(ui.painter(), mic_rect, 12, pal.a, pal.a2);
                draw_yfm_icon(
                    ui.painter(),
                    YfmIcon::Meta,
                    Rect::from_center_size(mic_rect.center(), Vec2::splat(19.0)),
                    Color32::WHITE,
                );
                hui.add_space(11.0);
                let text_w = (card_w - 40.0 - 38.0 - 11.0 - 190.0).max(180.0);
                let mut tui = hui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            hui.cursor().min,
                            Vec2::new(text_w, head_h),
                        ))
                        .layout(Layout::top_down(Align::Min)),
                );
                tui.set_clip_rect(head_rect);
                let p = ui.painter();
                let tg = p.layout_no_wrap("编辑文档元数据".to_string(), bold(15.0), pal.ink);
                                let title_y = 16.0;
                p.galley(Pos2::new(0.0 + tui.min_rect().left(), head_rect.top() + title_y), tg.clone(), pal.ink);
                let sub = "填写标题、日期、标签与发布状态，保存后自动写入文档开头的元数据区域";
                let sg = wrap_text(
                    p,
                    sub,
                    FontId::proportional(10.5),
                    pal.muted,
                    text_w,
                    1.45,
                );
                p.galley(
                    Pos2::new(tui.min_rect().left(), head_rect.top() + title_y + tg.size().y + 4.0),
                    sg.clone(),
                    pal.muted,
                );
                // 右侧：强类型胶囊 + 关闭
                let close_rect = Rect::from_min_size(
                    Pos2::new(head_rect.right() - 18.0 - 30.0, head_rect.top() + 15.0),
                    Vec2::splat(30.0),
                );
                let close_resp = ui.interact(
                    close_rect,
                    egui::Id::unique("yfm_modal_close"),
                    Sense::click(),
                );
                if close_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(
                        close_rect,
                        8.0,
                        Color32::from_rgba_unmultiplied(244, 63, 94, 23),
                    );
                }
                let cx = close_resp.hovered().then_some(0.3).unwrap_or(0.0);
                draw_yfm_icon(
                    ui.painter(),
                    YfmIcon::X,
                    Rect::from_center_size(
                        close_rect.center(),
                        Vec2::splat(13.0),
                    ),
                    if close_resp.hovered() { pal.err } else { pal.muted },
                );
                let _ = cx;
                if close_resp.clicked() {
                    action = YfmAction::Close;
                }
                let pill_text = "强类型 + 可扩展";
                let pg = ui.painter().layout_no_wrap(
                    pill_text.to_string(),
                    bold(9.5),
                    pal.y_ink,
                );
                let pill_w = pg.size().x + 28.0;
                let pill_rect = Rect::from_min_size(
                    Pos2::new(close_rect.left() - 8.0 - pill_w, head_rect.top() + 19.0),
                    Vec2::new(pill_w, 25.0),
                );
                ui.painter().rect_filled(
                    pill_rect,
                    99.0,
                    YfmPal::mix(pal.card, pal.a, if dark { 0.14 } else { 0.07 }),
                );
                ui.painter().rect_stroke(
                    pill_rect,
                    99.0,
                    Stroke::new(1.0, YfmPal::mix(pal.line, pal.a, 0.16)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().circle_filled(
                    Pos2::new(pill_rect.left() + 12.0, pill_rect.center().y),
                    2.5,
                    Color32::from_rgb(139, 92, 246),
                );
                ui.painter().galley(
                    Pos2::new(
                        pill_rect.left() + 19.0,
                        pill_rect.center().y - pg.size().y * 0.5,
                    ),
                    pg,
                    pal.y_ink,
                );

                // ---------- AI 属性预留横条 ----------
                let ai_fill = YfmPal::mix(pal.card, pal.a, if dark { 0.14 } else { 0.07 });
                ui.painter().rect_filled(ai_rect, 0.0, ai_fill);
                ui.painter().line_segment(
                    [ai_rect.left_bottom(), ai_rect.right_bottom()],
                    Stroke::new(1.0, pal.line),
                );
                let orb = Rect::from_min_size(
                    Pos2::new(ai_rect.left() + 18.0, ai_rect.center().y - 14.0),
                    Vec2::splat(28.0),
                );
                paint_gradient_rounded(ui.painter(), orb, 9, pal.a, pal.a2);
                draw_yfm_icon(
                    ui.painter(),
                    YfmIcon::Spark,
                    Rect::from_center_size(orb.center(), Vec2::splat(15.0)),
                    Color32::WHITE,
                );
                ui.painter().circle_filled(orb.right_top() + Vec2::new(-1.0, 1.0), 3.5, Color32::from_rgb(251, 191, 36));
                let t = open_t;
                let pulse = 0.55 + 0.45 * ((t * 2.0).sin() * 0.5 + 0.5) as f32;
                // AI 按钮
                let ai_btn_rect = Rect::from_min_size(
                    Pos2::new(ai_rect.right() - 16.0 - 88.0, ai_rect.center().y - 15.0),
                    Vec2::new(88.0, 30.0),
                );
                if gradient_button(ui, "yfm_ai", "智能属性", ai_btn_rect, &pal, Some(YfmIcon::Spark), 10.5) {
                    action = YfmAction::Toast(
                        "智能属性入口已预留，暂未接入模型；当前可手动填写".to_string(),
                    );
                }
                // 入口已预留 pill
                let soon_text = "入口已预留";
                let soon_g = ui.painter().layout_no_wrap(
                    soon_text.to_string(),
                    bold(9.0),
                    pal.y_ink,
                );
                let soon_w = soon_g.size().x + 28.0;
                let soon_rect = Rect::from_min_size(
                    Pos2::new(ai_btn_rect.left() - 8.0 - soon_w, ai_rect.center().y - 11.0),
                    Vec2::new(soon_w, 22.0),
                );
                ui.painter().rect_filled(
                    soon_rect,
                    99.0,
                    YfmPal::mix(pal.card, pal.a, 0.06),
                );
                ui.painter().rect_stroke(
                    soon_rect,
                    99.0,
                    Stroke::new(1.0, YfmPal::mix(pal.line, pal.a, 0.17)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().circle_filled(
                    Pos2::new(soon_rect.left() + 11.0, soon_rect.center().y),
                    2.5,
                    YfmPal::alpha(Color32::from_rgb(167, 139, 250), pulse),
                );
                ui.painter().galley(
                    Pos2::new(soon_rect.left() + 17.0, soon_rect.center().y - soon_g.size().y * 0.5),
                    soon_g,
                    pal.y_ink,
                );
                // AI 标题与说明
                let copy_x = orb.right() + 10.0;
                let copy_w = (soon_rect.left() - 10.0 - copy_x).max(120.0);
                let ag = ui.painter().layout_no_wrap("智能属性".to_string(), bold(11.5), pal.ink);
                let aig = ui
                    .painter()
                    .layout_no_wrap("智能增强".to_string(), bold(7.5), pal.y_ink);
                ui.painter().galley(
                    Pos2::new(copy_x, ai_rect.center().y - 16.0),
                    ag.clone(),
                    pal.ink,
                );
                let em_rect = Rect::from_min_size(
                    Pos2::new(copy_x + ag.size().x + 6.0, ai_rect.center().y - 15.0),
                    Vec2::new(aig.size().x + 10.0, 15.0),
                );
                ui.painter().rect_filled(em_rect, 5.0, YfmPal::alpha(pal.a, 0.10));
                ui.painter().galley(
                    Pos2::new(em_rect.left() + 5.0, em_rect.center().y - aig.size().y * 0.5),
                    aig,
                    pal.y_ink,
                );
                let ai_sub = rich_line(
                    ui.painter(),
                    &[(
                        "后续将根据正文智能生成标签与摘要，并合并到当前元数据".to_string(),
                        FontId::proportional(9.5),
                        pal.muted,
                    )],
                    copy_w,
                    1.4,
                );
                ui.painter().galley(
                    Pos2::new(copy_x, ai_rect.center().y + 2.0),
                    ai_sub,
                    pal.muted,
                );

                // ---------- 主体：左表单 + 右侧栏 ----------
                let side_w = 344.0f32.min(card_w * 0.42);
                let form_w = card_w - side_w;
                let form_rect = Rect::from_min_max(
                    body_rect.min,
                    Pos2::new(body_rect.left() + form_w, body_rect.bottom()),
                );
                let side_rect = Rect::from_min_max(
                    Pos2::new(body_rect.left() + form_w, body_rect.top()),
                    body_rect.max,
                );
                // 右侧栏底色与分隔线
                ui.painter().rect_filled(
                    side_rect,
                    0.0,
                    YfmPal::mix(pal.card, pal.a, if dark { 0.05 } else { 0.035 }),
                );
                ui.painter().line_segment(
                    [side_rect.left_top(), side_rect.left_bottom()],
                    Stroke::new(1.0, pal.line),
                );

                let mut form_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(form_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                form_ui.set_clip_rect(form_rect);
                egui::ScrollArea::vertical()
                    .id_salt("yfm_form_scroll")
                    .auto_shrink([false, false])
                    .show(&mut form_ui, |ui| {
                        ui.set_width((form_w - 18.0 - 16.0).max(200.0));
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        ui.add_space(12.0);
                        // 1. 核心信息
                        section(ui, &pal, |ui| {
                            section_header(ui, &pal, "核心信息", "文章的身份信息");
                            field_label(ui, &pal, "标题");
                            let tr = text_field(
                                ui,
                                "yfm_title",
                                &mut modal.state.title,
                                "文章或笔记的标题",
                                &pal,
                                true,
                                false,
                            );
                            if modal.focus_title {
                                tr.request_focus();
                                if !modal.editing {
                                    if let Some(mut st) =
                                        egui::TextEdit::load_state(ui.ctx(), tr.id)
                                    {
                                        let len = modal.state.title.chars().count();
                                        let cc = egui::text::CCursor::new(len);
                                        st.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::two(
                                                egui::text::CCursor::new(0),
                                                cc,
                                            ),
                                        ));
                                        st.store(ui.ctx(), tr.id);
                                    }
                                }
                                modal.focus_title = false;
                            }
                            ui.add_space(7.0);
                            let gap = 7.0;
                            let col_w = (ui.available_width() - gap) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                ui.vertical(|ui| {
                                    ui.set_width(col_w);
                                    field_label(ui, &pal, "日期");
                                    text_field(
                                        ui,
                                        "yfm_date",
                                        &mut modal.state.date,
                                        "YYYY-MM-DD HH:mm:ss",
                                        &pal,
                                        false,
                                        true,
                                    );
                                });
                                ui.vertical(|ui| {
                                    ui.set_width(col_w);
                                    field_label(ui, &pal, "作者");
                                    text_field(
                                        ui,
                                        "yfm_author",
                                        &mut modal.state.author,
                                        "作者名称",
                                        &pal,
                                        false,
                                        false,
                                    );
                                });
                            });
                            ui.add_space(7.0);
                            field_label(ui, &pal, "摘要");
                            description_field(ui, &mut modal.state.description, &pal);
                        });

                        // 2. 分类与检索
                        section(ui, &pal, |ui| {
                            section_header(ui, &pal, "分类与检索", "回车或逗号添加");
                            for (i, label) in ["标签", "分类", "别名"].iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(7.0);
                                }
                                field_label(ui, &pal, label);
                                let _ = chip_input(ui, &pal, modal, i);
                            }
                        });

                        // 3. 发布与模板
                        section(ui, &pal, |ui| {
                            section_header(ui, &pal, "发布与模板", "控制展示与链接");
                            field_label(ui, &pal, "发布状态");
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 9.0;
                                status_segmented(ui, &pal, &mut modal.state);
                                let tip = if modal.state.is_draft() {
                                    "写入 draft: true，文章作为草稿保存"
                                } else {
                                    "写入 draft: false，文章对读者可见"
                                };
                                let tg = ui.painter().layout_no_wrap(
                                    tip.to_string(),
                                    FontId::proportional(9.5),
                                    pal.muted,
                                );
                                ui.add_space(0.0);
                                let (r, _) = ui.allocate_exact_size(tg.size(), Sense::hover());
                                ui.painter().galley(r.min, tg, pal.muted);
                            });
                            ui.add_space(7.0);
                            let gap = 7.0;
                            let col_w = (ui.available_width() - gap) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                ui.vertical(|ui| {
                                    ui.set_width(col_w);
                                    field_label(ui, &pal, "布局");
                                    text_field(
                                        ui,
                                        "yfm_layout",
                                        &mut modal.state.layout,
                                        "post",
                                        &pal,
                                        false,
                                        true,
                                    );
                                });
                                ui.vertical(|ui| {
                                    ui.set_width(col_w);
                                    field_label(ui, &pal, "永久链接");
                                    text_field(
                                        ui,
                                        "yfm_permalink",
                                        &mut modal.state.permalink,
                                        "/rust-egui-editor/",
                                        &pal,
                                        false,
                                        true,
                                    );
                                });
                            });
                        });

                        // 4. 自定义属性
                        section(ui, &pal, |ui| {
                            section_header(ui, &pal, "自定义属性", "任意键值对，不丢失数据");
                            let mut del_idx: Option<usize> = None;
                            if modal.state.custom.is_empty() {
                                let hint = "还没有自定义属性，可用于 lang、toc、theme 等任意扩展字段";
                                let g = wrap_text(
                                    ui.painter(),
                                    hint,
                                    FontId::proportional(10.0),
                                    pal.muted,
                                    ui.available_width() - 16.0,
                                    1.5,
                                );
                                let h = g.size().y + 16.0;
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                                ui.painter().rect_filled(
                                    r,
                                    9.0,
                                    YfmPal::mix(pal.card, pal.pill, 0.3),
                                );
                                dashed_rect(ui.painter(), r, 9.0, pal.line_strong);
                                ui.painter().galley(
                                    Pos2::new(r.left() + 8.0, r.center().y - g.size().y * 0.5),
                                    g,
                                    pal.muted,
                                );
                            } else {
                                let n = modal.state.custom.len();
                                for i in 0..n {
                                    let focus = modal.custom_focus == Some(i);
                                    if i > 0 {
                                        ui.add_space(5.0);
                                    }
                                    let row = &mut modal.state.custom[i];
                                    if custom_row(ui, &pal, i, row, focus) {
                                        del_idx = Some(i);
                                    }
                                    if focus {
                                        modal.custom_focus = None;
                                    }
                                }
                            }
                            if let Some(i) = del_idx
                                && i < modal.state.custom.len()
                            {
                                modal.state.custom.remove(i);
                            }
                            ui.add_space(6.0);
                            let (r, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 30.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    r,
                                    9.0,
                                    YfmPal::alpha(pal.y_ink, 0.06),
                                );
                            }
                            dashed_rect(
                                ui.painter(),
                                r,
                                9.0,
                                YfmPal::mix(pal.line_strong, pal.y_ink, 0.32),
                            );
                            let label = "添加自定义属性";
                            let g = ui
                                .painter()
                                .layout_no_wrap(label.to_string(), bold(10.5), pal.y_ink);
                            let total_w = g.size().x + 17.0;
                            let sx = r.center().x - total_w * 0.5;
                            draw_yfm_icon(
                                ui.painter(),
                                YfmIcon::Plus,
                                Rect::from_center_size(
                                    Pos2::new(sx + 6.0, r.center().y),
                                    Vec2::splat(12.0),
                                ),
                                pal.y_ink,
                            );
                            ui.painter().galley(
                                Pos2::new(sx + 17.0, r.center().y - g.size().y * 0.5),
                                g,
                                pal.y_ink,
                            );
                            if resp.clicked() {
                                modal.state.custom.push(YfmCustom::default());
                                modal.custom_focus = Some(modal.state.custom.len() - 1);
                            }
                            ui.add_space(6.0);
                            let hint = "扩展属性会自动识别真假、数字和列表，其余按文本输出并自动转义。";
                            let hg = wrap_text(
                                ui.painter(),
                                hint,
                                FontId::proportional(9.0),
                                pal.muted,
                                ui.available_width(),
                                1.55,
                            );
                            let (hr, _) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), hg.size().y), Sense::hover());
                            ui.painter().galley(hr.min, hg, pal.muted);
                        });
                        ui.add_space(2.0);
                    });

                // 右侧栏
                let mut side_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(side_rect.shrink2(Vec2::new(16.0, 0.0)))
                        .layout(Layout::top_down(Align::Min)),
                );
                side_ui.set_clip_rect(side_rect);
                egui::ScrollArea::vertical()
                    .id_salt("yfm_side_scroll")
                    .auto_shrink([false, false])
                    .show(&mut side_ui, |ui| {
                        ui.set_width((side_w - 32.0).max(180.0));
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        ui.add_space(14.0);
                        // 文档内显示效果
                        let left_g = ui.painter().layout_no_wrap(
                            "文档内显示效果".to_string(),
                            bold(11.0),
                            pal.ink,
                        );
                        let (hr, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), left_g.size().y.max(12.0)),
                            Sense::hover(),
                        );
                        let p = ui.painter();
                        p.galley(hr.left_top(), left_g.clone(), pal.ink);
                        let t = ctx.input(|i| i.time);
                        let pulse = 0.55 + 0.45 * ((t * 2.0).sin() * 0.5 + 0.5) as f32;
                        p.circle_filled(
                            Pos2::new(hr.right() - 3.0, hr.center().y),
                            2.5,
                            YfmPal::alpha(Color32::from_rgb(139, 92, 246), pulse),
                        );
                        ui.add_space(8.0);
                        let norm_state = modal.state.clone().normalize();
                        yfm_preview_card(ui, theme, &norm_state);
                        ui.add_space(13.0);
                        // YAML 源码头
                        let yl = ui
                            .painter()
                            .layout_no_wrap("元数据源码".to_string(), bold(10.5), pal.ink);
                        let (yr, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), yl.size().y.max(23.0)),
                            Sense::hover(),
                        );
                        ui.painter().galley(
                            Pos2::new(yr.left(), yr.center().y - yl.size().y * 0.5),
                            yl,
                            pal.ink,
                        );
                        let copy_w = 56.0;
                        let copy_rect = Rect::from_min_size(
                            Pos2::new(yr.right() - copy_w, yr.center().y - 11.5),
                            Vec2::new(copy_w, 23.0),
                        );
                        let cr = ui.interact(
                            copy_rect,
                            egui::Id::unique("yfm_copy_src"),
                            Sense::click(),
                        );
                        let copied_now = modal
                            .copied_until
                            .is_some_and(|until| ctx.input(|i| i.time) < until);
                        let c_fg = if cr.hovered() { pal.y_ink } else { pal.ink_soft };
                        if cr.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        paint_crisp_rounded_fill(ui.painter(), copy_rect, 6, pal.card);
                        paint_crisp_rounded_stroke(
                            ui.painter(),
                            copy_rect,
                            6,
                            1.0,
                            if cr.hovered() {
                                YfmPal::mix(pal.line, pal.y_ink, 0.32)
                            } else {
                                pal.line
                            },
                        );
                        draw_yfm_icon(
                            ui.painter(),
                            YfmIcon::Copy,
                            Rect::from_center_size(
                                Pos2::new(copy_rect.left() + 13.0, copy_rect.center().y),
                                Vec2::splat(10.0),
                            ),
                            c_fg,
                        );
                        let cg = ui.painter().layout_no_wrap(
                            if copied_now { "已复制" } else { "复制" }.to_string(),
                            bold(9.0),
                            c_fg,
                        );
                        ui.painter().galley(
                            Pos2::new(copy_rect.left() + 22.0, copy_rect.center().y - cg.size().y * 0.5),
                            cg,
                            c_fg,
                        );
                        if cr.clicked() {
                            modal.flush_chips();
                            let yaml = modal.state.clone().normalize().to_yaml();
                            ctx.copy_text(yaml);
                            modal.copied_until = Some(ctx.input(|i| i.time) + 1.2);
                            action = YfmAction::Toast("已复制元数据".to_string());
                        }
                        ui.add_space(6.0);
                        let yaml = modal.state.clone().normalize().to_yaml();
                        let yg = yaml_markup(ui, &pal, &yaml, ui.available_width());
                        let yh = (yg.size().y + 20.0).min(205.0);
                        let (yb, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), yh),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            yb,
                            11.0,
                            YfmPal::mix(pal.pill, pal.y_ink, 0.04),
                        );
                        ui.painter().rect_stroke(
                            yb,
                            11.0,
                            Stroke::new(1.0, pal.line),
                            egui::StrokeKind::Inside,
                        );
                        let mut yui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(yb.shrink2(Vec2::new(10.0, 8.0)))
                                .layout(Layout::top_down(Align::Min)),
                        );
                        egui::ScrollArea::both()
                            .id_salt("yfm_yaml_scroll")
                            .auto_shrink([false, false])
                            .show(&mut yui, |ui| {
                                ui.add(
                                    egui::Label::new(egui::WidgetText::Galley(yg))
                                        .selectable(false),
                                );
                            });
                        ui.add_space(12.0);
                        // 解析建议
                        let tip_items: [(&str, &str); 4] = [
                            ("核心字段：", "标题、日期、标签等常用信息直接编辑，其余自定义键值也会完整保留。"),
                            ("无损写回：", "修改属性后只重新生成元数据文本，不影响正文内容和任意自定义字段。"),
                            ("日期补全：", "新建时自动填入当前时间，之后可随时在表单中调整。"),
                            ("智能增强（预留）：", "一键生成标签与摘要后无损合并；当前版本仅保留入口，可继续手动编辑。"),
                        ];
                        let tip_frame = egui::Frame::new()
                            .fill(YfmPal::mix(pal.pill, pal.y_ink, 0.04))
                            .stroke(Stroke::new(
                                1.0,
                                YfmPal::mix(pal.line, pal.y_ink, 0.13),
                            ))
                            .corner_radius(14.0)
                            .inner_margin(Margin {
                                left: 12,
                                right: 12,
                                top: 11,
                                bottom: 11,
                            });
                        tip_frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                            let hg = ui.painter().layout_no_wrap(
                                "解析建议".to_string(),
                                bold(9.5),
                                pal.ink,
                            );
                            let (r, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), hg.size().y + 5.0),
                                Sense::hover(),
                            );
                            ui.painter().galley(r.left_top(), hg, pal.ink);
                            let max_w = ui.available_width() - 9.0;
                            for (lead, body) in tip_items {
                                let g = rich_line(
                                    ui.painter(),
                                    &[
                                        (lead.to_string(), bold(9.0), pal.ink),
                                        (body.to_string(), FontId::proportional(9.0), pal.ink_soft),
                                    ],
                                    max_w,
                                    1.55,
                                );
                                let (br, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), g.size().y),
                                    Sense::hover(),
                                );
                                ui.painter().circle_filled(
                                    Pos2::new(br.left() + 2.0, br.top() + 6.0),
                                    2.0,
                                    YfmPal::alpha(pal.y_ink, 0.7),
                                );
                                ui.painter().galley(
                                    Pos2::new(br.left() + 9.0, br.top()),
                                    g,
                                    pal.ink_soft,
                                );
                            }
                        });
                        ui.add_space(16.0);
                    });

                // ---------- 底部 ----------
                ui.painter().rect_filled(
                    foot_rect,
                    0.0,
                    YfmPal::mix(pal.card, pal.pill, 0.45),
                );
                ui.painter().line_segment(
                    [foot_rect.left_top(), foot_rect.right_top()],
                    Stroke::new(1.0, pal.line),
                );
                let buttons_w = 220.0;
                let hint_w = (card_w - 40.0 - buttons_w - 12.0).max(80.0);
                let hint = wrap_text(
                    ui.painter(),
                    "保存后自动写入文档开头；可随时点击卡片「编辑」再次修改，正文源码始终保持标准格式。",
                    FontId::proportional(9.5),
                    pal.muted,
                    hint_w,
                    1.5,
                );
                ui.painter().galley(
                    Pos2::new(foot_rect.left() + 20.0, foot_rect.center().y - hint.size().y * 0.5),
                    hint,
                    pal.muted,
                );
                let primary_label = if modal.editing {
                    "更新元数据"
                } else {
                    "插入元数据"
                };
                let pfont = bold(11.0);
                let pw = ui
                    .painter()
                    .layout_no_wrap(primary_label.to_string(), pfont.clone(), Color32::WHITE)
                    .size()
                    .x
                    + 36.0;
                let cw = ui
                    .painter()
                    .layout_no_wrap("取消".to_string(), pfont.clone(), pal.ink_soft)
                    .size()
                    .x
                    + 30.0;
                let primary_rect = Rect::from_min_size(
                    Pos2::new(foot_rect.right() - 18.0 - pw, foot_rect.center().y - 16.5),
                    Vec2::new(pw, 33.0),
                );
                let cancel_rect = Rect::from_min_size(
                    Pos2::new(primary_rect.left() - 8.0 - cw, primary_rect.top()),
                    Vec2::new(cw, 33.0),
                );
                let cancel_resp = ui.interact(
                    cancel_rect,
                    egui::Id::unique("yfm_cancel_btn"),
                    Sense::click(),
                );
                if cancel_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                paint_crisp_rounded_fill(ui.painter(), cancel_rect, 9, pal.card);
                paint_crisp_rounded_stroke(
                    ui.painter(),
                    cancel_rect,
                    9,
                    1.0,
                    if cancel_resp.hovered() {
                        YfmPal::mix(pal.ink, pal.line_strong, 0.2)
                    } else {
                        pal.line_strong
                    },
                );
                let cg = ui.painter().layout_no_wrap(
                    "取消".to_string(),
                    pfont.clone(),
                    if cancel_resp.hovered() { pal.ink } else { pal.ink_soft },
                );
                ui.painter().galley(
                    Pos2::new(
                        cancel_rect.center().x - cg.size().x * 0.5,
                        cancel_rect.center().y - cg.size().y * 0.5,
                    ),
                    cg,
                    pal.ink_soft,
                );
                if cancel_resp.clicked() {
                    action = YfmAction::Close;
                }
                if gradient_button(
                    ui,
                    "yfm_save",
                    primary_label,
                    primary_rect,
                    &pal,
                    None,
                    11.0,
                ) {
                    modal.flush_chips();
                    let mut st = modal.state.clone().normalize();
                    if st.title.trim().is_empty() {
                        st.title = "未命名文档".to_string();
                    }
                    action = YfmAction::Commit {
                        editing: modal.editing,
                        state: st,
                    };
                }

                // 布局占位：卡片已由 allocate_exact_size 占满。
                ui.allocate_space(Vec2::new(card_w, 0.0));
            });
            inner
        });
    let _ = card;

    // 底部按钮可点击区域命中层：因为卡片 Area 里的子控件各自 interact，
    // 这里不需要额外处理；Esc 关闭。
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc && matches!(action, YfmAction::None) {
        action = YfmAction::Close;
    }
    // 让 LIVE PREVIEW / 入口脉冲持续刷新（仅弹窗打开期间）。
    ctx.request_repaint_after(std::time::Duration::from_millis(80));
    action
}

impl MarkdApp {
    /// 打开「编辑文档元数据」弹窗：已有 FrontMatter 则读出来编辑，否则用默认值新建。
    pub(crate) fn open_yfm_modal(&mut self, ctx: &egui::Context) {
        let existing = self.doc.blocks.iter().find_map(|b| match b {
            crate::ast::Block::FrontMatter { yaml, .. } => Some(crate::yfm::parse_yaml(yaml)),
            _ => None,
        });
        let editing = existing.is_some();
        let state = existing.unwrap_or_else(|| {
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            crate::yfm::YfmState::default_for(&self.doc.title(), &now)
        });
        self.yfm_modal = Some(YfmModal::new(editing, state));
        ctx.request_repaint();
    }

    /// 弹窗渲染与提交：确定后写回文档开头的 FrontMatter 块。
    pub(super) fn yfm_modal_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.yfm_modal.take() else {
            return;
        };
        let mut keep = true;
        match show_yfm_modal(ctx, &self.theme, &mut modal) {
            YfmAction::None => {}
            YfmAction::Close => keep = false,
            YfmAction::Toast(msg) => self.notify(ctx, msg),
            YfmAction::Commit { editing, state } => {
                self.commit_yfm(ctx, editing, &state);
                keep = false;
            }
        }
        if keep {
            self.yfm_modal = Some(modal);
        }
    }

    /// 提交元数据表单：已有 FrontMatter 就原地写回，否则插到文档最前面。
    pub(crate) fn commit_yfm(&mut self, ctx: &egui::Context, editing: bool, state: &YfmState) {
        let src = state.to_source();
        let existed = self
            .doc
            .blocks
            .iter()
            .position(|b| matches!(b, crate::ast::Block::FrontMatter { .. }));
        self.doc.record();
        match existed {
            Some(i) => {
                self.doc.edit_block(i, &src);
                self.editor.active = i;
            }
            None => {
                self.doc.insert_block_before(0, &src);
                self.editor.active = 0;
            }
        }
        self.editor.scroll_req = Some(0);
        self.editor.scroll_top = true;
        self.editor.cross_sel = None;
        self.editor.sel = None;
        self.editor.focus_req = None;
        self.on_changed();
        let msg = if editing || existed.is_some() {
            "已更新文档元数据"
        } else {
            "已插入元数据"
        };
        self.notify(ctx, msg.to_string());
    }
}
