//! 右侧文档缩略图（Minimap）：把整篇文档压缩成一条可拖动的纵向概览。
//!
//! - 只在「视图 → 缩略图」开启时显示，浮在编辑区右缘（避开右上/右下角跳转按钮）；
//! - 混合模式按排版表的块高抽样绘制每块的缩略线条，长文档最多抽 180 个样本，
//!   每帧开销与文档总块数无关；源码模式按源码行抽样绘制；
//! - 半透明视口框表示当前滚到的位置；点击 / 拖动缩略图直接把正文滚到对应位置。

use super::super::*;

/// 缩略图面板宽度（pt）。
pub(in crate::editor) const MINIMAP_WIDTH: f32 = 62.0;
/// 距离编辑区右缘的留白（空出最右侧的悬浮滚动条）。
const RIGHT_MARGIN: f32 = 14.0;
/// 面板上下让出的空间，避免和右上/右下角的悬浮跳转按钮重叠。
const CORNER_RESERVE: f32 = 60.0;
/// 面板内边距。
const TRACK_PAD_X: f32 = 7.0;
const TRACK_PAD_Y: f32 = 8.0;
/// 长文档缩略图最多抽样多少个块 / 源码行（保证每帧开销固定）。
const MAX_SAMPLES: usize = 180;

fn with_alpha(c: egui::Color32, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 缩略图面板与内部绘制轨道的几何（供绘制与测试共用）。
fn panel_geometry(scroll_inner: egui::Rect) -> Option<(egui::Rect, egui::Rect)> {
    if scroll_inner.width() < 220.0 || scroll_inner.height() < 120.0 {
        return None;
    }
    let width = MINIMAP_WIDTH.min(scroll_inner.width() * 0.22).max(36.0);
    let vgap = if scroll_inner.height() >= 300.0 {
        CORNER_RESERVE
    } else {
        8.0
    };
    let right = scroll_inner.right() - RIGHT_MARGIN;
    let left = right - width;
    let top = scroll_inner.top() + vgap;
    let bottom = scroll_inner.bottom() - vgap;
    if bottom - top < 60.0 {
        return None;
    }
    let panel = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
    let track = panel.shrink2(egui::vec2(TRACK_PAD_X, TRACK_PAD_Y));
    Some((panel, track))
}

/// 指针纵坐标（屏幕坐标）→ 内容滚动偏移：让视口中心对齐指针。
fn pointer_to_scroll(pointer_y: f32, track: egui::Rect, content_h: f32, viewport_h: f32) -> f32 {
    let max_scroll = (content_h - viewport_h).max(0.0);
    if max_scroll <= 0.0 || track.height() <= 0.0 {
        return 0.0;
    }
    let ratio = ((pointer_y - track.top()) / track.height()).clamp(0.0, 1.0);
    (ratio * content_h - viewport_h * 0.5).clamp(0.0, max_scroll)
}

struct MinimapFrame {
    track: egui::Rect,
    response: egui::Response,
}

fn begin(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    theme: &Theme,
    tab_key: u64,
    scroll_inner: egui::Rect,
    content_h: f32,
    viewport_h: f32,
    offset: f32,
) -> Option<MinimapFrame> {
    let (panel, track) = panel_geometry(scroll_inner)?;
    let p = ui.painter();
    p.rect_filled(
        panel,
        egui::CornerRadius::same(10),
        with_alpha(theme.panel, 242),
    );
    p.rect_stroke(
        panel,
        egui::CornerRadius::same(10),
        egui::Stroke::new(1.0, with_alpha(theme.border, 220)),
        egui::StrokeKind::Inside,
    );

    let response = ui.interact(
        panel,
        ui.make_persistent_id(("editor_minimap", tab_key)),
        egui::Sense::click_and_drag(),
    );
    // 缩略图是悬浮层：空白点击 / 右键 / 折叠标题这些几何判定必须避开它。
    state.pointer_guard = Some(state.pointer_guard.map_or(panel, |g| g.union(panel)));
    #[cfg(any(test, feature = "test-support"))]
    {
        state.last_minimap_rect = Some(panel);
    }

    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
    let primary_down = ui.ctx().input(|i| i.pointer.primary_down());
    let dragging_panel =
        primary_down && (response.dragged() || pointer.is_some_and(|p| panel.contains(p)));
    if response.clicked() || dragging_panel {
        if let Some(pos) = pointer {
            state.scroll_to_y_req = Some(pointer_to_scroll(pos.y, track, content_h, viewport_h));
            state.scroll_anim = None;
            ui.ctx().request_repaint();
        }
    }

    // 当前视口框：半透明主题色填充 + 描边，让用户一眼看出正在看文档的哪一段。
    let max_scroll = (content_h - viewport_h).max(0.0);
    let vp_h = if content_h > 0.5 {
        (viewport_h / content_h * track.height()).clamp(16.0, track.height())
    } else {
        track.height()
    };
    let vp_top = if max_scroll > 0.0 {
        track.top() + (offset.max(0.0) / max_scroll) * (track.height() - vp_h)
    } else {
        track.top()
    };
    let vp_rect = egui::Rect::from_min_size(
        egui::pos2(track.left() - 2.0, vp_top),
        egui::vec2(track.width() + 4.0, vp_h),
    );
    p.rect_filled(
        vp_rect,
        egui::CornerRadius::same(4),
        with_alpha(theme.accent, 34),
    );
    p.rect_stroke(
        vp_rect,
        egui::CornerRadius::same(4),
        egui::Stroke::new(1.2, with_alpha(theme.accent, 190)),
        egui::StrokeKind::Inside,
    );
    Some(MinimapFrame { track, response })
}

/// 混合模式缩略图：块级概览 + 视口框 + 点击/拖动跳转。
#[allow(clippy::too_many_arguments)]
pub(in crate::editor) fn show_hybrid(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    doc: &Document,
    theme: &Theme,
    tab_key: u64,
    scroll_inner: egui::Rect,
    content_h: f32,
    viewport_h: f32,
    offset: f32,
) {
    let Some(frame) = begin(
        ui,
        state,
        theme,
        tab_key,
        scroll_inner,
        content_h,
        viewport_h,
        offset,
    ) else {
        return;
    };
    let _ = frame.response;
    let track = frame.track;
    let n = doc.blocks.len();
    if n == 0 || content_h <= 0.5 {
        return;
    }
    let p = ui.painter();
    // 长文档按块下标等距抽样：最多 180 个样本，每帧开销不随块数增长。
    let step = n.div_ceil(MAX_SAMPLES).max(1);
    let mut idx = 0usize;
    while idx < n {
        let next = (idx + step).min(n);
        let top = state.layout.top(idx);
        let next_top = if next < n {
            state.layout.top(next)
        } else {
            content_h.max(top)
        };
        if next_top > top + 0.05 {
            let y0 = track.top() + (top / content_h).clamp(0.0, 1.0) * track.height();
            let y1 = track.top() + (next_top / content_h).clamp(0.0, 1.0) * track.height();
            if y1 - y0 >= 0.4 {
                paint_block(p, doc.blocks.get(idx), track, theme, y0, y1, idx);
            }
        }
        idx = next;
    }
}

fn paint_block(
    p: &egui::Painter,
    block: Option<&Block>,
    track: egui::Rect,
    theme: &Theme,
    y0: f32,
    y1: f32,
    idx: usize,
) {
    let Some(block) = block else { return };
    match block {
        Block::Blank { .. } => {}
        Block::Rule { .. } => {
            let y = (y0 + y1) * 0.5;
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 2.0, y - 0.8),
                    egui::pos2(track.right() - 2.0, y + 0.8),
                ),
                egui::CornerRadius::same(1),
                with_alpha(theme.dim, 130),
            );
        }
        Block::Heading { level, .. } => {
            let thickness: f32 = match level {
                1 => 3.4,
                2 => 2.8,
                _ => 2.2,
            };
            let thickness = thickness.min((y1 - y0).max(1.8));
            let top = y0 + ((y1 - y0 - thickness) * 0.35).max(0.0);
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 1.0, top),
                    egui::pos2(track.right() - 3.0, top + thickness),
                ),
                egui::CornerRadius::same(1),
                with_alpha(theme.accent, 205),
            );
        }
        Block::Code { .. } | Block::CodeGroup { .. } => {
            let rect = egui::Rect::from_min_max(
                egui::pos2(track.left() + 4.0, y0 + 1.0),
                egui::pos2(track.right() - 4.0, (y1 - 1.0).max(y0 + 2.2)),
            );
            p.rect_filled(
                rect,
                egui::CornerRadius::same(2),
                with_alpha(theme.code_bg, 190),
            );
            paint_text_lines(p, rect, theme, idx, 3, 0.86, theme.dim, 120);
        }
        Block::Table { .. } | Block::LiveTable { .. } => {
            let rect = egui::Rect::from_min_max(
                egui::pos2(track.left() + 1.0, y0 + 0.8),
                egui::pos2(track.right() - 2.0, (y1 - 0.8).max(y0 + 2.4)),
            );
            p.rect_filled(
                rect,
                egui::CornerRadius::same(2),
                with_alpha(theme.text, 42),
            );
            paint_text_lines(p, rect, theme, idx, 3, 0.9, theme.text, 105);
        }
        Block::Math { .. } => {
            let rect = egui::Rect::from_center_size(
                egui::pos2(track.center().x, (y0 + y1) * 0.5),
                egui::vec2(track.width() * 0.62, 2.0),
            );
            p.rect_filled(
                rect,
                egui::CornerRadius::same(1),
                with_alpha(theme.accent, 150),
            );
        }
        Block::Diagram { .. } => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 4.0, y0 + 1.0),
                    egui::pos2(track.right() - 4.0, (y1 - 1.0).max(y0 + 3.0)),
                ),
                theme,
                idx,
                3,
                0.8,
                theme.accent,
                115,
            );
        }
        Block::FrontMatter { .. } | Block::Toc { .. } => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 3.0, y0 + 1.0),
                    egui::pos2(track.right() - 3.0, (y1 - 1.0).max(y0 + 3.0)),
                ),
                theme,
                idx,
                3,
                0.78,
                theme.dim,
                95,
            );
        }
        Block::Quote { level, .. } => {
            let indent = 3.0 + (*level as f32).min(2.0) * 3.0;
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + indent, y0 + 0.8),
                    egui::pos2(track.right() - 4.0, (y1 - 0.8).max(y0 + 2.2)),
                ),
                theme,
                idx,
                3,
                0.82,
                theme.quote,
                130,
            );
        }
        Block::ListItem { .. } => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 4.0, y0 + 0.8),
                    egui::pos2(track.right() - 4.0, (y1 - 0.8).max(y0 + 2.2)),
                ),
                theme,
                idx,
                3,
                0.8,
                theme.dim,
                125,
            );
        }
        _ => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 1.0, y0 + 0.8),
                    egui::pos2(track.right() - 3.0, (y1 - 0.8).max(y0 + 2.2)),
                ),
                theme,
                idx,
                3,
                0.78,
                theme.dim,
                118,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_text_lines(
    p: &egui::Painter,
    area: egui::Rect,
    theme: &Theme,
    idx: usize,
    max_lines: usize,
    max_width_factor: f32,
    color: egui::Color32,
    alpha: u8,
) {
    let _ = theme;
    let line_h = 1.55_f32;
    let gap = 1.65_f32;
    let mut y = area.top();
    let mut k = 0usize;
    while k < max_lines && y + line_h <= area.bottom() + 0.2 {
        // 用块下标与行号做确定性扰动，让缩略图线条像真实文字一样长短不齐。
        let var = ((idx * 31 + k * 17 + 5) % 23) as f32 / 22.0;
        let wf = (max_width_factor * (0.68 + 0.32 * var)).clamp(0.25, 1.0);
        let x1 = area.left() + area.width() * wf;
        p.rect_filled(
            egui::Rect::from_min_max(egui::pos2(area.left(), y), egui::pos2(x1, y + line_h)),
            egui::CornerRadius::same(1),
            with_alpha(color, alpha),
        );
        y += line_h + gap;
        k += 1;
    }
}

