//! 右侧文档缩略图（Minimap）：把整篇文档压缩成一条可拖动的纵向概览。
//!
//! - 只在「视图 → 缩略图」开启时显示，浮在编辑区右缘（避开右上/右下角跳转按钮）；
//! - 混合模式按排版表的块高抽样绘制每块的缩略线条，长文档最多抽 180 个样本，
//!   每帧开销与文档总块数无关；源码模式按源码行抽样绘制；
//! - 半透明视口框表示当前滚到的位置；点击 / 拖动缩略图直接把正文滚到对应位置。
//!
//! 视觉上不使用侧栏灰 `theme.panel`：浅色为白卡、深色为蓝黑卡，圆角 + 柔和主题阴影 +
//! 品牌靛紫强调色，和工具条、右键菜单的卡片体系保持一致。

use super::super::*;

/// 缩略图面板宽度（pt）。
pub(in crate::editor) const MINIMAP_WIDTH: f32 = 62.0;
/// 距离编辑区右缘的留白（空出最右侧的悬浮滚动条）。
const RIGHT_MARGIN: f32 = 14.0;
/// 面板上下让出的空间，避免和右上/右下角的悬浮跳转按钮重叠。
const CORNER_RESERVE: f32 = 60.0;
/// 面板内边距。
const TRACK_PAD_X: f32 = 8.0;
const TRACK_PAD_Y: f32 = 9.0;
/// 面板圆角。
const PANEL_RADIUS: u8 = 12;
/// 长文档缩略图最多抽样多少个块 / 源码行（保证每帧开销固定）。
const MAX_SAMPLES: usize = 180;

fn with_alpha(c: egui::Color32, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    rgba(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// 缩略图专用调色板：与 `ToolbarPalette` / 右键菜单同一套卡片体系。
#[derive(Clone, Copy)]
struct MinimapPalette {
    card: egui::Color32,
    card_hover: egui::Color32,
    border: egui::Color32,
    border_hover: egui::Color32,
    shadow: egui::Color32,
    /// 正文缩略线条（偏冷的蓝灰，避免旧版的硬灰块）。
    line: egui::Color32,
    /// 次级内容（列表 / 引用 / 源码行）的浅一档线条。
    line_soft: egui::Color32,
    /// 品牌靛紫：标题、选中视口描边。
    accent: egui::Color32,
    accent_soft: egui::Color32,
    code_bg: egui::Color32,
    code_border: egui::Color32,
    viewport_fill: egui::Color32,
    viewport_border: egui::Color32,
    viewport_grip: egui::Color32,
}

fn minimap_palette(theme: &Theme) -> MinimapPalette {
    if theme.kind.is_dark() {
        MinimapPalette {
            card: rgba(22, 28, 47, 248),
            card_hover: rgba(28, 35, 57, 252),
            border: rgba(255, 255, 255, 24),
            border_hover: rgba(139, 147, 255, 108),
            shadow: rgba(0, 0, 0, 130),
            line: rgba(170, 180, 204, 92),
            line_soft: rgba(107, 119, 150, 82),
            accent: rgba(139, 147, 255, 226),
            accent_soft: rgba(139, 147, 255, 138),
            code_bg: rgba(13, 20, 39, 224),
            code_border: rgba(139, 147, 255, 46),
            viewport_fill: rgba(139, 147, 255, 30),
            viewport_border: rgba(165, 176, 255, 186),
            viewport_grip: rgba(165, 176, 255, 228),
        }
    } else {
        MinimapPalette {
            card: rgba(255, 255, 255, 248),
            card_hover: rgba(255, 255, 255, 255),
            border: rgba(20, 30, 60, 30),
            border_hover: rgba(99, 102, 241, 96),
            shadow: rgba(79, 70, 229, 30),
            line: rgba(100, 116, 139, 96),
            line_soft: rgba(148, 163, 184, 84),
            accent: rgba(99, 102, 241, 218),
            accent_soft: rgba(99, 102, 241, 136),
            code_bg: rgba(237, 241, 253, 236),
            code_border: rgba(99, 102, 241, 44),
            viewport_fill: rgba(99, 102, 241, 22),
            viewport_border: rgba(99, 102, 241, 162),
            viewport_grip: rgba(99, 102, 241, 222),
        }
    }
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
    vp_rect: egui::Rect,
    response: egui::Response,
    palette: MinimapPalette,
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
    let palette = minimap_palette(theme);
    let response = ui.interact(
        panel,
        ui.make_persistent_id(("editor_minimap", tab_key)),
        egui::Sense::click_and_drag(),
    );
    // 悬停时卡片提亮、描边切到淡主题紫，0.14s 平滑过渡。
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("editor_minimap_hover", tab_key)),
        response.hovered(),
        0.14,
    );

    let p = ui.painter();
    // 柔和投影：只画一层带 blur 的圆角矩形，避免硬边叠出灰圈。
    let mut shadow_shape = egui::epaint::RectShape::filled(
        panel.translate(egui::vec2(0.0, 3.0)).shrink(1.5),
        egui::CornerRadius::same(PANEL_RADIUS),
        palette.shadow,
    );
    shadow_shape.blur_width = 12.0;
    p.add(egui::Shape::Rect(shadow_shape));
    p.rect_filled(
        panel,
        egui::CornerRadius::same(PANEL_RADIUS),
        lerp_color(palette.card, palette.card_hover, hover_t),
    );
    p.rect_stroke(
        panel,
        egui::CornerRadius::same(PANEL_RADIUS),
        egui::Stroke::new(
            1.0,
            lerp_color(palette.border, palette.border_hover, hover_t),
        ),
        egui::StrokeKind::Inside,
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

    // 当前视口框几何：内容绘制完后再叠在最上层（见 `finish`），避免描边被内容线条切断。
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
    Some(MinimapFrame {
        track,
        vp_rect,
        response,
        palette,
    })
}

/// 在缩略图内容之上补画当前视口框（半透明主题紫填充 + 细描边 + 左侧小抓握条）。
fn finish(frame: &MinimapFrame, p: &egui::Painter) {
    let palette = frame.palette;
    let rect = frame.vp_rect;
    p.rect_filled(rect, egui::CornerRadius::same(6), palette.viewport_fill);
    let grip_h = (rect.height() - 10.0).clamp(6.0, 18.0);
    p.rect_filled(
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 3.2, rect.center().y),
            egui::vec2(2.0, grip_h),
        ),
        egui::CornerRadius::same(1),
        palette.viewport_grip,
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        egui::Stroke::new(1.0, palette.viewport_border),
        egui::StrokeKind::Inside,
    );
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
    let palette = frame.palette;
    let n = doc.blocks.len();
    if n > 0 && content_h > 0.5 {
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
                    paint_block(p, doc.blocks.get(idx), track, &palette, y0, y1, idx);
                }
            }
            idx = next;
        }
    }
    finish(&frame, ui.painter());
}

