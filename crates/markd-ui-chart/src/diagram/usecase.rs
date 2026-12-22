//! Mermaid 用例图（`usecase`，v13 裸关键字）。

use super::*;

pub struct UseCaseActor {
    pub id: String,
    pub label: String,
}

pub struct UseCaseItem {
    pub id: String,
    pub label: String,
}

pub struct UseCaseEdge {
    pub a: String,
    pub b: String,
    pub label: String,
    pub dashed: bool,
}

pub struct UseCaseData {
    pub direction_lr: bool,
    pub boundary: String,
    pub actors: Vec<UseCaseActor>,
    pub cases: Vec<UseCaseItem>,
    pub edges: Vec<UseCaseEdge>,
}

fn parse_named(rest: &str) -> (String, String) {
    let rest = rest.trim();
    let id_end = rest
        .char_indices()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '_' || *c == '-'))
        .map(|(i, _)| i)
        .unwrap_or(rest.len());
    let id = rest[..id_end].to_string();
    let label = rest[id_end..]
        .trim()
        .trim_start_matches(['(', '['])
        .trim_end_matches([')', ']'])
        .trim_matches('"')
        .to_string();
    (
        id,
        if label.is_empty() {
            rest.trim().to_string()
        } else {
            label
        },
    )
}

pub fn parse_usecase(code: &str) -> UseCaseData {
    let mut d = UseCaseData {
        direction_lr: true,
        boundary: String::new(),
        actors: Vec::new(),
        cases: Vec::new(),
        edges: Vec::new(),
    };
    let mut in_boundary = false;
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.eq_ignore_ascii_case("usecase") {
            continue;
        }
        if let Some(rest) = l.strip_prefix("direction") {
            d.direction_lr = !rest.trim().eq_ignore_ascii_case("TB");
            continue;
        }
        if let Some(rest) = l.strip_prefix("actor") {
            let (id, label) = parse_named(rest);
            if !id.is_empty() {
                d.actors.push(UseCaseActor { id, label });
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("systemBoundary") {
            d.boundary = rest.trim().trim_matches('"').to_string();
            in_boundary = true;
            continue;
        }
        if l == "end" {
            in_boundary = false;
            continue;
        }
        // 关系：A --> B / A ..> B : label
        let edge_pos = l
            .find("-->")
            .map(|i| (i, 3, false))
            .or_else(|| l.find("..>").map(|i| (i, 3, true)))
            .or_else(|| l.find("---").map(|i| (i, 3, false)));
        if let Some((idx, len, dashed)) = edge_pos {
            let a = l[..idx].trim().to_string();
            let mut rest = l[idx + len..].trim();
            let mut label = String::new();
            if let Some((b, lb)) = rest.split_once(':') {
                rest = b.trim();
                label = lb.trim().trim_matches('"').to_string();
            }
            let b = rest.trim().to_string();
            if !a.is_empty() && !b.is_empty() {
                d.edges.push(UseCaseEdge {
                    a,
                    b,
                    label,
                    dashed,
                });
            }
            continue;
        }
        if in_boundary || d.boundary.is_empty() {
            let (id, label) = parse_named(l);
            if !id.is_empty() {
                d.cases.push(UseCaseItem { id, label });
            }
        }
    }
    d
}

pub fn draw_usecase(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let d = parse_usecase(code);
    if d.cases.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(360.0).min(920.0);
    let row_h = 58.0;
    let boundary_h = 46.0 + d.cases.len() as f32 * row_h + 16.0;
    let actors_h = d.actors.len() as f32 * 96.0 + 16.0;
    let h = boundary_h.max(actors_h).max(180.0) + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    let boundary = Rect::from_min_max(
        egui::pos2(rect.left() + 142.0, rect.top() + 10.0),
        egui::pos2(rect.right() - 18.0, rect.bottom() - 10.0),
    );
    p.rect_filled(boundary, 10.0, theme.panel);
    p.rect_stroke(
        boundary,
        10.0,
        Stroke::new(1.2, theme.border),
        egui::StrokeKind::Inside,
    );
    let title = if d.boundary.is_empty() {
        "系统边界"
    } else {
        &d.boundary
    };
    p.text(
        egui::pos2(boundary.left() + 14.0, boundary.top() + 14.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        theme.heading,
    );

    // 用例：椭圆胶囊，在边界内垂直均布。
    let oval_w = (boundary.width() - 160.0).clamp(130.0, 200.0);
    let oval_h = 34.0;
    let mut centers: HashMap<String, Pos2> = HashMap::new();
    for (i, c) in d.cases.iter().enumerate() {
        let cy = boundary.top() + 48.0 + row_h * (i as f32 + 0.5) - 8.0;
        let center = egui::pos2(boundary.center().x, cy);
        centers.insert(c.id.clone(), center);
    }
    // 参与者：边界左侧竖排，头在连线中点上方。
    let mut actor_pos: HashMap<String, Pos2> = HashMap::new();
    for (i, a) in d.actors.iter().enumerate() {
        let cy = if d.actors.len() == 1 {
            rect.center().y - 4.0
        } else {
            rect.top() + 54.0 + (i as f32 + 0.5) * ((h - 78.0) / d.actors.len() as f32)
        };
        let c = egui::pos2(rect.left() + 62.0, cy);
        actor_pos.insert(a.id.clone(), c);
    }
    // 连线先画。
    for e in &d.edges {
        let pa = actor_pos.get(&e.a).or_else(|| centers.get(&e.a)).copied();
        let pb = actor_pos.get(&e.b).or_else(|| centers.get(&e.b)).copied();
        let (Some(pa), Some(pb)) = (pa, pb) else {
            continue;
        };
        let v = pb - pa;
        let dist = v.length().max(1.0);
        let u = v / dist;
        let r = if actor_pos.contains_key(&e.a) {
            22.0
        } else {
            oval_h / 2.0 + 4.0
        };
        let r2 = if actor_pos.contains_key(&e.b) {
            22.0
        } else {
            oval_h / 2.0 + 4.0
        };
        let s = pa + u * r;
        let t = pb - u * r2;
        if (t - s).dot(u) > 0.0 {
            if e.dashed {
                paint_dashed_line(p, s, t, theme.dim, 1.2);
            } else {
                p.line_segment([s, t], Stroke::new(1.3, theme.dim));
            }
            paint_arrow_head(p, t, (u.x, u.y), theme.dim, ArrowHead::Triangle);
            if !e.label.is_empty() {
                let mid = s + (t - s) * 0.5;
                p.text(
                    mid + Vec2::new(0.0, -8.0),
                    Align2::CENTER_CENTER,
                    &e.label,
                    FontId::proportional(10.0),
                    theme.dim,
                );
            }
        }
    }
    // 参与者：火柴人 + 名字。
    for a in &d.actors {
        let c = actor_pos[&a.id];
        let col = theme.heading;
        let stroke = Stroke::new(1.7, col);
        p.circle_stroke(egui::pos2(c.x, c.y - 24.0), 8.0, stroke);
        p.line_segment(
            [egui::pos2(c.x, c.y - 16.0), egui::pos2(c.x, c.y + 6.0)],
            stroke,
        );
        p.line_segment(
            [
                egui::pos2(c.x - 13.0, c.y - 7.0),
                egui::pos2(c.x + 13.0, c.y - 7.0),
            ],
            stroke,
        );
        p.line_segment(
            [
                egui::pos2(c.x, c.y + 6.0),
                egui::pos2(c.x - 11.0, c.y + 22.0),
            ],
            stroke,
        );
        p.line_segment(
            [
                egui::pos2(c.x, c.y + 6.0),
                egui::pos2(c.x + 11.0, c.y + 22.0),
            ],
            stroke,
        );
        p.text(
            egui::pos2(c.x, c.y + 36.0),
            Align2::CENTER_TOP,
            &a.label,
            FontId::proportional(11.5),
            theme.heading,
        );
    }
    // 用例椭圆。
    for (i, c) in d.cases.iter().enumerate() {
        let center = centers[&c.id];
        let oval = Rect::from_center_size(center, Vec2::new(oval_w, oval_h));
        p.rect_filled(oval, oval_h / 2.0, palette_color(theme, i));
        p.rect_stroke(
            oval,
            oval_h / 2.0,
            Stroke::new(1.2, theme.border),
            egui::StrokeKind::Inside,
        );
        p.text(
            center,
            Align2::CENTER_CENTER,
            &c.label,
            FontId::proportional(11.5),
            theme.text,
        );
    }
    resp
}
