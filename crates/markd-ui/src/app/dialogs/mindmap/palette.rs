use super::*;

/// 字体颜色色板：按钮文字同时是 hover 提示与测试定位用的名字。
pub(crate) const FONT_COLORS: [([u8; 3], &str); 12] = [
    ([0xD9, 0x3A, 0x3A], "红"),
    ([0xE2, 0x7A, 0x1E], "橙"),
    ([0xD9, 0xB3, 0x23], "黄"),
    ([0x3F, 0x9D, 0x5C], "绿"),
    ([0x2E, 0x9E, 0xA8], "青"),
    ([0x3A, 0x6E, 0xD0], "蓝"),
    ([0x8A, 0x54, 0xC4], "紫"),
    ([0xC9, 0x5C, 0x92], "粉"),
    ([0x6B, 0x6B, 0x6B], "灰"),
    ([0x1F, 0x1F, 0x1F], "黑"),
    ([0xEE, 0xEE, 0xEE], "白"),
    ([0x8B, 0x5E, 0x3A], "棕"),
];

/// 色板按钮上的文字按底色明暗取黑或白，浅黄/白底上不会糊成一片。
pub(crate) fn font_color_text(rgb: [u8; 3]) -> Color32 {
    let lum = (rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114) / 255.0;
    if lum < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_gray(24)
    }
}

/// 配色下拉左侧的六段色条：两端收成胶囊形。
pub(crate) fn paint_mind_palette(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: crate::render::MindThemeKind,
) {
    let r = (rect.height() * 0.5).round() as u8;
    for i in 0..6 {
        let x0 = rect.left() + rect.width() * i as f32 / 6.0;
        let x1 = rect.left() + rect.width() * (i + 1) as f32 / 6.0;
        let seg =
            egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x1, rect.bottom()));
        let radius = egui::CornerRadius {
            nw: if i == 0 { r } else { 0 },
            sw: if i == 0 { r } else { 0 },
            ne: if i == 5 { r } else { 0 },
            se: if i == 5 { r } else { 0 },
        };
        painter.rect_filled(seg, radius, kind.color(i, egui::Color32::GRAY));
    }
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(r),
        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(24)),
        egui::StrokeKind::Inside,
    );
}

/// 配色方案面板里展示的 6 个推荐配色；默认配色排在最前。
pub(crate) const RECOMMENDED_PALETTES: [crate::render::MindThemeKind; 6] = [
    crate::render::MindThemeKind::Dawn,
    crate::render::MindThemeKind::Terracotta,
    crate::render::MindThemeKind::Rainbow,
    crate::render::MindThemeKind::Vitality,
    crate::render::MindThemeKind::Dance,
    crate::render::MindThemeKind::Code,
];

/// 配色预览 / 主题卡共用的分支线：按当前骨架选择曲线或直线模板。
/// 默认实心卡片等骨架是曲线，线条颜色由对应配色方案提供。
pub(crate) fn paint_palette_branch(
    painter: &egui::Painter,
    from: egui::Pos2,
    to: egui::Pos2,
    skeleton: crate::render::MindSkeleton,
    color: egui::Color32,
    width: f32,
) {
    use crate::render::{BasicStyle, MindSkeleton};
    let straight = matches!(
        skeleton,
        MindSkeleton::LogicLine
            | MindSkeleton::Basic(BasicStyle::SharpRule)
            | MindSkeleton::OrgDown
            | MindSkeleton::OrgUp
            | MindSkeleton::OrgRight
            | MindSkeleton::OrgLeft
            | MindSkeleton::OrgAlign
            | MindSkeleton::OrgGroup
    );
    if straight {
        painter.line_segment([from, to], egui::Stroke::new(width, color));
        return;
    }
    let mut pts = vec![from];
    for k in 1..=14 {
        let t = k as f32 / 14.0;
        let u = 1.0 - t;
        pts.push(egui::pos2(
            u * u * from.x + 2.0 * u * t * from.x + t * t * to.x,
            u * u * from.y + 2.0 * u * t * to.y + t * t * to.y,
        ));
    }
    painter.add(egui::Shape::line(pts, egui::Stroke::new(width, color)));
}

/// 配色方案面板的 3×2 预览网格：每张卡片画一张小号思维导图。
pub(crate) fn mind_palette_preview_grid(
    ui: &mut egui::Ui,
    selected: MindThemeKind,
    theme: &Theme,
    skeleton: crate::render::MindSkeleton,
) -> Option<MindThemeKind> {
    let gap = 8.0;
    let card_w = ((ui.available_width() - gap * 2.0) / 3.0).max(54.0);
    let card_h = (card_w * 0.62).clamp(42.0, 62.0);
    let mut picked = None;
    for (row, kinds) in RECOMMENDED_PALETTES.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &kind in kinds {
                if mind_palette_preview_cell(
                    ui,
                    kind,
                    kind == selected,
                    theme,
                    skeleton,
                    card_w,
                    card_h,
                )
                .clicked()
                {
                    picked = Some(kind);
                }
            }
        });
        if row == 0 {
            ui.add_space(gap);
        }
    }
    picked
}