fn paint_block(
    p: &egui::Painter,
    block: Option<&Block>,
    track: egui::Rect,
    palette: &MinimapPalette,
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
                    egui::pos2(track.left() + 3.0, y - 0.5),
                    egui::pos2(track.right() - 3.0, y + 0.5),
                ),
                egui::CornerRadius::same(1),
                palette.line_soft,
            );
        }
        Block::Heading { level, .. } => {
            let thickness: f32 = match level {
                1 => 3.2,
                2 => 2.6,
                _ => 2.0,
            };
            let thickness = thickness.min((y1 - y0).max(1.6));
            let top = y0 + ((y1 - y0 - thickness) * 0.35).max(0.0);
            // 标题条按级别与块序号做一点长短变化，像缩小的标题文字而不是通栏蓝线。
            let base = match level {
                1 => 0.90,
                2 => 0.76,
                _ => 0.62,
            };
            let jitter = ((idx * 17 + *level as usize * 13) % 9) as f32 / 8.0;
            let w =
                ((track.width() - 4.0) * (base - 0.12 * jitter)).clamp(8.0, track.width() - 4.0);
            p.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(track.left() + 1.0, top),
                    egui::vec2(w, thickness),
                ),
                egui::CornerRadius::same(1),
                palette.accent,
            );
        }
        Block::Code { .. } | Block::CodeGroup { .. } => {
            let rect = egui::Rect::from_min_max(
                egui::pos2(track.left() + 3.0, y0 + 1.0),
                egui::pos2(track.right() - 3.0, (y1 - 1.0).max(y0 + 2.4)),
            );
            p.rect_filled(rect, egui::CornerRadius::same(3), palette.code_bg);
            p.rect_stroke(
                rect,
                egui::CornerRadius::same(3),
                egui::Stroke::new(0.8, palette.code_border),
                egui::StrokeKind::Inside,
            );
            // 左侧主题紫细条，标识代码块。
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 1.4, rect.top() + 1.8),
                    egui::pos2(
                        rect.left() + 2.6,
                        (rect.bottom() - 1.8).max(rect.top() + 2.4),
                    ),
                ),
                egui::CornerRadius::same(1),
                palette.accent_soft,
            );
            paint_text_lines(
                p,
                rect.shrink2(egui::vec2(4.0, 1.4)),
                palette,
                idx,
                3,
                0.88,
                palette.line_soft,
            );
        }
        Block::Table { .. } | Block::LiveTable { .. } => {
            let rect = egui::Rect::from_min_max(
                egui::pos2(track.left() + 2.0, y0 + 0.8),
                egui::pos2(track.right() - 2.0, (y1 - 0.8).max(y0 + 2.4)),
            );
            p.rect_filled(
                rect,
                egui::CornerRadius::same(2),
                with_alpha(palette.line, 34),
            );
            paint_text_lines(
                p,
                rect.shrink2(egui::vec2(2.0, 1.2)),
                palette,
                idx,
                3,
                0.9,
                palette.line,
            );
        }
        Block::Math { .. } => {
            let rect = egui::Rect::from_center_size(
                egui::pos2(track.center().x, (y0 + y1) * 0.5),
                egui::vec2(track.width() * 0.58, 1.8),
            );
            p.rect_filled(rect, egui::CornerRadius::same(1), palette.accent_soft);
        }
        Block::Diagram { .. } => {
            let rect = egui::Rect::from_min_max(
                egui::pos2(track.left() + 3.0, y0 + 1.0),
                egui::pos2(track.right() - 3.0, (y1 - 1.0).max(y0 + 3.0)),
            );
            p.rect_filled(
                rect,
                egui::CornerRadius::same(3),
                with_alpha(palette.accent, 28),
            );
            paint_text_lines(
                p,
                rect.shrink2(egui::vec2(3.0, 1.5)),
                palette,
                idx,
                3,
                0.82,
                palette.accent_soft,
            );
        }
        Block::FrontMatter { .. } | Block::Toc { .. } => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 3.0, y0 + 1.0),
                    egui::pos2(track.right() - 3.0, (y1 - 1.0).max(y0 + 3.0)),
                ),
                palette,
                idx,
                3,
                0.78,
                palette.line_soft,
            );
        }
        Block::Quote { level, .. } => {
            let indent = 4.0 + (*level as f32).min(2.0) * 3.0;
            // 左侧引用竖线。
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 2.0, y0 + 1.0),
                    egui::pos2(track.left() + 3.2, (y1 - 1.0).max(y0 + 2.2)),
                ),
                egui::CornerRadius::same(1),
                palette.accent_soft,
            );
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + indent, y0 + 0.8),
                    egui::pos2(track.right() - 4.0, (y1 - 0.8).max(y0 + 2.2)),
                ),
                palette,
                idx,
                3,
                0.82,
                palette.line_soft,
            );
        }
        Block::List { items, .. } => {
            // 列表块：每一项一个小圆点 + 缩进正文线，在块高度里均分。
            let n = items.len().max(1) as f32;
            let step = ((y1 - y0) / n).max(1.6);
            for j in 0..items.len().max(1) {
                let iy0 = y0 + j as f32 * step;
                let iy1 = (iy0 + step).min(y1);
                let dot_y = (iy0 + 1.8).min((iy1 - 0.6).max(iy0 + 1.0));
                p.circle_filled(
                    egui::pos2(track.left() + 3.2, dot_y),
                    0.9,
                    palette.accent_soft,
                );
                paint_text_lines(
                    p,
                    egui::Rect::from_min_max(
                        egui::pos2(track.left() + 6.0, iy0 + 0.6),
                        egui::pos2(track.right() - 2.0, (iy1 - 0.4).max(iy0 + 1.8)),
                    ),
                    palette,
                    idx,
                    3,
                    0.82,
                    palette.line_soft,
                );
            }
        }
        _ => {
            paint_text_lines(
                p,
                egui::Rect::from_min_max(
                    egui::pos2(track.left() + 1.0, y0 + 0.8),
                    egui::pos2(track.right() - 2.0, (y1 - 0.8).max(y0 + 2.2)),
                ),
                palette,
                idx,
                3,
                0.8,
                palette.line,
            );
        }
    }
}

