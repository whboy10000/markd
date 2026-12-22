//! Mermaid JSON 结构图（`json`，v13 新增）：把 JSON 渲染成键值树。

use super::*;

pub struct KvRow {
    pub depth: usize,
    pub key: String,
    pub value: String,
    /// 0=标量 1=对象 2=数组。
    pub kind: u8,
    pub last_at: Vec<bool>,
}

fn value_kind(v: &serde_json::Value) -> u8 {
    match v {
        serde_json::Value::Object(_) => 1,
        serde_json::Value::Array(_) => 2,
        _ => 0,
    }
}

fn scalar_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => format!("\"{s}\""),
        serde_json::Value::Null => "null".to_string(),
        other => other.to_string(),
    }
}

fn flatten(
    value: &serde_json::Value,
    depth: usize,
    key: String,
    out: &mut Vec<(usize, String, String, u8)>,
) {
    let kind = value_kind(value);
    let text = match value {
        serde_json::Value::Object(map) => format!("{{ {} 项 }}", map.len()),
        serde_json::Value::Array(items) => format!("[ {} 项 ]", items.len()),
        other => scalar_text(other),
    };
    out.push((depth, key, text, kind));
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                flatten(v, depth + 1, k.clone(), out);
            }
        }
        serde_json::Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                flatten(v, depth + 1, format!("[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// 解析 `json` 围栏正文：首个 `{`/`[` 起的整段 JSON。
pub fn parse_json(code: &str) -> Vec<KvRow> {
    let body = code
        .lines()
        .filter(|l| {
            let t = l.trim_start().to_lowercase();
            !(t.starts_with("json") && !t.contains(['{', '[']))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) else {
        return Vec::new();
    };
    let mut flat = Vec::new();
    let root_key = match &value {
        serde_json::Value::Object(_) => "root".to_string(),
        serde_json::Value::Array(_) => "root".to_string(),
        _ => "value".to_string(),
    };
    flatten(&value, 0, root_key, &mut flat);
    let max_depth = flat.iter().map(|(d, ..)| *d).max().unwrap_or(0);
    let mut last_index = vec![0usize; max_depth + 1];
    for (i, (d, ..)) in flat.iter().enumerate() {
        last_index[*d] = i;
    }
    flat.into_iter()
        .enumerate()
        .map(|(i, (depth, key, value, kind))| {
            let mut last_at = Vec::with_capacity(depth);
            for d in 0..depth {
                last_at.push(last_index[d] == i);
            }
            KvRow {
                depth,
                key,
                value,
                kind,
                last_at,
            }
        })
        .collect()
}

pub fn draw_json(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let rows = parse_json(code);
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
        if row.depth > 0 {
            p.line_segment(
                [egui::pos2(x - 12.0, cy), egui::pos2(x - 4.0, cy)],
                Stroke::new(1.0, theme.border.gamma_multiply(0.75)),
            );
        }
        let key_color = if row.kind == 0 {
            theme.heading
        } else {
            theme.accent
        };
        p.text(
            egui::pos2(x, cy),
            Align2::LEFT_CENTER,
            format!("{}:", row.key),
            FontId::monospace(11.5),
            key_color,
        );
        let key_w = ui.fonts_mut(|f| {
            f.layout_no_wrap(format!("{}:", row.key), FontId::monospace(11.5), key_color)
                .size()
                .x
        });
        let val_color = match row.kind {
            1 | 2 => theme.dim,
            _ => theme.text.gamma_multiply(0.9),
        };
        p.text(
            egui::pos2(x + key_w + 8.0, cy),
            Align2::LEFT_CENTER,
            &row.value,
            FontId::monospace(11.0),
            val_color,
        );
        if row.kind != 0 {
            let badge =
                Rect::from_min_size(egui::pos2(x + key_w + 56.0, cy - 7.0), Vec2::new(2.0, 2.0));
            let _ = badge;
            // 容器行右侧再画一条淡色标签，提示可展开的层级。
            p.text(
                egui::pos2(rect.right() - 14.0, cy),
                Align2::RIGHT_CENTER,
                if row.kind == 1 { "object" } else { "array" },
                FontId::monospace(9.0),
                theme.dim.gamma_multiply(0.75),
            );
        }
    }
    resp
}
