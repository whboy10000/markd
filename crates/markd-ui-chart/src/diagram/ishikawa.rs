//! Mermaid 石川图 / 鱼骨图（`ishikawa-beta`）。

use super::*;

pub struct Ishikawa {
    pub effect: String,
    pub categories: Vec<(String, Vec<String>)>,
}

fn clean(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}

/// 解析鱼骨图：首行是问题（鱼头），与首行同缩进的是类别，缩进更深的行是原因。
pub fn parse_ishikawa(code: &str) -> Ishikawa {
    let mut effect = String::new();
    let mut categories: Vec<(String, Vec<String>)> = Vec::new();
    let mut base_indent: Option<usize> = None;
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.to_lowercase().starts_with("ishikawa") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title") {
            let _ = t;
            continue;
        }
        let indent: usize = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let base = *base_indent.get_or_insert(indent);
        if effect.is_empty() {
            effect = clean(l);
        } else if indent <= base {
            categories.push((clean(l), Vec::new()));
        } else if let Some(last) = categories.last_mut() {
            last.1.push(clean(l));
        }
    }
    Ishikawa { effect, categories }
}

pub fn draw_ishikawa(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let data = parse_ishikawa(code);
    if data.categories.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(360.0).min(920.0);
    let h = 340.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.panel);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    let cy = rect.center().y + 4.0;
    let head_w = 138.0;
    let head_h = 56.0;
    let head = Rect::from_center_size(
        egui::pos2(rect.right() - head_w / 2.0 - 18.0, cy),
        Vec2::new(head_w, head_h),
    );
    // 鱼尾 + 主脊。
    let tail_x = rect.left() + 24.0;
    let spine_a = egui::pos2(tail_x + 18.0, cy);
    let spine_b = egui::pos2(head.left() - 2.0, cy);
    let stroke = Stroke::new(2.0, theme.dim);
    p.line_segment([spine_a, spine_b], stroke);
    p.line_segment([spine_a, egui::pos2(tail_x, cy - 18.0)], stroke);
    p.line_segment([spine_a, egui::pos2(tail_x, cy + 18.0)], stroke);

    // 鱼头。
    p.rect_filled(head, 10.0, palette_color(theme, 0));
    p.rect_stroke(
        head,
        10.0,
        Stroke::new(1.4, theme.border),
        egui::StrokeKind::Inside,
    );
    let head_galley = ui.fonts_mut(|f| {
        f.layout(
            data.effect.clone(),
            FontId::proportional(12.5),
            theme.heading,
            head_w - 20.0,
        )
    });
    p.galley(
        egui::pos2(
            head.center().x - head_galley.size().x / 2.0,
            head.center().y - head_galley.size().y / 2.0,
        ),
        head_galley,
        theme.heading,
    );

    let n = data.categories.len().max(1);
    let usable = (head.left() - 34.0 - spine_a.x).max(120.0);
    let step = usable / n as f32;
    for (i, (category, causes)) in data.categories.iter().enumerate() {
        let top = i % 2 == 0;
        let sign = if top { -1.0 } else { 1.0 };
        let ax = spine_a.x + step * (i as f32 + 0.55);
        let tip = egui::pos2(ax + 40.0, cy + sign * 96.0);
        let color = palette_color(theme, i);
        let bone = Stroke::new(1.8, theme.border.gamma_multiply(0.95));
        p.line_segment([egui::pos2(ax, cy), tip], bone);
        // 类别名放在骨尖外侧。
        p.text(
            egui::pos2(tip.x, tip.y + sign * 14.0),
            if top {
                Align2::CENTER_BOTTOM
            } else {
                Align2::CENTER_TOP
            },
            category,
            FontId::proportional(12.0),
            theme.heading,
        );
        // 类别小色块。
        p.rect_filled(
            Rect::from_center_size(egui::pos2(tip.x - 44.0, tip.y), Vec2::splat(7.0)),
            3.0,
            color.gamma_multiply(0.9),
        );
        let k = causes.len().max(1);
        for (ci, cause) in causes.iter().enumerate() {
            let t = 0.30 + 0.58 * (ci as f32 + 0.5) / k as f32;
            let px = ax + 40.0 * t;
            let py = cy + sign * 96.0 * t;
            let tick_end = egui::pos2(px + 24.0, py);
            p.line_segment([egui::pos2(px, py), tick_end], Stroke::new(1.2, theme.dim));
            p.text(
                egui::pos2(tick_end.x + 5.0, py),
                Align2::LEFT_CENTER,
                cause,
                FontId::proportional(10.5),
                theme.text.gamma_multiply(0.88),
            );
        }
    }
    resp
}