fn paint_text_lines(
    p: &egui::Painter,
    area: egui::Rect,
    palette: &MinimapPalette,
    idx: usize,
    max_lines: usize,
    max_width_factor: f32,
    color: egui::Color32,
) {
    let _ = palette;
    let line_h = 1.15_f32;
    let gap = 1.25_f32;
    let mut y = area.top();
    let mut k = 0usize;
    while k < max_lines && y + line_h <= area.bottom() + 0.2 {
        // 用块下标与行号做确定性扰动，让缩略图线条像真实文字一样长短不齐。
        let var = ((idx * 31 + k * 17 + 5) % 23) as f32 / 22.0;
        let wf = (max_width_factor * (0.64 + 0.34 * var)).clamp(0.25, 1.0);
        let x1 = area.left() + area.width() * wf;
        p.rect_filled(
            egui::Rect::from_min_max(egui::pos2(area.left(), y), egui::pos2(x1, y + line_h)),
            egui::CornerRadius::same(1),
            color,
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
    let palette = frame.palette;
    let rows = state.source.minimap_line_count();
    if rows > 0 && content_h > 0.5 {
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
                    egui::pos2(track.left() + 1.0 + width, y + 1.15),
                ),
                egui::CornerRadius::same(1),
                palette.line,
            );
            idx += step;
        }
    }
    finish(&frame, ui.painter());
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

    #[test]
    fn palette_uses_theme_card_instead_of_sidebar_gray() {
        // 浅色为白卡、深色为蓝黑卡，不再沿用侧栏灰 panel；描边/视口用品牌靛紫。
        let light = minimap_palette(&Theme::get(crate::theme::ThemeKind::Light));
        assert!(light.card.r() >= 240 && light.card.g() >= 240 && light.card.b() >= 240);
        assert!(light.border_hover.b() > light.border_hover.r());
        assert!(light.viewport_border.b() > light.viewport_border.r());
        let dark = minimap_palette(&Theme::get(crate::theme::ThemeKind::Dark));
        assert!(dark.card.b() > dark.card.r(), "深色应为偏蓝黑卡");
        assert!(dark.border_hover.b() > dark.border_hover.r());
    }
}
