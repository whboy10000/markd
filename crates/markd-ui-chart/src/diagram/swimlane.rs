//! Mermaid 泳道图（`swimlane`，v13 裸关键字；兼容旧 `swimlane-beta`）。
//!
//! v13 官方语法用 `subgraph <id> [泳道名] ... end` 划分泳道，泳道内直接写节点，
//! 泳道外写 `a --> b` 连线。

use super::*;

pub struct SwimNode {
    pub id: String,
    pub label: String,
    pub shape: u8,
    pub lane: usize,
}

pub struct SwimLane {
    pub name: String,
    pub nodes: Vec<SwimNode>,
}

pub struct SwimEdge {
    pub a: String,
    pub b: String,
    pub label: String,
}

pub struct SwimData {
    pub title: String,
    pub lanes: Vec<SwimLane>,
    pub edges: Vec<SwimEdge>,
}

fn parse_subgraph_label(rest: &str) -> String {
    let rest = rest.trim();
    if let Some(open) = rest.find('[')
        && let Some(close) = rest[open..].find(']')
    {
        let label = rest[open + 1..open + close].trim().trim_matches('"');
        if !label.is_empty() {
            return label.to_string();
        }
    }
    rest.split_whitespace()
        .next()
        .unwrap_or("泳道")
        .trim_matches('"')
        .to_string()
}

fn clean_node_label(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .trim_matches(['[', ']', '(', ')', '{', '}'])
        .to_string()
}

fn parse_edge(l: &str) -> Option<SwimEdge> {
    let idx = l.find("-->").or_else(|| l.find("->"))?;
    let len = if l[idx..].starts_with("-->") { 3 } else { 2 };
    let a = l[..idx]
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim()
        .to_string();
    let mut rest = l[idx + len..].trim();
    let mut label = String::new();
    if let Some(after) = rest.strip_prefix('|')
        && let Some(close) = after.find('|')
    {
        label = after[..close].trim().to_string();
        rest = after[close + 1..].trim();
    }
    let b = rest
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    (!a.is_empty() && !b.is_empty()).then_some(SwimEdge { a, b, label })
}

pub fn parse_swimlane(code: &str) -> SwimData {
    let mut data = SwimData {
        title: String::new(),
        lanes: Vec::new(),
        edges: Vec::new(),
    };
    let mut current: Option<usize> = None;
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.to_lowercase().starts_with("swimlane") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title") {
            data.title = t.trim().trim_matches('"').to_string();
            continue;
        }
        if let Some(rest) = l.strip_prefix("subgraph") {
            data.lanes.push(SwimLane {
                name: parse_subgraph_label(rest),
                nodes: Vec::new(),
            });
            current = Some(data.lanes.len() - 1);
            continue;
        }
        if l == "end" {
            current = None;
            continue;
        }
        if l.contains("-->") || l.contains("->") {
            if let Some(e) = parse_edge(l) {
                data.edges.push(e);
            }
            continue;
        }
        // 兼容旧写法：`swimlane "泳道名"` 直接开一条泳道。
        if let Some(rest) = l.strip_prefix("swimlane") {
            data.lanes.push(SwimLane {
                name: rest.trim().trim_matches('"').to_string(),
                nodes: Vec::new(),
            });
            current = Some(data.lanes.len() - 1);
            continue;
        }
        for (id, label, shape) in extract_nodes(l) {
            let label = clean_node_label(&label);
            let lane_idx = current.unwrap_or_else(|| {
                if data.lanes.is_empty() {
                    data.lanes.push(SwimLane {
                        name: "流程".to_string(),
                        nodes: Vec::new(),
                    });
                }
                data.lanes.len() - 1
            });
            if data
                .lanes
                .iter()
                .any(|lane| lane.nodes.iter().any(|n| n.id == id))
            {
                continue;
            }
            data.lanes[lane_idx].nodes.push(SwimNode {
                id,
                label: if label.is_empty() {
                    String::new()
                } else {
                    label
                },
                shape,
                lane: lane_idx,
            });
        }
    }
    data
}

