//! 编辑区悬浮滚动条：活动计时、淡出透明度、自绘滑块与光标位置标记。

use super::super::*;

/// 编辑区悬浮滚动条的宽度：0.22 cm（仓库口径 1 cm ≈ 37.8 pt）。
///
/// 参照网页里的原生悬浮滚动条：默认完全不显示、不占正文宽度，只有滚动（滚轮 /
/// 触控板滑动）时才淡入一条胶囊滑块，停止滚动后自动淡出。单纯把鼠标移进编辑区
/// 或悬停不会显形。滚动条浮在内容右缘，因此编辑区可用宽度比“常显实条”多出这 8.316 pt。
pub(in crate::editor) const SCROLLBAR_WIDTH: f32 = 0.22 * 37.8;

/// 滑块在悬浮条区域内的左右留白：只留 1pt 呼吸缝，视觉上几乎充满整条。
pub(in crate::editor) const SCROLLBAR_THUMB_INSET: f32 = 1.0;

/// 光标位置标记两端距条边缘的留白：标记与滑块同宽。
pub(in crate::editor) const SCROLLBAR_MARKER_INSET: f32 = 1.0;

/// 滑块圆角半径（加宽后仍是半圆胶囊的两端）。
pub(in crate::editor) const SCROLLBAR_THUMB_RADIUS: u8 = 3;

/// 光标位置标记的线宽（横穿滚动条的一条短横线）。
pub(in crate::editor) const SCROLLBAR_MARKER: f32 = 2.0;

/// 标记外圈光晕的线宽：比核心粗一档，让短横线在浅色/深色主题里都看得见。
pub(in crate::editor) const SCROLLBAR_MARKER_HALO: f32 = SCROLLBAR_MARKER + 2.0;

/// 滚动停止后滑块保持完全可见的时长（秒）。
pub(in crate::editor) const SCROLLBAR_HOLD_SECS: f64 = 0.75;

/// 随后淡出的时长（秒）。两者之和就是一次活动到完全隐藏的总时间。
pub(in crate::editor) const SCROLLBAR_FADE_SECS: f64 = 0.25;

/// 把编辑区这一层的滚动条样式设成悬浮条：不占正文宽度、不参与排版，
/// 且 egui 自带的滑块 / 轨道透明度全部置 0，由 [`paint_scrollbar_marks`]
/// 按“滚动时才显示”的节奏自绘主题色胶囊。
///
/// 只改这一层 `ui` 的 style，因此设置弹窗、侧栏、终端的滚动条不受影响。
pub(in crate::editor) fn apply_scrollbar_style(ui: &mut egui::Ui, theme: &Theme) {
    let s = &mut ui.spacing_mut().scroll;
    s.floating = true;
    s.floating_allocated_width = 0.0;
    s.bar_width = SCROLLBAR_WIDTH;
    s.floating_width = SCROLLBAR_WIDTH;
    s.bar_inner_margin = 0.0;
    s.bar_outer_margin = 0.0;
    s.foreground_color = false;
    // 自绘滑块盖住 egui 那张；把它的所有透明度压到 0，避免默认灰滑出来。
    s.dormant_background_opacity = 0.0;
    s.active_background_opacity = 0.0;
    s.interact_background_opacity = 0.0;
    s.dormant_handle_opacity = 0.0;
    s.active_handle_opacity = 0.0;
    s.interact_handle_opacity = 0.0;

    // egui 内部的轨道底色（opacity=0 时画不出墨，但仍设成主题底色，防止后续
    // 主题调整时又冒出近黑条）；滑块颜色字段不能改——任务列表复选框共用。
    ui.visuals_mut().extreme_bg_color = theme.bg;
}

/// 记录编辑区里最近发生的滚动，刷新悬浮滚动条的显示时间。
///
/// 只有指针在编辑区上滚轮 / 触控板滑动（或正在拖已显形的滚动条）才算数；
/// 单纯移动鼠标、悬停到右缘不会让滚动条显形，也不会因为点了工具条或侧栏滚轮
/// 把正文的滚动条叫出来。
pub(in crate::editor) fn note_scrollbar_activity(
    state: &mut EditorState,
    ctx: &egui::Context,
    rect: egui::Rect,
    now: f64,
) {
    let pointer_now = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
    let inside = pointer_now.is_some_and(|p| rect.contains(p));
    // 只认原始滚轮 / 触控板滑动事件：egui 的 `smooth_scroll_delta` 在指针不动时
    // 可能保留一点平滑余量，用它判活动会让滚动条永远不淡出。鼠标只是移动或悬停
    // 不刷新显示时间。
    let wheeled = inside
        && ctx.input(|i| {
            i.events.iter().any(|e| match e {
                egui::Event::MouseWheel { delta, .. } => *delta != egui::Vec2::ZERO,
                _ => false,
            })
        });
    // 正在按住拖条时即使指针暂时不动也保持可见；隐藏状态下点右缘不算拖条，
    // 仍按普通空白点击处理。
    let was_visible = state
        .scrollbar_active_at
        .is_some_and(|t| now - t <= SCROLLBAR_HOLD_SECS + SCROLLBAR_FADE_SECS);
    let dragging_bar = was_visible
        && ctx.input(|i| {
            i.pointer.primary_down()
                && i.pointer.interact_pos().is_some_and(|p| {
                    rect.contains(p)
                        && (p.x >= rect.right() - SCROLLBAR_WIDTH
                            || p.y >= rect.bottom() - SCROLLBAR_WIDTH)
                })
        });
    if wheeled || dragging_bar {
        state.scrollbar_active_at = Some(now);
    }
}

