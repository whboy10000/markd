//! Mermaid 事件建模图（`eventmodeling`，v13 官方图类型）。

use super::*;

pub struct EmFrame {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub target: Option<String>,
}

/// 解析 `tf` 帧：`tf 01 ui ShopUI` / `tf 04 rmo CartView ->> 03`。
pub fn parse_eventmodeling(code: &str) -> Vec<EmFrame> {
    let mut out = Vec::new();
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.eq_ignore_ascii_case("eventmodeling") {
            continue;
        }
        let parts: Vec<&str> = l.split_whitespace().collect();
        if parts.len() < 4 || !parts[0].eq_ignore_ascii_case("tf") {
            continue;
        }
        let id = parts[1].to_string();
        let kind = parts[2].to_lowercase();
        let name = parts[3].trim_matches('"').to_string();
        let target = l
            .find("->>")
            .map(|i| {
                l[i + 3..]
                    .trim()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .filter(|s| !s.is_empty());
        out.push(EmFrame {
            id,
            kind,
            name,
            target,
        });
    }
    out
}

fn kind_meta(kind: &str, theme: &Theme) -> (&'static str, u8, Color32) {
    let dark = theme.kind.is_dark();
    match kind {
        "ui" => ("UI", 0, theme.accent),
        "cmd" => (
            "COMMAND",
            1,
            if dark {
                Color32::from_rgb(218, 164, 108)
            } else {
                Color32::from_rgb(198, 124, 48)
            },
        ),
        "evt" => (
            "EVENT",
            2,
            if dark {
                Color32::from_rgb(104, 186, 142)
            } else {
                Color32::from_rgb(58, 150, 104)
            },
        ),
        "rmo" => (
            "READ MODEL",
            1,
            if dark {
                Color32::from_rgb(196, 148, 224)
            } else {
                Color32::from_rgb(150, 94, 190)
            },
        ),
        _ => (
            "AUTOMATION",
            0,
            if dark {
                Color32::from_rgb(104, 186, 190)
            } else {
                Color32::from_rgb(62, 146, 152)
            },
        ),
    }
}

pub fn draw_eventmodeling(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let frames = parse_eventmodeling(code);
    if frames.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(360.0).min(940.0);
    let lane_label_w = 88.0;
    let n = frames.len() as f32;
    let gap = 14.0;
    let card_w = ((avail - lane_label_w - 20.0) / n - gap).clamp(76.0, 140.0);
    let card_h = 52.0;
    let lane_h = 74.0;
    let top_pad = 26.0;
    let h = top_pad + lane_h * 3.0 + 18.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.panel);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    let lanes = ["界面 UI", "命令 / 读模型", "领域事件"];
    for (li, label) in lanes.iter().enumerate() {
        let ly = rect.top() + top_pad + li as f32 * lane_h;
        let lane_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 8.0, ly),
            Vec2::new(avail - 16.0, lane_h - 4.0),
        );
        p.rect_filled(
            lane_rect,
            6.0,
            if li % 2 == 0 {
                theme.code_bg.gamma_multiply(0.55)
            } else {
                theme.panel
            },
        );
        p.text(
            egui::pos2(rect.left() + 18.0, ly + (lane_h - 4.0) / 2.0),
            Align2::LEFT_CENTER,
            *label,
            FontId::proportional(11.0),
            theme.dim,
        );
        p.line_segment(
            [
                egui::pos2(rect.left() + lane_label_w, ly + 8.0),
                egui::pos2(rect.left() + lane_label_w, ly + lane_h - 12.0),
            ],
            Stroke::new(1.0, theme.border.gamma_multiply(0.7)),
        );
    }
    // 帧卡片位置。
    let mut cards: Vec<(Rect, &EmFrame, usize, Color32, &'static str)> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let (tag, lane, color) = kind_meta(&f.kind, theme);
        let x = rect.left() + lane_label_w + 10.0 + i as f32 * (card_w + gap);
        let y = rect.top() + top_pad + lane as f32 * lane_h + (lane_h - 4.0 - card_h) / 2.0;
        cards.push((
            Rect::from_min_size(egui::pos2(x, y), Vec2::new(card_w, card_h)),
            f,
            lane as usize,
            color,
            tag,
        ));
    }
    let centers: HashMap<&str, Pos2> = cards
        .iter()
        .map(|(r, f, ..)| (f.id.as_str(), r.center()))
        .collect();
    // 连线：顺序流 + 读模型回指。
    for i in 0..cards.len() {
        let (r, f, ..) = &cards[i];
        if let Some(t) = &f.target
            && let Some(&tc) = centers.get(t.as_str())
        {
            let s = egui::pos2(r.left() + 6.0, r.bottom());
            let e = egui::pos2(tc.x, tc.y + 18.0);
            paint_dashed_line(p, s, e, theme.accent, 1.3);
            paint_arrow_head(
                p,
                e,
                ((e - s).normalized().x, (e - s).normalized().y),
                theme.accent,
                ArrowHead::Triangle,
            );
            continue;
        }
        if let Some((nr, ..)) = cards.get(i + 1) {
            let s = egui::pos2(r.right(), r.center().y);
            let e = egui::pos2(nr.left(), nr.center().y);
            p.line_segment([s, e], Stroke::new(1.2, theme.dim.gamma_multiply(0.8)));
            paint_arrow_head(p, e, (1.0, 0.0), theme.dim, ArrowHead::Triangle);
        }
    }
    // 卡片。
    for (r, f, _, color, tag) in &cards {
        p.rect_filled(*r, 6.0, color.gamma_multiply(0.20));
        p.rect_stroke(
            *r,
            6.0,
            Stroke::new(1.2, color.gamma_multiply(0.9)),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_min_size(r.min, Vec2::new(r.width(), 15.0)),
            6.0,
            color.gamma_multiply(0.35),
        );
        p.text(
            egui::pos2(r.center().x, r.top() + 8.0),
            Align2::CENTER_CENTER,
            *tag,
            FontId::monospace(8.0),
            *color,
        );
        let g = ui.fonts_mut(|fnt| {
            fnt.layout(
                f.name.clone(),
                FontId::proportional(11.0),
                theme.heading,
                r.width() - 8.0,
            )
        });
        p.galley(
            egui::pos2(
                r.center().x - g.size().x / 2.0,
                r.center().y + 5.0 - g.size().y / 2.0,
            ),
            g,
            theme.heading,
        );
        p.text(
            egui::pos2(r.right() - 4.0, r.bottom() - 4.0),
            Align2::RIGHT_BOTTOM,
            &f.id,
            FontId::monospace(8.0),
            theme.dim,
        );
    }
    resp
}
