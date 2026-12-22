//! Mermaid 韦恩图（`venn-beta`）：集合圆与交集标签。

use super::*;

pub struct VennSet {
    pub id: String,
    pub label: String,
}

pub struct VennUnion {
    pub members: Vec<String>,
    pub label: String,
}

pub fn parse_venn(code: &str) -> (String, Vec<VennSet>, Vec<VennUnion>) {
    let mut title = String::new();
    let mut sets = Vec::new();
    let mut unions = Vec::new();
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.to_lowercase().starts_with("venn") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title") {
            title = t.trim().trim_matches('"').to_string();
            continue;
        }
        if let Some(rest) = l.strip_prefix("set") {
            let rest = rest.trim();
            let (id, label) = if let Some(i) = rest.find('[') {
                let id = rest[..i].trim().to_string();
                let label = rest[i + 1..]
                    .trim_end_matches(']')
                    .trim_matches('"')
                    .to_string();
                (id, label)
            } else {
                (rest.to_string(), rest.to_string())
            };
            if !id.is_empty() {
                sets.push(VennSet { id, label });
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("union") {
            let rest = rest.trim();
            let Some(i) = rest.find('[') else { continue };
            let members: Vec<String> = rest[..i]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let label = rest[i + 1..]
                .trim_end_matches(']')
                .trim_matches('"')
                .to_string();
            if !members.is_empty() {
                unions.push(VennUnion { members, label });
            }
        }
    }
    (title, sets, unions)
}

pub fn draw_venn(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let (title, sets, unions) = parse_venn(code);
    if sets.len() < 2 {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(320.0).min(900.0);
    let title_h = if title.is_empty() { 0.0 } else { 28.0 };
    let h = title_h + 280.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.panel);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    if !title.is_empty() {
        p.text(
            egui::pos2(rect.center().x, rect.top() + 8.0),
            Align2::CENTER_TOP,
            &title,
            FontId::proportional(13.0),
            theme.heading,
        );
    }
    let cx = rect.center().x;
    let cy = rect.top() + title_h + 138.0;
    let r = 76.0;
    let centers: Vec<Pos2> = match sets.len() {
        2 => vec![egui::pos2(cx - 46.0, cy), egui::pos2(cx + 46.0, cy)],
        _ => vec![
            egui::pos2(cx - 44.0, cy - 34.0),
            egui::pos2(cx + 44.0, cy - 34.0),
            egui::pos2(cx, cy + 46.0),
        ],
    };
    let centers = if sets.len() > 3 {
        (0..sets.len())
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2
                    + i as f32 * std::f32::consts::TAU / sets.len() as f32;
                egui::pos2(cx + a.cos() * 52.0, cy + a.sin() * 52.0)
            })
            .collect()
    } else {
        centers
    };
    let fill = |i: usize| -> Color32 {
        match i % 3 {
            0 => theme.accent,
            1 => Color32::from_rgb(92, 170, 122),
            _ => Color32::from_rgb(212, 128, 176),
        }
    };
    for (i, c) in centers.iter().enumerate() {
        let color = fill(i);
        p.circle_filled(*c, r, color.gamma_multiply(0.20));
        p.circle_stroke(*c, r, Stroke::new(1.6, color.gamma_multiply(0.85)));
    }
    // 集合名称放在圆的外侧。
    for (i, set) in sets.iter().enumerate() {
        let c = centers[i];
        let dir = if centers.len() == 3 {
            match i {
                0 => Vec2::new(-0.55, -0.85),
                1 => Vec2::new(0.55, -0.85),
                _ => Vec2::new(0.0, 0.95),
            }
        } else {
            let v = c - egui::pos2(cx, cy);
            v.normalized()
        };
        let pos = c + dir * (r + 16.0);
        p.text(
            pos,
            Align2::CENTER_CENTER,
            &set.label,
            FontId::proportional(12.5),
            fill(i),
        );
    }
    // 交集 / 并集标签：落在成员圆的公共区域。
    for u in &unions {
        let idx: Vec<usize> = u
            .members
            .iter()
            .filter_map(|m| sets.iter().position(|s| &s.id == m))
            .collect();
        if idx.is_empty() {
            continue;
        }
        let mut pos = Pos2::ZERO;
        for i in &idx {
            pos += centers[*i].to_vec2();
        }
        pos = pos / idx.len() as f32;
        let g = p.layout_no_wrap(u.label.clone(), FontId::proportional(10.5), theme.heading);
        let bg = Rect::from_center_size(pos, g.size() + Vec2::new(10.0, 5.0));
        p.rect_filled(bg, 4.0, theme.bg.gamma_multiply(0.88));
        p.rect_stroke(
            bg,
            4.0,
            Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
        p.galley(
            egui::pos2(pos.x - g.size().x / 2.0, pos.y - g.size().y / 2.0),
            g,
            theme.heading,
        );
    }
    resp
}
