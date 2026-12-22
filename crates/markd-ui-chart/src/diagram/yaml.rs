//! Mermaid YAML 结构图（`yaml`，v13 新增）：把 YAML 渲染成配置树。

use super::*;

pub struct YamlRow {
    pub depth: usize,
    pub key: String,
    pub value: String,
    pub bullet: bool,
    pub last_at: Vec<bool>,
}

/// 简化的 YAML 结构解析：按缩进建立层级，识别 `key: value`、`- item` 与 `- key: value`。
pub fn parse_yaml(code: &str) -> Vec<YamlRow> {
    let mut parsed: Vec<(usize, String, String, bool)> = Vec::new();
    for raw in code.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.eq_ignore_ascii_case("yaml")
            || trimmed == "---"
        {
            continue;
        }
        let indent: usize = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum();
        let mut rest = trimmed;
        let mut bullet = false;
        if let Some(after) = rest.strip_prefix("- ") {
            bullet = true;
            rest = after.trim();
        } else if rest == "-" {
            bullet = true;
            rest = "";
        }
        let (key, value) = if let Some((k, v)) = rest.split_once(':') {
            let k = k.trim();
            let v = v.trim().trim_matches('"').trim_matches('\'');
            (k.to_string(), v.to_string())
        } else {
            (
                String::new(),
                rest.trim_matches('"').trim_matches('\'').to_string(),
            )
        };
        parsed.push((indent, key, value, bullet));
    }
    let mut stack: Vec<usize> = Vec::new();
    let mut rows: Vec<(usize, String, String, bool)> = Vec::new();
    for (indent, key, value, bullet) in parsed {
        while stack.last().is_some_and(|top| *top >= indent) {
            stack.pop();
        }
        let depth = if indent == 0 { 0 } else { stack.len().max(1) };
        stack.push(indent);
        rows.push((depth, key, value, bullet));
    }
    let max_depth = rows.iter().map(|(d, ..)| *d).max().unwrap_or(0);
    let mut last_index = vec![0usize; max_depth + 1];
    for (i, (d, ..)) in rows.iter().enumerate() {
        last_index[*d] = i;
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, (depth, key, value, bullet))| {
            let mut last_at = Vec::with_capacity(depth);
            for d in 0..depth {
                last_at.push(last_index[d] == i);
            }
            YamlRow {
                depth,
                key,
                value,
                bullet,
                last_at,
            }
        })
        .collect()
}

pub fn draw_yaml(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let rows = parse_yaml(code);
    if rows.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(320.0).min(900.0);
    let row_h = 27.0;
    let h = rows.len() as f32 * row_h + 24.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.panel);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    let indent_w = 20.0;
    let base_x = rect.left() + 20.0;
    for (i, row) in rows.iter().enumerate() {
        let y = rect.top() + 12.0 + i as f32 * row_h;
        let cy = y + row_h / 2.0;
        let x = base_x + row.depth as f32 * indent_w;
        for (d, is_last) in row.last_at.iter().enumerate() {
            let vx = base_x + d as f32 * indent_w - 8.0;
            if !is_last {
                p.line_segment(
                    [egui::pos2(vx, y), egui::pos2(vx, y + row_h)],
                    Stroke::new(1.0, theme.border.gamma_multiply(0.75)),
                );
            }
        }
        let mut tx = x;
        if row.bullet {
            p.circle_filled(egui::pos2(x - 2.0, cy), 2.2, theme.accent);
            tx += 8.0;
        }
        if row.key.is_empty() {
            p.text(
                egui::pos2(tx, cy),
                Align2::LEFT_CENTER,
                &row.value,
                FontId::monospace(11.0),
                theme.text,
            );
            continue;
        }
        p.text(
            egui::pos2(tx, cy),
            Align2::LEFT_CENTER,
            format!("{}:", row.key),
            FontId::monospace(11.5),
            theme.accent,
        );
        let kw = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                format!("{}:", row.key),
                FontId::monospace(11.5),
                theme.accent,
            )
            .size()
            .x
        });
        if !row.value.is_empty() {
            p.text(
                egui::pos2(tx + kw + 8.0, cy),
                Align2::LEFT_CENTER,
                &row.value,
                FontId::monospace(11.0),
                theme.text.gamma_multiply(0.9),
            );
        } else {
            p.rect_filled(
                Rect::from_min_size(egui::pos2(tx + kw + 8.0, cy - 1.0), Vec2::new(24.0, 1.5)),
                0.0,
                theme.border.gamma_multiply(0.6),
            );
        }
    }
    resp
}