/// 源码模式缩略图：按源码行等距抽样绘制短横线。
#[allow(clippy::too_many_arguments)]
pub(in crate::editor) fn show_source(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    theme: &Theme,
    tab_key: u64,
    scroll_inner: egui::Rect,
    content_h: f32,
    viewport_h: f32,
    offset: f32,
) {
    let Some(frame) = begin(
        ui,
        state,
        theme,
        tab_key,
        scroll_inner,
        content_h,
        viewport_h,
        offset,
    ) else {
        return;
    };
    let _ = frame.response;
    let track = frame.track;
    let rows = state.source.minimap_line_count();
    if rows == 0 || content_h <= 0.5 {
        return;
    }
    let max_w = state.source.minimap_max_width().max(1.0);
    let p = ui.painter();
    let step = rows.div_ceil(MAX_SAMPLES).max(1);
    let mut idx = 0usize;
    while idx < rows {
        let y = track.top() + (idx as f32 / rows as f32) * track.height();
        if y > track.bottom() - 1.0 {
            break;
        }
        let frac = (state.source.minimap_line_width(idx) / max_w).clamp(0.08, 1.0);
        let width = (track.width() - 4.0) * frac;
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(track.left() + 1.0, y),
                egui::pos2(track.left() + 1.0 + width, y + 1.55),
            ),
            egui::CornerRadius::same(1),
            with_alpha(theme.dim, 118),
        );
        idx += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_maps_to_expected_scroll_positions() {
        let track = egui::Rect::from_min_max(egui::pos2(0.0, 100.0), egui::pos2(60.0, 400.0));
        // 顶部：夹到 0；底部：夹到最大偏移；中间：视口中心对齐指针。
        assert_eq!(pointer_to_scroll(100.0, track, 2000.0, 500.0), 0.0);
        assert_eq!(pointer_to_scroll(400.0, track, 2000.0, 500.0), 1500.0);
        let mid = pointer_to_scroll(250.0, track, 2000.0, 500.0);
        assert!((mid - 750.0).abs() < 1.0, "mid={mid}");
    }

    #[test]
    fn geometry_reserves_right_edge_and_corners() {
        let inner = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 600.0));
        let (panel, track) = panel_geometry(inner).expect("应生成缩略图面板");
        assert!(
            panel.right() <= inner.right() - 10.0,
            "右侧应留出滚动条空间"
        );
        assert!(panel.top() >= 50.0 && panel.bottom() <= inner.bottom() - 50.0);
        assert!(track.width() < panel.width() && track.height() < panel.height());
        // 窗口太小时直接不画，避免挤压正文。
        let tiny = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(160.0, 100.0));
        assert!(panel_geometry(tiny).is_none());
    }
}