/// 单张配色预览卡：白底小卡 + 选中时外圈描边。
fn mind_palette_preview_cell(
    ui: &mut egui::Ui,
    kind: MindThemeKind,
    selected: bool,
    theme: &Theme,
    skeleton: crate::render::MindSkeleton,
    w: f32,
    h: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 7.0, egui::Color32::WHITE);
    painter.rect_stroke(
        rect,
        7.0,
        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(18)),
        egui::StrokeKind::Inside,
    );
    paint_palette_preview(painter, rect.shrink2(egui::vec2(7.0, 6.0)), kind, skeleton);
    if selected {
        // 选中：外圈留出一圈间隙再描深色边，和参考图的双层卡片一致。
        painter.rect_stroke(
            rect.expand(3.0),
            10.0,
            egui::Stroke::new(1.6, theme.text),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        painter.rect_stroke(
            rect.expand(1.0),
            8.0,
            egui::Stroke::new(1.2, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_text(kind.label())
}

/// 预览卡里的小号思维导图：中心空心 + 左右各三条彩色分支。
fn paint_palette_preview(
    painter: &egui::Painter,
    r: egui::Rect,
    kind: MindThemeKind,
    skeleton: crate::render::MindSkeleton,
) {
    let c = r.center();
    let node = egui::Rect::from_center_size(c, egui::vec2(r.width() * 0.34, r.height() * 0.30));
    let mut root = kind.color(0, egui::Color32::GRAY);
    if is_light_color(root) {
        root = kind.color(1, egui::Color32::GRAY);
    }
    painter.rect_filled(node, 2.5, egui::Color32::WHITE);
    painter.rect_stroke(
        node,
        2.5,
        egui::Stroke::new(1.2, root),
        egui::StrokeKind::Inside,
    );
    let tick = egui::Color32::from_gray(198);
    for (k, t) in [-1.0_f32, 0.0, 1.0].iter().enumerate() {
        let sy = c.y + node.height() * 0.28 * t;
        let ey = c.y + r.height() * 0.32 * t;
        for side in [-1.0_f32, 1.0] {
            let color = kind.color(if side < 0.0 { k + 1 } else { k + 4 }, egui::Color32::GRAY);
            let x0 = if side < 0.0 {
                node.left()
            } else {
                node.right()
            };
            let x1 = if side < 0.0 { r.left() } else { r.right() };
            paint_palette_branch(
                painter,
                egui::pos2(x0, sy),
                egui::pos2(x1, ey),
                skeleton,
                color,
                1.3,
            );
            painter.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(x1 - side * r.width() * 0.08, ey - 3.4),
                    egui::vec2(r.width() * 0.14, 1.8),
                ),
                0.9,
                tick,
            );
        }
    }
}

/// 颜色是否接近白色：中心描边用浅色时退回分支色。
fn is_light_color(c: egui::Color32) -> bool {
    (c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000 > 220
}

/// 配色下拉：两列网格，名称在上、六段色条在下，超出高度可滚动。
pub(crate) fn mind_palette_grid(
    ui: &mut egui::Ui,
    selected: MindThemeKind,
    theme: &Theme,
) -> Option<MindThemeKind> {
    let mut picked = None;
    ui.set_min_width(312.0);
    egui::ScrollArea::vertical()
        .id_salt("markd_mind_palette_grid")
        .max_height(430.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
            for chunk in RECOMMENDED_PALETTES.chunks(2) {
                ui.horizontal(|ui| {
                    for &kind in chunk {
                        if mind_palette_cell(ui, kind, kind == selected, theme).clicked() {
                            picked = Some(kind);
                        }
                    }
                });
            }
        });
    picked
}

/// 单个配色卡片：名称 + 色条，选中时描边并点一个小圆点。
fn mind_palette_cell(
    ui: &mut egui::Ui,
    kind: MindThemeKind,
    selected: bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(144.0, 48.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        kind.label(),
        egui::FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    if selected {
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 9.0, rect.top() + 9.0),
            3.5,
            theme.accent,
        );
    }
    let strip = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 4.0, rect.top() + 24.0),
        egui::vec2(rect.width() - 8.0, 18.0),
    );
    paint_mind_palette(ui.painter(), strip, kind);
    if selected {
        ui.painter().rect_stroke(
            strip.expand(1.0),
            5.0,
            egui::Stroke::new(1.5, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    resp
}
