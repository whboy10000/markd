//! Mermaid Wardley 地图（`wardley`，v13 裸关键字）：可见度 × 演化阶段。

use super::*;

pub struct WNode {
    pub name: String,
    pub vis: f32,
    pub evo: f32,
    pub anchor: bool,
}

pub struct WData {
    pub title: String,
    pub nodes: Vec<WNode>,
    pub edges: Vec<(String, String)>,
    pub evolves: Vec<(String, f32)>,
}

fn parse_coords(s: &str) -> Option<(f32, f32)> {
    let open = s.find('[')?;
    let close = s[open..].find(']')? + open;
    let mut it = s[open + 1..close].split(',');
    let vis = it.next()?.trim().parse::<f32>().ok()?;
    let evo = it.next()?.trim().parse::<f32>().ok()?;
    Some((vis.clamp(0.0, 1.0), evo.clamp(0.0, 1.0)))
}

pub fn parse_wardley(code: &str) -> WData {
    let mut d = WData {
        title: String::new(),
        nodes: Vec::new(),
        edges: Vec::new(),
        evolves: Vec::new(),
    };
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.to_lowercase().starts_with("wardley") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title") {
            d.title = t.trim().trim_matches('"').to_string();
            continue;
        }
        if l.starts_with("anchor") || l.starts_with("component") {
            let anchor = l.starts_with("anchor");
            let rest = l
                .strip_prefix("anchor")
                .or_else(|| l.strip_prefix("component"))
                .unwrap_or("")
                .trim();
            if let Some((vis, evo)) = parse_coords(rest) {
                let name = rest
                    .split('[')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .to_string();
                if !name.is_empty() {
                    d.nodes.push(WNode {
                        name,
                        vis,
                        evo,
                        anchor,
                    });
                }
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("evolve") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() >= 2
                && let Ok(x) = parts[parts.len() - 1].parse::<f32>()
            {
                let name = parts[..parts.len() - 1]
                    .join(" ")
                    .trim_matches('"')
                    .to_string();
                d.evolves.push((name, x.clamp(0.0, 1.0)));
            }
            continue;
        }
        if let Some((a, b)) = l.split_once("->") {
            let a = a.trim().trim_matches('"').to_string();
            let b = b.trim().trim_matches('"').to_string();
            if !a.is_empty() && !b.is_empty() {
                d.edges.push((a, b));
            }
        }
    }
    d
}

pub fn draw_wardley(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let d = parse_wardley(code);
    if d.nodes.is_empty() {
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
    let title_h = if d.title.is_empty() { 8.0 } else { 28.0 };
    if !d.title.is_empty() {
        p.text(
            egui::pos2(rect.center().x, rect.top() + 8.0),
            Align2::CENTER_TOP,
            &d.title,
            FontId::proportional(13.0),
            theme.heading,
        );
    }
    let plot = Rect::from_min_max(
        egui::pos2(rect.left() + 46.0, rect.top() + title_h + 12.0),
        egui::pos2(rect.right() - 20.0, rect.bottom() - 42.0),
    );
    // 四个演化阶段底纹。
    let stage_names = ["Genesis", "Custom", "Product", "Commodity"];
    let band_w = plot.width() / 4.0;
    for i in 0..4 {
        let band = Rect::from_min_max(
            egui::pos2(plot.left() + i as f32 * band_w, plot.top()),
            egui::pos2(plot.left() + (i + 1) as f32 * band_w, plot.bottom()),
        );
        if i % 2 == 1 {
            p.rect_filled(band, 0.0, theme.code_bg.gamma_multiply(0.55));
        }
        p.text(
            egui::pos2(band.center().x, plot.bottom() + 8.0),
            Align2::CENTER_TOP,
            stage_names[i],
            FontId::proportional(9.5),
            theme.dim,
        );
    }
    for i in 0..=4 {
        let t = i as f32 / 4.0;
        let x = plot.left() + t * plot.width();
        let y = plot.top() + t * plot.height();
        p.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            Stroke::new(1.0, theme.border.gamma_multiply(0.55)),
        );
        p.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            Stroke::new(1.0, theme.border.gamma_multiply(0.55)),
        );
    }
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.2, theme.border),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(plot.left(), rect.top() + title_h - 2.0),
        Align2::LEFT_CENTER,
        "可见度 ↑",
        FontId::proportional(10.0),
        theme.dim,
    );
    p.text(
        egui::pos2(plot.right(), plot.bottom() + 24.0),
        Align2::RIGHT_CENTER,
        "演化 →",
        FontId::proportional(10.0),
        theme.dim,
    );
    let pos = |n: &WNode| {
        egui::pos2(
            plot.left() + n.evo * plot.width(),
            plot.bottom() - n.vis * plot.height(),
        )
    };
    let find = |name: &str| d.nodes.iter().find(|n| n.name == name);
    // 依赖连线先画在节点下层。
    for (a, b) in &d.edges {
        if let (Some(na), Some(nb)) = (find(a), find(b)) {
            let pa = pos(na);
            let pb = pos(nb);
            let v = pb - pa;
            let dist = v.length().max(1.0);
            let u = v / dist;
            let s = pa + u * 26.0;
            let e = pb - u * 26.0;
            if (e - s).dot(u) > 0.0 {
                p.line_segment([s, e], Stroke::new(1.3, theme.dim.gamma_multiply(0.9)));
                paint_arrow_head(p, e, (u.x, u.y), theme.dim, ArrowHead::Triangle);
            }
        }
    }
    // 演化箭头：从当前节点指向目标演化位置的空心圆。
    for (name, x) in &d.evolves {
        if let Some(n) = find(name) {
            let from = pos(n);
            let to = egui::pos2(plot.left() + x.clamp(0.0, 1.0) * plot.width(), from.y);
            paint_dashed_line(p, from, to, theme.accent, 1.3);
            p.circle_stroke(to, 6.0, Stroke::new(1.6, theme.accent));
            paint_arrow_head(
                p,
                to - (to - from).normalized() * 8.0,
                (1.0, 0.0),
                theme.accent,
                ArrowHead::Triangle,
            );
        }
    }
    // 节点胶囊。
    for (i, n) in d.nodes.iter().enumerate() {
        let c = pos(n);
        let g = p.layout_no_wrap(n.name.clone(), FontId::proportional(11.5), theme.heading);
        let sz = g.size() + Vec2::new(18.0, 10.0);
        let r = Rect::from_center_size(c, sz);
        let fill = if n.anchor {
            theme.accent.gamma_multiply(0.22)
        } else {
            palette_color(theme, i)
        };
        p.rect_filled(r, 7.0, fill);
        p.rect_stroke(
            r,
            7.0,
            Stroke::new(1.2, if n.anchor { theme.accent } else { theme.border }),
            egui::StrokeKind::Inside,
        );
        p.galley(
            egui::pos2(c.x - g.size().x / 2.0, c.y - g.size().y / 2.0),
            g,
            theme.heading,
        );
    }
    resp
}