/// 比较本帧滚动偏移与上一帧：键盘翻页、大纲跳转、程序化 scroll_to 等不经过
/// 滚轮也会改变偏移，同样让滚动条露一下。
pub(in crate::editor) fn note_scrollbar_offset(
    state: &mut EditorState,
    offset: egui::Vec2,
    now: f64,
) {
    if let Some(prev) = state.scrollbar_seen_offset
        && (offset - prev).length_sq() > 0.25
    {
        state.scrollbar_active_at = Some(now);
    }
    state.scrollbar_seen_offset = Some(offset);
}

/// 悬浮滚动条当前透明度：活动后保持 [`SCROLLBAR_HOLD_SECS`]，再用
/// [`SCROLLBAR_FADE_SECS`] 线性淡出。淡出期间主动请求重绘，时钟不冻住。
pub(in crate::editor) fn scrollbar_opacity(
    state: &mut EditorState,
    now: f64,
    ctx: &egui::Context,
) -> f32 {
    let Some(last) = state.scrollbar_active_at else {
        return 0.0;
    };
    let elapsed = (now - last).max(0.0);
    let total = SCROLLBAR_HOLD_SECS + SCROLLBAR_FADE_SECS;
    if elapsed >= total {
        state.scrollbar_active_at = None;
        return 0.0;
    }
    if elapsed <= SCROLLBAR_HOLD_SECS {
        let wait = (SCROLLBAR_HOLD_SECS - elapsed).max(0.001);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        1.0
    } else {
        ctx.request_repaint();
        ((1.0 - (elapsed - SCROLLBAR_HOLD_SECS) / SCROLLBAR_FADE_SECS).clamp(0.0, 1.0)) as f32
    }
}

/// 滑块颜色：静止时把次要文字色向背景淡出一档，悬停清晰一点，按下再深一点；
/// 浅色/深色都由主题色推导，不会出现纯黑/纯白那种扎眼的滑块。
pub(in crate::editor) fn scrollbar_thumb_color(
    theme: &Theme,
    hovered: bool,
    active: bool,
) -> egui::Color32 {
    if active {
        theme.dim.lerp_to_gamma(theme.text, 0.28)
    } else if hovered {
        theme.dim.lerp_to_gamma(theme.bg, 0.1)
    } else {
        theme.dim.lerp_to_gamma(theme.bg, 0.45)
    }
}

/// 光标位置标记的颜色：用主题的次要文字色向正文色混一点，而不是直接用纯黑/纯白。
pub(in crate::editor) fn scrollbar_marker_color(theme: &Theme) -> egui::Color32 {
    theme.dim.lerp_to_gamma(theme.text, 0.3)
}

