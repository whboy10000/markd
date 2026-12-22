//! Mermaid 架构图（`architecture`，v13 裸关键字）。
//!
//! 只解析 `architecture` 围栏里的 `group` / `service` / `junction` / 连线；
//! 文档中原生 `architecture` 围栏的 `@node/@edge` 编辑器仍走独立实现。

use super::*;

pub struct ArchGroup {
    pub id: String,
    pub label: String,
}

pub struct ArchService {
    pub id: String,
    pub label: String,
    pub group: Option<String>,
}

pub struct ArchEdge {
    pub a: String,
    pub b: String,
}

pub struct ArchData {
    pub groups: Vec<ArchGroup>,
    pub services: Vec<ArchService>,
    pub edges: Vec<ArchEdge>,
}

fn parse_node(rest: &str) -> (String, String) {
    let rest = rest.trim();
    let id_end = rest
        .char_indices()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '_' || *c == '-'))
        .map(|(i, _)| i)
        .unwrap_or(rest.len());
    let id = rest[..id_end].to_string();
    let label = rest
        .find('[')
        .and_then(|i| {
            rest[i + 1..]
                .find(']')
                .map(|j| rest[i + 1..i + 1 + j].to_string())
        })
        .unwrap_or_else(|| id.clone())
        .trim_matches('"')
        .to_string();
    (id, label)
}

fn strip_icon(rest: &str) -> String {
    // 去掉紧跟在 id 后面的 `(icon)`，保留 `[label] in group`。
    let rest = rest.trim();
    if let Some(open) = rest.find('(')
        && let Some(close_rel) = rest[open..].find(')')
        && open < rest.find('[').unwrap_or(usize::MAX)
    {
        let mut out = String::new();
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + close_rel + 1..]);
        return out;
    }
    rest.to_string()
}

fn parse_in_group(rest: &str) -> Option<String> {
    let (_, after) = rest.split_once(" in ")?;
    Some(
        after
            .trim()
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string(),
    )
}