fn trim_rect(_c: Pos2, size: Vec2, dir: Vec2) -> f32 {
    let tx = if dir.x.abs() > 1e-4 {
        size.x / 2.0 / dir.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if dir.y.abs() > 1e-4 {
        size.y / 2.0 / dir.y.abs()
    } else {
        f32::INFINITY
    };
    tx.min(ty)
}

pub fn draw_swimlane(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let data = parse_swimlane(code);
    if data.lanes.is_empty() || data.lanes.iter().all(|l| l.nodes.is_empty()) {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(360.0).min(940.0);
    let label_w = 96.0;
    let max_nodes = data
        .lanes
        .iter()
        .map(|l| l.nodes.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let gap = 34.0;
    let step = ((avail - label_w - 24.0) / max_nodes as f32).clamp(120.0, 196.0);
    let node_w = (step - gap).max(84.0);
    let node_h = 36.0;
    let lane_h = 64.0;
    let lane_gap = 8.0;
    let title_h = if data.title.is_empty() { 10.0 } else { 34.0 };
    let h = title_h + data.lanes.len() as f32 * (lane_h + lane_gap) + 8.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    if !data.title.is_empty() {
        p.text(
            egui::pos2(rect.center().x, rect.top() + 6.0),
            Align2::CENTER_TOP,
            &data.title,
            FontId::proportional(13.0),
            theme.heading,
        );
    }
    // 泳道底框。
    for (li, lane) in data.lanes.iter().enumerate() {
        let y = rect.top() + title_h + li as f32 * (lane_h + lane_gap);
        let lane_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 8.0, y),
            Vec2::new(avail - 16.0, lane_h),
        );
        p.rect_filled(
            lane_rect,
            7.0,
            if li % 2 == 0 {
                theme.code_header.gamma_multiply(0.85)
            } else {
                theme.code_bg.gamma_multiply(0.65)
            },
        );
        p.rect_stroke(
            lane_rect,
            7.0,
            Stroke::new(1.0, theme.border.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_min_size(lane_rect.min, Vec2::new(label_w, lane_h)),
            7.0,
            palette_color(theme, li).gamma_multiply(0.55),
        );
        p.text(
            egui::pos2(lane_rect.left() + label_w / 2.0, lane_rect.center().y),
            Align2::CENTER_CENTER,
            &lane.name,
            FontId::proportional(12.0),
            theme.heading,
        );
        p.line_segment(
            [
                egui::pos2(lane_rect.left() + label_w, lane_rect.top() + 6.0),
                egui::pos2(lane_rect.left() + label_w, lane_rect.bottom() - 6.0),
            ],
            Stroke::new(1.0, theme.border),
        );
    }
    // 节点位置。
    let mut centers: HashMap<String, Pos2> = HashMap::new();
    let mut rects: HashMap<String, Rect> = HashMap::new();
    for (li, lane) in data.lanes.iter().enumerate() {
        let y = rect.top() + title_h + li as f32 * (lane_h + lane_gap) + lane_h / 2.0;
        for (ni, node) in lane.nodes.iter().enumerate() {
            let x = rect.left() + 8.0 + label_w + 16.0 + ni as f32 * step;
            let r = Rect::from_min_size(egui::pos2(x, y - node_h / 2.0), Vec2::new(node_w, node_h));
            centers.insert(node.id.clone(), r.center());
            rects.insert(node.id.clone(), r);
        }
    }
    // 连线。
    for e in &data.edges {
        let (Some(&ca), Some(&cb)) = (centers.get(&e.a), centers.get(&e.b)) else {
            continue;
        };
        let sa = rects
            .get(&e.a)
            .map(|r| r.size())
            .unwrap_or(Vec2::new(node_w, node_h));
        let sb = rects
            .get(&e.b)
            .map(|r| r.size())
            .unwrap_or(Vec2::new(node_w, node_h));
        let v = cb - ca;
        let dist = v.length().max(1.0);
        let u = v / dist;
        let s = ca + u * trim_rect(ca, sa, u);
        let t = cb - u * trim_rect(cb, sb, -u);
        if (t - s).dot(u) <= 0.0 {
            continue;
        }
        p.line_segment([s, t], Stroke::new(1.4, theme.dim));
        paint_arrow_head(p, t, (u.x, u.y), theme.dim, ArrowHead::Triangle);
        if !e.label.is_empty() {
            let mid = s + (t - s) * 0.5;
            let g = p.layout_no_wrap(e.label.clone(), FontId::proportional(10.0), theme.accent);
            let bg = Rect::from_center_size(mid, g.size() + Vec2::new(8.0, 4.0));
            p.rect_filled(bg, 4.0, theme.bg.gamma_multiply(0.92));
            p.rect_stroke(
                bg,
                4.0,
                Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
            p.galley(
                egui::pos2(mid.x - g.size().x / 2.0, mid.y - g.size().y / 2.0),
                g,
                theme.accent,
            );
        }
    }
    // 节点卡片。
    for (li, lane) in data.lanes.iter().enumerate() {
        for node in &lane.nodes {
            let r = rects[&node.id];
            let radius = if node.shape == 1 || node.shape == 2 {
                14.0
            } else {
                6.0
            };
            p.rect_filled(r, radius, palette_color(theme, li + 1));
            p.rect_stroke(
                r,
                radius,
                Stroke::new(1.2, theme.border),
                egui::StrokeKind::Inside,
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                &node.label,
                FontId::proportional(11.5),
                theme.text,
            );
        }
    }
    resp
}
