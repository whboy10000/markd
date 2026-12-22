//! Mermaid TreeView（`treeView`，v13 裸关键字）：缩进目录树。

use super::*;

pub struct TreeRow {
    pub depth: usize,
    pub label: String,
    pub is_dir: bool,
    pub last: bool,
    /// 每一层当前节点是否是该层最后一个（画竖向引导线用）。
    pub last_at: Vec<bool>,
}

/// 解析缩进树。缩进按最小正增量归一化，兼容 2 空格 / 4 空格 / Tab。
pub fn parse_treeview(code: &str) -> Vec<TreeRow> {
    let mut raw: Vec<(usize, String)> = Vec::new();
    for line in code.lines() {
        let l = line.trim();
        if l.is_empty()
            || l.starts_with("%%")
            || l.trim_start().to_lowercase().starts_with("treeview")
        {
            continue;
        }
        let indent: usize = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        raw.push((indent, l.to_string()));
    }
    let mut indents: Vec<usize> = raw.iter().map(|(i, _)| *i).filter(|i| *i > 0).collect();
    indents.sort_unstable();
    indents.dedup();
    let step = indents.first().copied().unwrap_or(2).max(1);

    let mut depths: Vec<usize> = raw
        .iter()
        .map(|(i, _)| {
            if *i == 0 {
                0
            } else {
                (i.saturating_sub(indents.first().copied().unwrap_or(*i)) / step).max(1)
            }
        })
        .collect();
    // 用栈把「缩进跳级」压成合理的父子深度，避免出现 depth 2 没有 depth 1 的情况。
    let mut stack: Vec<usize> = Vec::new();
    for d in depths.iter_mut() {
        while stack.last().is_some_and(|top| *top >= *d) {
            stack.pop();
        }
        *d = stack.len();
        stack.push(*d);
    }
    // 找每层最后一个节点。
    let mut last_index = vec![0usize; depths.iter().copied().max().unwrap_or(0) + 1];
    for (i, d) in depths.iter().enumerate() {
        last_index[*d] = i;
    }
    let mut rows = Vec::new();
    for (i, ((_, label), depth)) in raw.into_iter().zip(depths.iter().copied()).enumerate() {
        let mut last_at = Vec::with_capacity(depth);
        for d in 0..depth {
            last_at.push(last_index[d] == i);
        }
        let is_dir = label.ends_with('/') || label.ends_with('\\');
        rows.push(TreeRow {
            depth,
            label: label.trim_end_matches(['/', '\\']).to_string(),
            is_dir,
            last: last_index[depth] == i,
            last_at,
        });
    }
    rows
}

pub fn draw_treeview(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let rows = parse_treeview(code);
    if rows.is_empty() {
        return raw_code(ui, code, theme);
    }
    let avail = ui.available_width().max(320.0).min(900.0);
    let row_h = 28.0;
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
    let base_x = rect.left() + 18.0;
    for (i, row) in rows.iter().enumerate() {
        let y = rect.top() + 12.0 + i as f32 * row_h;
        let cy = y + row_h / 2.0;
        let x = base_x + row.depth as f32 * indent_w;
        // 竖向引导线 + 本行折角。
        for (d, is_last) in row.last_at.iter().enumerate() {
            let vx = base_x + d as f32 * indent_w - 8.0;
            if !is_last {
                p.line_segment(
                    [egui::pos2(vx, y), egui::pos2(vx, y + row_h)],
                    Stroke::new(1.0, theme.border.gamma_multiply(0.8)),
                );
            }
            if d + 1 == row.depth {
                p.line_segment(
                    [egui::pos2(vx, cy), egui::pos2(x - 12.0, cy)],
                    Stroke::new(1.0, theme.border.gamma_multiply(0.8)),
                );
            }
        }
        // 文件夹 / 文件小图标。
        let icon = Rect::from_center_size(egui::pos2(x, cy), Vec2::splat(15.0));
        if row.is_dir {
            let c = palette_color(theme, 0);
            p.rect_filled(icon.shrink2(Vec2::new(0.0, 2.0)), 3.0, c);
            p.rect_stroke(
                icon.shrink2(Vec2::new(0.0, 2.0)),
                3.0,
                Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
        } else {
            let c = theme.code_header;
            p.rect_filled(icon.shrink2(Vec2::new(2.0, 0.0)), 2.0, c);
            p.rect_stroke(
                icon.shrink2(Vec2::new(2.0, 0.0)),
                2.0,
                Stroke::new(1.0, theme.border),
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    egui::pos2(icon.left() + 4.0, cy - 2.0),
                    egui::pos2(icon.right() - 4.0, cy - 2.0),
                ],
                Stroke::new(1.0, theme.dim),
            );
            p.line_segment(
                [
                    egui::pos2(icon.left() + 4.0, cy + 2.0),
                    egui::pos2(icon.right() - 6.0, cy + 2.0),
                ],
                Stroke::new(1.0, theme.dim),
            );
        }
        p.text(
            egui::pos2(x + 14.0, cy),
            Align2::LEFT_CENTER,
            &row.label,
            FontId::proportional(12.5),
            if row.is_dir {
                theme.heading
            } else {
                theme.text
            },
        );
    }
    resp
}