pub fn parse_architecture(code: &str) -> ArchData {
    let mut d = ArchData {
        groups: Vec::new(),
        services: Vec::new(),
        edges: Vec::new(),
    };
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.eq_ignore_ascii_case("architecture") {
            continue;
        }
        if let Some(rest) = l.strip_prefix("group") {
            let cleaned = strip_icon(rest);
            let (id, label) = parse_node(&cleaned);
            if !id.is_empty() {
                d.groups.push(ArchGroup { id, label });
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("service") {
            let body = strip_icon(rest);
            let (id, label) = parse_node(&body);
            if !id.is_empty() {
                d.services.push(ArchService {
                    id,
                    label,
                    group: parse_in_group(rest.trim()),
                });
            }
            continue;
        }
        if let Some(rest) = l.strip_prefix("junction") {
            let (id, _) = parse_node(rest.trim());
            if !id.is_empty() {
                d.services.push(ArchService {
                    id: id.clone(),
                    label: "•".to_string(),
                    group: parse_in_group(rest.trim()),
                });
            }
            continue;
        }
        if let Some((left, right)) = l
            .split_once("-->")
            .or_else(|| l.split_once("->"))
            .or_else(|| l.split_once("--"))
        {
            let a = left
                .trim()
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let b = right
                .trim()
                .split(':')
                .next_back()
                .unwrap_or("")
                .trim()
                .to_string();
            if !a.is_empty() && !b.is_empty() {
                d.edges.push(ArchEdge { a, b });
            }
        }
    }
    d
}

fn trim_to_rect(_c: Pos2, size: Vec2, dir: Vec2) -> f32 {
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

pub fn draw_mermaid_architecture(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let d = parse_architecture(code);
    if d.services.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(360.0).min(940.0);
    // 服务按分组归拢；未分组的放进一个匿名组。
    let mut group_order: Vec<Option<String>> = Vec::new();
    if d.groups.is_empty() {
        group_order.push(None);
    } else {
        for g in &d.groups {
            group_order.push(Some(g.id.clone()));
        }
    }
    for s in &d.services {
        if let Some(g) = &s.group
            && !group_order.iter().any(|x| x.as_deref() == Some(g.as_str()))
        {
            group_order.push(Some(g.clone()));
        }
    }
    let group_label = |gid: &Option<String>| -> String {
        match gid {
            None => "服务".to_string(),
            Some(id) => d
                .groups
                .iter()
                .find(|g| &g.id == id)
                .map(|g| g.label.clone())
                .unwrap_or_else(|| id.clone()),
        }
    };
    let gcount = group_order.len().max(1);
    let gap = 16.0;
    let group_w = ((avail - 24.0 - gap * (gcount - 1) as f32) / gcount as f32).max(160.0);
    let mut group_services: Vec<Vec<&ArchService>> = Vec::new();
    for gid in &group_order {
        let items: Vec<&ArchService> = d
            .services
            .iter()
            .filter(|s| &s.group == gid || (gid.is_none() && s.group.is_none()))
            .collect();
        group_services.push(items);
    }
    let max_svcs = group_services
        .iter()
        .map(|v| v.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let card_h = 44.0;
    let card_gap = 18.0;
    let header_h = 40.0;
    let body_h = header_h + max_svcs as f32 * (card_h + card_gap) + 12.0;
    let h = body_h + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();

    // 先算位置 + 画分组底框与服务卡片。
    let mut centers: HashMap<String, Pos2> = HashMap::new();
    let mut sizes: HashMap<String, Vec2> = HashMap::new();
    let mut cards: Vec<(Rect, &ArchService, usize)> = Vec::new();
    for (gi, gid) in group_order.iter().enumerate() {
        let gx = rect.left() + 12.0 + gi as f32 * (group_w + gap);
        let gr = Rect::from_min_size(
            egui::pos2(gx, rect.top() + 10.0),
            Vec2::new(group_w, body_h),
        );
        p.rect_filled(gr, 12.0, theme.code_bg.gamma_multiply(0.7));
        p.rect_stroke(
            gr,
            12.0,
            Stroke::new(1.2, theme.border),
            egui::StrokeKind::Inside,
        );
        p.text(
            egui::pos2(gr.left() + 12.0, gr.top() + 18.0),
            Align2::LEFT_CENTER,
            group_label(gid),
            FontId::proportional(12.0),
            theme.heading,
        );
        for (si, svc) in group_services[gi].iter().enumerate() {
            let cw = (group_w - 26.0).min(200.0);
            let cr = Rect::from_min_size(
                egui::pos2(
                    gr.center().x - cw / 2.0,
                    gr.top() + header_h + si as f32 * (card_h + card_gap),
                ),
                Vec2::new(cw, card_h),
            );
            let c = cr.center();
            centers.insert(svc.id.clone(), c);
            sizes.insert(svc.id.clone(), cr.size());
            cards.push((cr, svc, si + gi));
        }
    }
    // 连线画在卡片下层。
    for e in &d.edges {
        let (Some(&ca), Some(&cb)) = (centers.get(&e.a), centers.get(&e.b)) else {
            continue;
        };
        let sa = sizes.get(&e.a).copied().unwrap_or(Vec2::new(140.0, card_h));
        let sb = sizes.get(&e.b).copied().unwrap_or(Vec2::new(140.0, card_h));
        let v = cb - ca;
        let dist = v.length().max(1.0);
        let u = v / dist;
        let s = ca + u * trim_to_rect(ca, sa, u);
        let t = cb - u * trim_to_rect(cb, sb, -u);
        if (t - s).dot(u) <= 0.0 {
            continue;
        }
        p.line_segment([s, t], Stroke::new(1.4, theme.dim));
        paint_arrow_head(p, t, (u.x, u.y), theme.dim, ArrowHead::Triangle);
    }
    for (cr, svc, i) in cards {
        p.rect_filled(cr, 8.0, palette_color(theme, i));
        p.rect_stroke(
            cr,
            8.0,
            Stroke::new(1.2, theme.border),
            egui::StrokeKind::Inside,
        );
        // 左侧小图标圆点。
        p.circle_filled(
            egui::pos2(cr.left() + 14.0, cr.center().y),
            5.0,
            theme.accent.gamma_multiply(0.75),
        );
        p.text(
            egui::pos2(cr.left() + 26.0, cr.center().y),
            Align2::LEFT_CENTER,
            &svc.label,
            FontId::proportional(11.5),
            theme.text,
        );
    }
    resp
}