/// 在编辑区右缘的悬浮条区域里画滑块与光标位置标记。
///
/// 不再画常驻轨道底色和分隔线：滚动条浮在正文右缘，默认透明、不占正文宽度。
/// `opacity` 由 [`scrollbar_opacity`] 给出；为 0 时调用方根本不会进来。
pub(in crate::editor) fn paint_scrollbar_marks(
    ui: &egui::Ui,
    theme: &Theme,
    inner: egui::Rect,
    total_h: f32,
    offset_y: f32,
    caret_y: f32,
    opacity: f32,
) {
    if opacity <= 0.0 {
        return;
    }
    // 浮在视口右缘内侧：与 egui 浮动滚动条的交互区（outer_rect 右缘）对齐。
    let strip = egui::Rect::from_min_max(
        egui::pos2(inner.right() - SCROLLBAR_WIDTH, inner.top()),
        egui::pos2(inner.right(), inner.bottom()),
    );

    let from_content = |c: f32| egui::remap_clamp(c, 0.0..=total_h, strip.top()..=strip.bottom());
    let max_off = (total_h - inner.height()).max(0.0);
    let len = (from_content(offset_y + inner.height()) - from_content(offset_y))
        .max(ui.spacing().scroll.handle_min_length);
    let start = egui::remap_clamp(
        offset_y,
        0.0..=max_off,
        strip.top()..=(strip.bottom() - len),
    );
    let thumb = egui::Rect::from_min_max(
        egui::pos2(strip.left() + SCROLLBAR_THUMB_INSET, start),
        egui::pos2(strip.right() - SCROLLBAR_THUMB_INSET, start + len),
    );
    let pressed = ui.input(|i| i.pointer.any_down());
    let dragging = pressed && ui.rect_contains_pointer(strip);
    let hover = ui.rect_contains_pointer(thumb) || dragging;
    ui.painter().rect_filled(
        thumb,
        egui::CornerRadius::same(SCROLLBAR_THUMB_RADIUS),
        scrollbar_thumb_color(theme, hover, dragging).gamma_multiply(opacity),
    );

    // 标记的 y 与 egui 算滑块用的映射一致：内容 0..总高 线性映到条带 y 区间。
    // 分母取下限「一屏高」：文档不满一屏时内容坐标就等于屏幕坐标。
    let denom = total_h.max(inner.height());
    let frac = (caret_y / denom).clamp(0.0, 1.0);
    let y = inner.top() + frac * inner.height();
    // 描两遍：先粗一圈纸色光晕，再画核心。滑块压在轨道上，两者明度不同，
    // 而光标几乎总落在滑块上——单色总有一侧对比不够，光晕与核心互为深浅就两侧都看得见。
    let seg = [
        egui::pos2(strip.left() + SCROLLBAR_MARKER_INSET, y),
        egui::pos2(strip.right() - SCROLLBAR_MARKER_INSET, y),
    ];
    ui.painter().line_segment(
        seg,
        egui::Stroke::new(SCROLLBAR_MARKER_HALO, theme.bg.gamma_multiply(opacity)),
    );
    ui.painter().line_segment(
        seg,
        egui::Stroke::new(
            SCROLLBAR_MARKER,
            scrollbar_marker_color(theme).gamma_multiply(opacity),
        ),
    );
}

/// 在源码模式视口底缘的悬浮区域里画横向滑块，与竖向共用同一套主题色胶囊。
///
/// 与竖向一样只画滑块，不铺轨道底色；`opacity` 为 0 时由调用方跳过。
pub(in crate::editor) fn paint_hscrollbar_thumb(
    ui: &egui::Ui,
    theme: &Theme,
    inner: egui::Rect,
    content_w: f32,
    offset_x: f32,
    opacity: f32,
) {
    if opacity <= 0.0 {
        return;
    }
    let bar_bottom = inner.bottom().min(ui.max_rect().bottom());
    let bar_top = (bar_bottom - SCROLLBAR_WIDTH).max(inner.top());
    let strip = egui::Rect::from_min_max(
        egui::pos2(inner.left(), bar_top),
        egui::pos2(inner.right(), bar_bottom),
    );
    if strip.height() <= 1.0 || strip.width() <= 1.0 {
        return;
    }
    // 滑块长度：一屏宽 / 内容宽 × 轨道长，egui 会夹到最小长度。
    let from_content = |c: f32| egui::remap_clamp(c, 0.0..=content_w, strip.left()..=strip.right());
    let len = (from_content(offset_x + inner.width()) - from_content(offset_x))
        .max(ui.spacing().scroll.handle_min_length);
    let max_off = (content_w - inner.width()).max(0.0);
    let start = egui::remap_clamp(
        offset_x,
        0.0..=max_off,
        strip.left()..=(strip.right() - len),
    );
    // 横向条到达窗口底部时会被裁矮，上下留白按实际条高收一点，避免倒置成负高度。
    let inset = (strip.height() * 0.25).min(SCROLLBAR_THUMB_INSET);
    let thumb = egui::Rect::from_min_max(
        egui::pos2(start, strip.top() + inset),
        egui::pos2(start + len, strip.bottom() - inset),
    );
    let radius = (thumb.height() * 0.5)
        .floor()
        .clamp(1.0, SCROLLBAR_THUMB_RADIUS as f32) as u8;
    let pressed = ui.input(|i| i.pointer.any_down());
    let dragging = pressed && ui.rect_contains_pointer(strip);
    let hover = ui.rect_contains_pointer(thumb) || dragging;
    ui.painter().rect_filled(
        thumb,
        egui::CornerRadius::same(radius),
        scrollbar_thumb_color(theme, hover, dragging).gamma_multiply(opacity),
    );
}

/// 竖向悬浮条所在的区域（编辑区右缘内侧）：可见时点这里交给滚动条，
/// 不能当成「点空白把光标甩到文末」；隐藏时不存在这条带子，右缘仍是普通编辑区。
pub(in crate::editor) fn scroll_bar_zone(_ui: &egui::Ui, inner_rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(inner_rect.right() - SCROLLBAR_WIDTH, inner_rect.top()),
        inner_rect.max,
    )
}

/// 源码模式横向悬浮条所在的区域（视口底缘内侧）。
pub(in crate::editor) fn horizontal_scroll_bar_zone(inner_rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(inner_rect.left(), inner_rect.bottom() - SCROLLBAR_WIDTH),
        inner_rect.max,
    )
}
