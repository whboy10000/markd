//! 混合模式（Hybrid View）主绘制流程：活动块源码编辑，其余块渲染。

use super::body_fold;
use super::*;

/// 行号栏（gutter）的宽度：按**全文行数**分档取物理宽度，所有模式（源码 /
/// 即时渲染 / 专注 / 打字机）共用同一档位表。
///
/// | 全文行数 | 栏宽（物理 cm） |
/// | --- | --- |
/// | 1–999 | 1.4 |
/// | 1000–9999 | 1.75 |
/// | 10000–99999 | 2.1 |
/// | 100000–999999 | 2.45 |
/// | ≥ 1000000 | 2.8（按同一规律外推） |
///
/// 用 [`markd_platform::display::cm_to_pt_for_window`] 按**窗口所在显示器**的
/// 真实毫米数折算成逻辑 pt，双屏密度不同时也拿尺子量得准；不写死 pt 常量。
/// 宽度不随窗口大小、字体或模式变化，只随总行数跨档；也不参与版心居中 ——
/// 行号栏始终锚定在编辑区最左侧，正文紧接其后。
pub(super) fn gutter_width(ctx: &egui::Context, show: bool, total_lines: usize) -> f32 {
    if !show {
        return 0.0;
    }
    // 位数 → 档位：3 位以内 1.4，每多一位 +0.35（约一个数字加余量的物理宽），
    // 上限 2.8（≥7 位）。
    let digits = total_lines.max(1).checked_ilog10().unwrap_or(0) + 1;
    let cm = 1.4 + 0.35 * (digits.saturating_sub(3) as f32).min(4.0);
    markd_platform::display::cm_to_pt_for_window(ctx, cm)
}

/// 重排指纹里的行号栏档位：档位变化会改变正文可用宽度，必须让块高整篇重测。
pub(super) fn gutter_bucket(total_lines: usize) -> i32 {
    let digits = total_lines.max(1).checked_ilog10().unwrap_or(0) + 1;
    digits.saturating_sub(3) as i32
}

/// 画出编辑框；标题块在源码标记显示态下额外补上行首 `#`。
///
/// 标题的可编辑缓冲刻意不含 `#`（行内格式的偏移、复制粘贴都按纯文字算），
/// 所以这里把标记画成编辑框左侧的独立标签：光标和选区坐标仍按纯文字计算，
/// 渲染上则与「部分源码模式」一致地露出标题级别。
fn show_edit_text(
    ui: &mut egui::Ui,
    te: egui::TextEdit<'_>,
    heading_marker: Option<&(String, egui::FontId)>,
    id: egui::Id,
    theme: &Theme,
) -> egui::widgets::text_edit::TextEditOutput {
    let Some((marker, font)) = heading_marker else {
        return te.show(ui);
    };
    ui.horizontal_top(|ui| {
        // 标记与正文之间留一个紧凑的空格，接近 `# 标题` 的源码间距。
        ui.spacing_mut().item_spacing.x = 4.0;
        let resp = ui.add(
            egui::Label::new(
                egui::RichText::new(marker)
                    .font(font.clone())
                    .color(theme.dim),
            )
            .selectable(false)
            .sense(egui::Sense::click()),
        );
        // 标记本身不可编辑，但点它应该像点正文行首一样把光标放到标题开头。
        if resp.clicked() {
            let mut ts = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
            ts.store(ui.ctx(), id);
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        te.desired_width(ui.available_width().max(80.0)).show(ui)
    })
    .inner
}

/// 画行号栏的占位：填充**与正文完全相同的底色**，不画分隔线，让行号直接浮在
/// 正文背景上——VS Code 的行号栏就是这个观感（实测图里行号区与正文区背景同色、
/// 没有任何竖线）。矩形仍画出来是为了给测试一个可定位的锚点，以及保证横向
/// 滚动裁剪有明确的右缘；因为颜色与正文一致，用户看不到任何"栏"的痕迹。
///
/// 竖向范围取视口裁剪区的 top/bottom，横向起点取 `max_rect().left()`（不是
/// `clip_rect().left()`——两种 ScrollArea 的 clip 左缘不同，详见函数内注释）。
/// 这一块固定在屏幕上不随滚动移动，与行号数字（同样按 max_rect 定位）对齐。
pub(super) fn paint_gutter(ui: &egui::Ui, theme: &crate::theme::Theme, gutter_w: f32) {
    if gutter_w <= 0.0 {
        return;
    }
    // 左缘用 `max_rect().left()` 而不是 `clip_rect().left()`：源码模式的
    // ScrollArea::both() 把 clip 左缘设成面板内边距（实测 8），而混合模式的
    // ScrollArea::vertical() clip 左缘是 0（`max_rect` 两边都是 8）。用 clip
    // 会让源码模式的栏整体右移 8pt，与其余三种模式看着不一般宽/不对齐。
    let clip = ui.clip_rect();
    let left = ui.max_rect().left();
    let rect = egui::Rect::from_min_max(
        egui::pos2(left, clip.top()),
        egui::pos2(left + gutter_w, clip.bottom()),
    );
    // VS Code 样式：行号区与正文区背景同色，不画底色带、不画右缘分隔线。
    ui.painter().rect_filled(rect, 0.0, theme.bg);
}

/// 行号数字右缘相对 gutter 右缘的缩进：**物理 0.4 厘米**，所有模式共用。
/// 行号始终右对齐到这条竖线（`Align2::RIGHT_CENTER`），保证 3→4 位数切换时
/// 右缘不动、只有左缘随位数增长；按窗口所在显示器折算，物理间距跨屏一致。
pub(super) fn gutter_pad(ctx: &egui::Context) -> f32 {
    markd_platform::display::cm_to_pt_for_window(ctx, 0.4)
}

/// 源码模式行高：字号 × 配置的「源码模式行距」倍数（默认 16 × 1.4 = 22.4pt）。
/// 与设置面板口径一致：字号变大时行高同步放大，行号间距也跟着对齐。
pub(super) fn source_row_height(theme: &Theme) -> f32 {
    theme.mono * theme.line_height
}

/// 源码模式字号：与正文同字号，跟随设置里的「字体大小」（`theme.mono`）。
/// 代码与正文字号在 `lifecycle` 里都从同一个 `config.font_size` 注入，
/// 所以用户在设置里调字号时，源码模式也必须一起变——不能写死物理尺寸。
pub(super) fn source_font_size(theme: &Theme) -> f32 {
    theme.mono
}

/// 编辑区悬浮滚动条的宽度：0.22 cm（仓库口径 1 cm ≈ 37.8 pt）。
///
/// 参照网页里的原生悬浮滚动条：默认完全不显示、不占正文宽度，只有滚动（滚轮 /
/// 触控板滑动）时才淡入一条胶囊滑块，停止滚动后自动淡出。单纯把鼠标移进编辑区
/// 或悬停不会显形。滚动条浮在内容右缘，因此编辑区可用宽度比“常显实条”多出这 8.316 pt。
pub(super) const SCROLLBAR_WIDTH: f32 = 0.22 * 37.8;

/// 滑块在悬浮条区域内的左右留白：只留 1pt 呼吸缝，视觉上几乎充满整条。
pub(super) const SCROLLBAR_THUMB_INSET: f32 = 1.0;

/// 光标位置标记两端距条边缘的留白：标记与滑块同宽。
pub(super) const SCROLLBAR_MARKER_INSET: f32 = 1.0;

/// 滑块圆角半径（加宽后仍是半圆胶囊的两端）。
pub(super) const SCROLLBAR_THUMB_RADIUS: u8 = 3;

/// 光标位置标记的线宽（横穿滚动条的一条短横线）。
pub(super) const SCROLLBAR_MARKER: f32 = 2.0;

/// 标记外圈光晕的线宽：比核心粗一档，让短横线在浅色/深色主题里都看得见。
pub(super) const SCROLLBAR_MARKER_HALO: f32 = SCROLLBAR_MARKER + 2.0;

/// 滚动停止后滑块保持完全可见的时长（秒）。
pub(super) const SCROLLBAR_HOLD_SECS: f64 = 0.75;

/// 随后淡出的时长（秒）。两者之和就是一次活动到完全隐藏的总时间。
pub(super) const SCROLLBAR_FADE_SECS: f64 = 0.25;

/// 把编辑区这一层的滚动条样式设成悬浮条：不占正文宽度、不参与排版，
/// 且 egui 自带的滑块 / 轨道透明度全部置 0，由 [`paint_scrollbar_marks`]
/// 按“滚动时才显示”的节奏自绘主题色胶囊。
///
/// 只改这一层 `ui` 的 style，因此设置弹窗、侧栏、终端的滚动条不受影响。
pub(super) fn apply_scrollbar_style(ui: &mut egui::Ui, theme: &Theme) {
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
pub(super) fn note_scrollbar_activity(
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
pub(super) fn note_scrollbar_offset(state: &mut EditorState, offset: egui::Vec2, now: f64) {
    if let Some(prev) = state.scrollbar_seen_offset
        && (offset - prev).length_sq() > 0.25
    {
        state.scrollbar_active_at = Some(now);
    }
    state.scrollbar_seen_offset = Some(offset);
}

/// 悬浮滚动条当前透明度：活动后保持 [`SCROLLBAR_HOLD_SECS`]，再用
/// [`SCROLLBAR_FADE_SECS`] 线性淡出。淡出期间主动请求重绘，时钟不冻住。
pub(super) fn scrollbar_opacity(state: &mut EditorState, now: f64, ctx: &egui::Context) -> f32 {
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
pub(super) fn scrollbar_thumb_color(theme: &Theme, hovered: bool, active: bool) -> egui::Color32 {
    if active {
        theme.dim.lerp_to_gamma(theme.text, 0.28)
    } else if hovered {
        theme.dim.lerp_to_gamma(theme.bg, 0.1)
    } else {
        theme.dim.lerp_to_gamma(theme.bg, 0.45)
    }
}

/// 光标位置标记的颜色：用主题的次要文字色向正文色混一点，而不是直接用纯黑/纯白。
pub(super) fn scrollbar_marker_color(theme: &Theme) -> egui::Color32 {
    theme.dim.lerp_to_gamma(theme.text, 0.3)
}

/// 在编辑区右缘的悬浮条区域里画滑块与光标位置标记。
///
/// 不再画常驻轨道底色和分隔线：滚动条浮在正文右缘，默认透明、不占正文宽度。
/// `opacity` 由 [`scrollbar_opacity`] 给出；为 0 时调用方根本不会进来。
pub(super) fn paint_scrollbar_marks(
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
pub(super) fn paint_hscrollbar_thumb(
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
pub(super) fn scroll_bar_zone(_ui: &egui::Ui, inner_rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(inner_rect.right() - SCROLLBAR_WIDTH, inner_rect.top()),
        inner_rect.max,
    )
}

/// 源码模式横向悬浮条所在的区域（视口底缘内侧）。
pub(super) fn horizontal_scroll_bar_zone(inner_rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(inner_rect.left(), inner_rect.bottom() - SCROLLBAR_WIDTH),
        inner_rect.max,
    )
}

/// 空白点击调试：`MARKD_TRACE_BLANK=1 cargo run` 时打印判定结果。
pub(super) fn trace_blank(pos: &Option<egui::Pos2>, msg: &str) {
    if std::env::var("MARKD_TRACE_BLANK").is_ok() {
        eprintln!("[blank] pointer={pos:?} {msg}");
    }
}

/// 指针落在表格的哪个单元格（行, 列）；不在任何单元格上返回 None。
fn table_cell_at(rows: &[Vec<egui::Rect>], p: egui::Pos2) -> Option<(usize, usize)> {
    rows.iter()
        .enumerate()
        .find_map(|(ri, row)| row.iter().position(|r| r.contains(p)).map(|ci| (ri, ci)))
}

/// 选区锚点补正：按下点所在的那个字必须留在选区里。
///
/// 锚点始终由 `press_hit`（按下字符格）与当前终点 `(head_block, head_char)` 直接算出：
/// 往右拖锚取字符格左界，往左拖锚取字符格右界。旧实现只在选区「零长度」时补正一次，
/// 一旦首帧抖动让选区先有了长度就把错误锚点冻住，后续反向拖回或滑到行尾时空格/
/// 首字就会漏在选区外。有 `press_hit` 时每次重算，按下那个字任何时刻都在选区内。
fn correct_anchor(
    sel: (usize, usize, usize, usize),
    state: &EditorState,
    head_pos: (usize, usize),
    plain_len: impl Fn(usize) -> usize,
) -> usize {
    let (a, ac, ..) = sel;
    match state.press_hit {
        Some(h) if h.block == a => h.anchor_for(head_pos.0, head_pos.1, plain_len(a)),
        _ => ac,
    }
}

#[allow(clippy::too_many_arguments, deprecated)]
pub fn show_editor(
    ui: &mut egui::Ui,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    ctx: &egui::Context,
    images: &mut ImageCache,
    base_dir: Option<&Path>,
    outline: &[OutlineItem],
    source_mode: bool,
    focus_mode: bool,
    typewriter: bool,
    // 是否显示行号（配置里的 show_line_numbers）。
    show_line_numbers: bool,
    // 标签唯一编号：拼进 TextEdit 的 Id，光标/选中状态才不会被别的标签复用。
    tab_key: u64,
    actions: &mut Vec<Action>,
) -> EditorEvent {
    // ---------------- 源码模式：整篇文档一个多行编辑器 ----------------
    if source_mode {
        // 源码模式的行号栏底色带恒定显示；传入的开关只控制栏里是否写数字
        // （默认关闭）。混合模式则整条栏随开关显隐，两种模式此处语义不同。
        return show_source_mode(ui, doc, state, theme, ctx, show_line_numbers, tab_key);
    }

    // 编辑区空白处也要能落光标。先登记一个底层热区作为兜底；真正判定用
    // 本帧指针位置 + 块矩形（见 ScrollArea 之后）——不依赖哪个控件抢到这次
    // 点击，所以即使 ScrollArea/滚动条吃掉了事件，空白点击也不会丢。
    let bg = ui.interact(
        ui.max_rect(),
        Id::unique(("editor_blank", tab_key)),
        Sense::click(),
    );

    // 表格快捷工具条开关注入渲染层，渲染态与编辑态共用同一口径。
    render::set_table_bar_visible(ctx, !state.table_bar_hidden);
    let active = state.active.min(doc.blocks.len().saturating_sub(1));
    state.active = active;
    // 表格单元格 Tab / Enter 导航：在 TextEdit 处理按键之前消费掉，
    // 否则多行 TextEdit 会把 Tab 当缩进插入、把 Enter 当换行插入。
    let table_active = matches!(doc.blocks.get(active), Some(crate::ast::Block::Table { .. }));
    if table_active && !state.table_tab_nav_off && state.table_keyboard_focus {
        let shift_tab = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::Tab));
        let tab_plain = if shift_tab {
            false
        } else {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab))
        };
        let enter_key = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        if shift_tab || tab_plain || enter_key {
            let (nrows, ncols) = match doc.blocks.get(active) {
                Some(crate::ast::Block::Table { head, rows, .. }) => (
                    rows.len() + 1,
                    head.len()
                        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                        .max(1),
                ),
                _ => (0, 0),
            };
            if let Some((_, r, c, _)) = state.table_cell.filter(|(b, _, _, _)| *b == active)
                && nrows > 0
                && ncols > 0
            {
                let r = r.min(nrows - 1);
                let c = c.min(ncols - 1);
                if enter_key && !shift_tab && !tab_plain {
                    if r + 1 < nrows {
                        state.table_focus = Some((r + 1, c));
                        state.table_cell = Some((active, r + 1, c, 0));
                        state.table_focus_caret = None;
                        state.table_focus_select_all = true;
                        state.table_caret_end = true;
                    } else {
                        state.table_focus = None;
                        state.table_cell = None;
                        state.table_keyboard_focus = false;
                        if let Some(fid) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(fid));
                        }
                    }
                } else {
                    let idx_lin = r * ncols + c;
                    let last = nrows * ncols - 1;
                    let next = if shift_tab {
                        idx_lin.saturating_sub(1)
                    } else {
                        (idx_lin + 1).min(last)
                    };
                    let (nr, nc) = (next / ncols, next % ncols);
                    state.table_focus = Some((nr, nc));
                    state.table_cell = Some((active, nr, nc, 0));
                    state.table_focus_caret = None;
                    state.table_focus_select_all = true;
                    state.table_caret_end = true;
                }
            }
        }
    } else if !table_active {
        state.table_keyboard_focus = false;
    }
    // 即时渲染模式没有「整篇一个 TextEdit」：不拦截的话 Cmd/Ctrl+A 只会选中活动块的
    // 缓冲区，空块与其余段落毫无反应。这里统一把全选落到跨块选区，覆盖整篇文档
    // （包括空白行 Block::Blank），用户能看到确实全选了，复制/剪切/删除也走同一套逻辑。
    let editor_id = Id::unique(("block_edit", tab_key, active));
    let editor_focused = ctx.memory(|m| m.focused() == Some(editor_id));
    // 有悬浮窗/菜单/弹窗盖在编辑区上方时，Ctrl+A 属于那个窗口（架构图画布、
    // 输入框等都有自己的全选），不能抢它的按键。
    let has_upper_layer = ctx.memory(|m| {
        m.areas().visible_layer_ids().iter().any(|l| {
            matches!(
                l.order,
                egui::Order::Middle | egui::Order::Foreground | egui::Order::Debug
            )
        })
    });
    // 只在「确实要把这次 Ctrl+A 用于正文全选」时才消费按键事件；条件不满足时
    // 要留给上层窗口（架构图画布、输入框等）自己处理。
    let select_all_key =
        if editor_focused && !has_upper_layer && !state.read_only && !doc.blocks.is_empty() {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, Key::A)
                    || i.consume_key(egui::Modifiers::CTRL, Key::A)
            })
        } else {
            false
        };
    if select_all_key {
        let last = doc.blocks.len() - 1;
        let last_len = doc.blocks[last].plain().chars().count();
        state.cross_sel = Some((0, 0, last, last_len));
        state.table_sel = None;
        state.sel = None;
        state.last_sel = None;
        state.caret_req = None;
        state.focus_req = None;
        // 清掉活动块 TextEdit 里残留的原生选区（否则它仍会按旧光标范围自己画一遍），
        // 并把焦点交出去，后续输入由跨块选区统一处理（与拖选建立选区时一致）。
        let mut ts = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
        ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(0),
        )));
        ts.store(ctx, editor_id);
        if let Some(fid) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(fid));
        }
        ctx.request_repaint();
    }
    let active_multiline = doc
        .blocks
        .get(active)
        .map(|b| b.is_multiline())
        .unwrap_or(false);

    // 拖选进行中冻结「标记露出」：光标一进 `**`/反引号内部，成对标记从 0.1px
    // 变成正常字号，本行文字当场变宽、后面的字整体位移，指针下的字符映射跟着
    // 漂 1–2 个字符，表现为「段落里有行内代码时只选中半截」。静态编辑（点击、
    // 打字）仍按光标露出标记，行为不变。
    let drag_in_progress =
        ctx.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging());

    // Front Matter 活动块是元数据卡片（不进入 TextEdit 编辑），结构性的
    // 回车/退格不能拿它当普通文本块去拆块或并块，编辑走元数据弹窗。
    let active_is_yfm = matches!(
        doc.blocks.get(active),
        Some(crate::ast::Block::FrontMatter { .. })
    );
    let key_state = ctx.input(|i| {
        (
            i.key_pressed(Key::Enter)
                && !i.modifiers.command
                && !i.modifiers.ctrl
                && !active_is_yfm,
            i.key_pressed(Key::Backspace) && !active_is_yfm,
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::Tab),
            i.modifiers.shift,
        )
    });
    let (enter, backspace, up, down, tab, shift) = key_state;

    // 松开鼠标即清掉按下锚点：只在一次拖拽期间有效。
    if !ctx.input(|i| i.pointer.primary_down()) {
        state.press_hit = None;
        state.table_drag_from = None;
    }
    // 跨块选区与表格单元格选区互斥：一旦有跨块选区（含从表格拖出去得到的整块选区），
    // 单元格选区就让位，避免两套高亮同时亮着、复制口径不一致。
    if state.cross_sel.is_some() {
        state.table_sel = None;
    }
    // 新按下（非 Shift、且按在编辑区内）时清掉上一次残留的跨块选区。否则若这次
    // 按下的命中判定失败（点在标记区/块间空档/布局切换中），锚点没被重新锁定，
    // 兜底逻辑会沿用旧 cross_sel 的起点，把新选区锚到上一次拖拽/点击的块——
    // 表现为「间歇性选不中、选区跑到别处」。Shift+点击要扩选、工具条/视口外的
    // 点击不能动正文选区，故排除。
    let press_in_editor = ctx
        .input(|i| i.pointer.press_origin())
        .is_some_and(|p| ui.clip_rect().contains(p));
    if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && !shift
        && press_in_editor
    {
        state.cross_sel = None;
        // 表格单元格选区同理：在格子里重新按下就清掉上一轮，拖动会重新建立。
        state.table_sel = None;
    }
    // 渲染层才有表格每格的矩形，本帧的单元格选区挂到 ctx，由它给选中的格子叠底色
    // （块循环之前写入，同帧生效）。
    ctx.memory_mut(|m| match state.table_sel {
        Some(sel) => {
            m.data.insert_temp(render::table_sel_id(), sel);
        }
        None => {
            m.data.remove_temp::<TableSel>(render::table_sel_id());
        }
    });
    let typed_pair: Option<String> = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) => pair_close(t).map(|s| s.to_string()),
            _ => None,
        })
    });

    // 只维护「活动块」的可编辑缓冲；其它块直接借用 doc.blocks。
    // 之前每帧把所有块的源码 clone 一遍，10 万字时要分配上千个 String。
    // 代码组特殊处理：编辑的是「当前标签的代码」，外层/内层围栏都不进缓冲。
    let edit_kind = match doc.blocks.get(active) {
        Some(Block::CodeGroup { items, .. }) => EditKind::CodeGroup {
            items: items.clone(),
            tab: state.group_tab(active).min(items.len().saturating_sub(1)),
        },
        Some(b) => EditKind::of(b),
        None => EditKind::Source,
    };
    let mut active_buf = match &edit_kind {
        EditKind::CodeGroup { items, tab } => {
            items.get(*tab).map(|i| i.code.clone()).unwrap_or_default()
        }
        _ => doc
            .blocks
            .get(active)
            .map(block_editable_text)
            .unwrap_or_default(),
    };
    // 空块行首退格要并回上一块：这个判断必须基于「按键之前」的缓冲区，
    // 否则删掉最后一个字符的那一帧就会被误判成空块。
    let buf_was_empty = active_buf.is_empty();
    // 按键前的完整缓冲快照：TextEdit 会原地改写 active_buf，「末尾空行再按回车
    // 退出代码块」需要比对「本帧的改动是否恰好是在末尾追加了一个换行」，
    // 以排除同帧既打字又回车的误判。
    let pre_buf = active_buf.clone();
    let buf_ended_nl = pre_buf.ends_with('\n');

    // 内容提示下拉插入的是引用式 Div，编辑缓冲是带 `> ` 前缀的完整源码。
    // 若让 TextEdit 直接插裸 `\n`，新行就不属于引用块：下一帧解析会把提示框
    // 截断、多出一个框外块，用户看到的就是「回车没换行 / 字写到框外」。
    // 这里把回车换成 `\n> `，并消费原生按键，免得 TextEdit 再插一次换行。
    let mut changed = false;
    if enter
        && matches!(
            doc.blocks.get(active),
            Some(Block::Div { tag, .. }) if crate::ast::callout_kind(tag).is_some()
        )
    {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let len = active_buf.chars().count();
        let pos = state.last_cursor.min(len);
        let (start, end) = state.sel.unwrap_or((pos, pos));
        let (start, end) = (start.min(len), end.min(len).max(start.min(len)));
        let chars: Vec<char> = active_buf.chars().collect();
        let left: String = chars[..start].iter().collect();
        let right: String = chars[end..].iter().collect();
        active_buf = format!("{left}\n> {right}");
        let caret = start + "\n> ".chars().count();
        let id = Id::unique(("block_edit", tab_key, active));
        let mut ts = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(caret),
        )));
        ts.store(ctx, id);
        state.last_cursor = caret;
        state.sel = None;
        changed = true;
    }

    let mut new_active: Option<usize> = None;
    let mut active_rect: Option<egui::Rect> = None;
    // 兜底用已保存的光标位置，不能用行尾：点工具条/选项卡会让 TextEdit 失焦，
    // 那一帧拿不到 cursor_range，若按行尾兜底就会把真实光标改写到段尾。
    let mut cursor_idx = state.last_cursor.min(active_buf.chars().count());
    let mut selection: Option<(usize, usize)> = None;
    let mut pair_insert: Option<(usize, String)> = None;
    let mut table_edit_src: Option<String> = None;
    // 代码块编辑态里更换语言时置位，帧末统一处理
    let mut lang_change: Option<String> = None;
    // 代码组编辑态：切标签 / 改当前标签语言，帧末统一处理
    // （切标签前要先把当前标签的代码写回，否则会丢字）。
    let mut group_tab_switch: Option<usize> = None;
    let mut group_lang_change: Option<String> = None;
    // 代码组增删标签（编辑态，帧末写回当前标签代码后再改标签列表）。
    let mut group_add_tab = false;
    let mut group_remove_tab = false;
    // 本帧每个块实际占用的矩形：(块下标, 矩形)。空白点击靠它区分「点在块上」和「点在留白」。
    let mut block_rects: Vec<(usize, egui::Rect)> = Vec::new();
    // 引用块左侧竖线的矩形：编辑态与渲染态返回的 resp.rect 基准不同
    // （编辑态是整个横向区域、渲染态只是文字），在这里统一换算成竖线本身，
    // 帧末用它把相邻引用块的竖线补接起来。
    let mut quote_bars: Vec<(usize, egui::Rect)> = Vec::new();
    // 列表项编辑态按下 Tab / Shift+Tab：记下方向，帧末统一调整缩进层级。
    let mut list_tab: Option<bool> = None;

    // 滚动条样式只改编辑区这一层：设置弹窗、侧栏、终端仍用 egui 的浮动细条。
    // 编辑区自己的悬浮条默认隐藏、不占正文宽度；滚动或鼠标在编辑区移动时才显形。
    apply_scrollbar_style(ui, theme);
    let now = ctx.input(|i| i.time);
    note_scrollbar_activity(state, ctx, ui.max_rect(), now);
    // 可见时才把 egui 的滚动条交互打开（自绘淡入淡出，egui 那张透明度全 0）。
    // 悬浮条 `floating_allocated_width = 0`，显隐不会改变正文宽度，也不会触发表格重排。
    let bar_interactive = scrollbar_opacity(state, now, ctx) > 0.0;

    let mut editor_scroll = egui::ScrollArea::vertical()
        .id_salt("editor_scroll")
        .auto_shrink([false, false])
        .scroll_bar_visibility(if bar_interactive {
            egui::scroll_area::ScrollBarVisibility::AlwaysVisible
        } else {
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        });
    // 用户滚轮 / 触控板介入时立刻交还控制权：正在跑的回顶 / 到底动画取消。
    // 只看「本帧有没有新的滚轮事件」，不看 smooth_scroll_delta：刚滚完就点按钮时上一轮
    // 滚轮留下的平滑惯性还在衰减，那不是用户又在滚，不能把刚启动的动画打掉。
    if state.scroll_anim.is_some() {
        let wheel_event = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
        });
        if wheel_event {
            state.scroll_anim = None;
        }
    }
    if state.scroll_to_top_req {
        state.scroll_to_top_req = false;
        state.start_scroll_anim(now, 0.0);
        if state.scroll_anim.is_some() {
            state.reset_scroll_area(ui, ctx, "editor_scroll");
        }
    }
    if state.scroll_to_bottom_req {
        state.scroll_to_bottom_req = false;
        let to = (state.scroll_content_h - state.scroll_viewport_h).max(0.0);
        state.start_scroll_anim(now, to);
        if state.scroll_anim.is_some() {
            state.reset_scroll_area(ui, ctx, "editor_scroll");
        }
    }
    let anim_y = state.scroll_anim_offset(now);
    if let Some(y) = anim_y {
        editor_scroll = editor_scroll.vertical_scroll_offset(y);
        // 清零残留的滚轮平滑分量：ScrollArea 读到非零 delta 会重启自己的滚动动画，
        // 和这里逐帧施加的偏移打架。
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        ctx.request_repaint();
    }
    let scroll_out = editor_scroll
        // `show_viewport` 而不是 `show`：回调里能拿到「内容坐标系中的视口矩形」，
        // 于是可以只排版看得见的那几十块。帧成本原先与块数成正比
        // （实测每块约 23µs：1000 万字 24 万块 → 静置一帧 5.7s、首帧 13.9s），
        // 裁剪后只与视口内块数有关。
        .show_viewport(ui, |ui, view| {
            // ---------------- 排版表：本帧到底要排哪几块 ----------------
            let n = doc.blocks.len();
            // 模型的块级变更先落到表上：只作废受影响的区间，其余块高继续复用。
            let layout_changes = doc.take_changes();
            if !layout_changes.is_empty() {
                state.body_fold.invalidate_structure();
            }
            state.layout.apply(&layout_changes);
            state.layout.sync(n);
            // 正文宽度随窗口浮动，固定占可用宽度的约 90%；不设死宽度，
            // 所有块都按这个宽度换行，窄窗口下也不会把长段落横向裁掉。
            // 行号栏固定锚定在编辑区最左侧（宽度按全文行数分档折算，与源码模式共用），
            // 不参与版心居中，因此全窗口 / 部分窗口、源码 / 即时渲染 / 专注 /
            // 打字机模式下栏宽都按同一张档位表取值。
            let outer_w = ui.available_width();
            let page_w = (outer_w * 0.9).max(200.0);
            // 栏宽按**全文行数**分档（源码 / 即时渲染 / 专注 / 打字机共用同一张表），
            // 数值由 stats() 沿块求和得到，O(块数) 且不复制全文。
            let total_lines = doc.stats().lines;
            let gutter_w = gutter_width(ctx, show_line_numbers, total_lines);
            // 行号数字右缘距栏右边框固定物理 0.5 cm，右对齐到这条竖线。
            let gutter_pad = gutter_pad(ctx);
            // 与 paint_gutter 同一锚点（max_rect.left）：ScrollArea::vertical 的
            // clip.left 是 0，而 both 的是 8，统一用 max.left 才能让四种模式的
            // 行号数字与栏右缘都对齐。
            let viewport_left = ui.max_rect().left();
            // 版心宽度、正文字号、专注模式、行号栏档位都会改变块高：任一变了就整篇重测。
            // 第 4 项同时编码行号开关与宽度档位：关闭=0、开启=档位+1。开关切换
            // 或行数跨 999/9999/… 都会改变正文可用宽度，必须用新指纹触发重排，
            // 否则沿用旧块高会让行号与正文错位。
            state.layout.rebase([
                page_w as i32,
                theme.body as i32,
                focus_mode as i32,
                if show_line_numbers {
                    gutter_bucket(total_lines) + 1
                } else {
                    0
                },
            ]);
            if show_line_numbers && state.layout.lines_missing() > 0 {
                // 行数只在「表里还缺」时扫源码：打开文档扫一次，之后只补新增/改动块。
                state.layout.fill_lines(&doc.blocks);
            }
            // 内容原点（绝对坐标）：未滚动时等于视口上缘，向下滚动后会往上移出视口。
            // `view.min.y` 是内容坐标系里的滚动量，两者相加才是屏幕上的实际位置。
            let content_top = ui.max_rect().top();
            let fold_titles_only = state.body_fold.titles_only;
            let fold_animating = state.body_fold.pre_layout_sync_active(&doc.blocks, &mut state.layout, now);
            if fold_animating {
                ctx.request_repaint();
            }
            let fold_non_h_overrides = fold_titles_only || fold_animating;
            // 内容总高必须按整篇给，否则滚动条长度与可滚范围会缩水成一屏。
            let mut total_h = state.layout.total_height();
            ui.set_height(total_h);
            let range = state.layout.visible_range(view.min.y, view.height());
            let mut order: Vec<usize> = if n == 0 {
                Vec::new()
            } else {
                (range.start..range.end).collect()
            };
            // 活动块即使被滚出视口也要排版：它的 TextEdit 是本帧唯一的键盘入口，
            // 少排一帧就等于吞掉一个按键。折叠正文总览态下活动块不建 TextEdit，无需强塞。
            if n > 0 && !fold_titles_only && active < n && (active < range.start || active >= range.end) {
                order.push(active);
                order.sort_unstable();
            }
            // 把可见非标题块的覆盖高度更新到本帧动画进度，再取块顶坐标与推进高度快照。
            state.body_fold.sync_visible_overrides(&order, &doc.blocks, &mut state.layout, now);
            total_h = state.layout.total_height();
            ui.set_height(total_h);
            // 顶边 / 估算高度 / 起始行号都在排版借用语义之外先取好，
            // 循环体内就不再碰 `state.layout`（体内要改 state 的其它字段）。
            // 行号（Document::source 以 \n 连接各块）：画在编辑区左侧固定行号栏里。
            let mut anchors: Vec<f32> = Vec::with_capacity(order.len());
            let mut ests: Vec<f32> = Vec::with_capacity(order.len());
            let mut line_nos: Vec<u32> = Vec::with_capacity(order.len());
            for &idx in order.iter() {
                anchors.push(content_top + state.layout.top(idx));
                ests.push(state.layout.height_of(idx));
                line_nos.push(state.layout.lines_before(idx) + 1);
            }
            // 快开文档的块共享原文、行内树为空：只给本帧真正可见的块补行内树，
            // 代价与视口大小有关，与全文块数无关。
            for &idx in order.iter() {
                doc.ensure_inline(idx);
            }
            let blocks = &doc.blocks;
            // 空行标记追踪「最新空行」而不是光标所在行：块被删光/下标失效时
            // 清理；首次进入空白文档时把初始空段落登记为最新空行。
            if state.blank_marker.is_some_and(|m| m >= blocks.len()) {
                state.blank_marker = None;
            }
            if state.blank_marker.is_none()
                && blocks.get(active).is_some_and(|b| {
                    matches!(b, Block::Blank { .. } | Block::Paragraph { .. })
                        && b.plain().trim().is_empty()
                })
            {
                state.blank_marker = Some(active);
            }
            // 行号栏底色 + 右缘分隔线：画在滚动视口的裁剪区里，固定在屏幕上，
            // 不随正文滚动移动，和逐块绘制的行号数字（按 viewport_left 定位）对齐。
            if show_line_numbers {
                paint_gutter(ui, theme, gutter_w);
            }
            ui.horizontal_top(|ui| {
                // 即时渲染模式（非专注 / 打字机）下，不管行号开没开，正文左缘都
                // 固定落在距编辑区左边框约 1.4cm 的位置：显示行号时由行号栏宽度
                // 自然给出；关闭行号时不能再按 `(outer_w - page_w) / 2` 把整块
                // 版心居中（5% 窗口宽在 1300pt 窗口下约 65pt，比 1.4cm 宽一截，
                // 且改行号栏宽度对它完全无效）。专注 / 打字机模式保留版心居中。
                let pad = if show_line_numbers {
                    0.0
                } else if focus_mode || typewriter {
                    ((outer_w - page_w) / 2.0).max(0.0)
                } else {
                    markd_platform::display::cm_to_pt_for_window(ctx, 1.4)
                };
                // `add_space` 会直接推进横向游标，后面的 `ui.vertical` 不再补
                // item_spacing；不能再手动扣 spacing，否则正文起点会比行号栏右缘
                // 左移 7pt，既压进行号栏，又让「距左边框 1.4cm」偏小。
                ui.add_space(pad + gutter_w);
                let body_w = (page_w - gutter_w)
                    .min(outer_w - pad - gutter_w)
                    .max(80.0);
                ui.vertical(|ui| {
                    ui.set_width(body_w);
                    // 拖选时把越界指针钳进视口（与 render.rs 的 text_response 一致）：
                    // 鼠标甩到可视区域外时，越界点可能落在块间空档，钳到边缘才能
                    // 持续命中块、让选区跟着自动滚动一直延伸。但按下的点必须在
                    // 视口内，否则点工具条会被钳成「点了最上面的代码块」。
                    let raw_pos = ctx.input(|i| i.pointer.interact_pos());
                    let clip = ui.clip_rect();
                    let in_viewport = raw_pos.is_some_and(|p| clip.contains(p));
                    // 这次按下是否发生在编辑区里：按在工具条 / 菜单上时，
                    // 指针即使被钳进视口也不能延伸正文选区，否则点一次按钮
                    // 就会把选区终点改成工具条正下方那一行，看起来「选区突然变大」。
                    let press_in_editor = ctx
                        .input(|i| i.pointer.press_origin())
                        .is_some_and(|p| clip.contains(p));
                    let drag_pos = raw_pos.map(|p| {
                        if in_viewport {
                            p
                        } else {
                            egui::Pos2::new(p.x, p.y.clamp(clip.top() + 1.0, clip.bottom() - 1.0))
                        }
                    });
                    // 行号统一画在编辑区左侧固定列里，正文左缘不可用 resp.rect.left()
                    // 推：列表/任务项的 resp 是去掉行首缩进与标记（复选框/圆点/编号）
                    // 后的内容 Label，按它会算出落在正文里的 x，行号就叠进任务列表了。
                    // 列左缘与列宽由外层 horizontal/vertical 定好；块与块之间不再靠
                    // 流式推进，而是各自按绝对矩形排版，这样才允许中间「跳」一块。
                    let col_x = ui.cursor().min.x;
                    let col_w = ui.available_width();
                    let mut y = 0.0f32;
                    let mut measured: Vec<(usize, f32)> = Vec::with_capacity(order.len());
                    for (k, &idx) in order.iter().enumerate() {
                        // 连续的块接着上一块排版后的位置往下走，与整篇流式排版逐像素一致；
                        // 只有「视口外的活动块」那一处会跳，跳回高度表里它自己的顶边。
                        if k == 0 || idx != order[k - 1] + 1 {
                            y = anchors[k];
                        }
                        let band = egui::Rect::from_min_max(
                            egui::pos2(col_x, y),
                            egui::pos2(col_x + col_w, y + ests[k].max(1.0)),
                        );
                        // 「折叠正文」总览态或全局过渡中：非标题块按当前开合度推进。
                        // 完全折叠（p≈0）直接跳过绘制与命中；动画途中裁剪到当前高度并渐显。
                        if fold_non_h_overrides && !body_fold::is_heading(&blocks[idx]) {
                            let p = state.body_fold.progress(idx, now);
                            if p <= 0.08 {
                                // 尾段不足 8% 的几像素直接收起，避免产生亚像素裁剪带。
                                state.layout.set_fold_override(idx, Some(0.0));
                                y += 0.0;
                                continue;
                            }
                            if p < 0.999 {
                                let full_h = state.layout.natural_height(idx).max(12.0);
                                let h = (full_h * p).max(4.0);
                                state.layout.set_fold_override(idx, Some(h));
                                let lift = -8.0 * (1.0 - p);
                                let inner_band = egui::Rect::from_min_max(
                                    egui::pos2(band.left(), band.top() + lift),
                                    egui::pos2(band.right(), band.top() + lift + full_h),
                                );
                                let clip_rect = egui::Rect::from_min_max(
                                    egui::pos2(col_x - 6.0, band.top()),
                                    egui::pos2(col_x + col_w + 6.0, band.top() + h),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new().max_rect(inner_band),
                                    |ui| {
                                        ui.set_clip_rect(clip_rect.intersect(ui.clip_rect()));
                                        ui.set_opacity(p.clamp(0.0, 1.0));
                                        let mut env = RenderEnv {
                                            theme,
                                            ctx,
                                            images,
                                            base_dir,
                                            outline,
                                            actions,
                                            max_width: page_w,
                                            cross_sel: None,
                                            folded: &state.folded,
                                            group_tab: state.group_tab(idx),
                                            code_wrap: state.code_wrap,
                                        };
                                        render::render_block(
                                            ui,
                                            idx,
                                            &blocks[idx],
                                            &mut env,
                                            focus_mode,
                                        );
                                    },
                                );
                                y += h;
                                continue;
                            }
                        }
                        // 子 Ui 的裁剪矩形继承父级（视口），所以估算矩形比内容矮
                        // 也不会把这一块裁掉，只是下一帧会用实测值修正。
                        let adv = ui
                            .scope_builder(egui::UiBuilder::new().max_rect(band), |ui| {
                            let block = &blocks[idx];
                        let compact = matches!(block, Block::ListItem { .. } | Block::Blank { .. });
                        // 连续引用行之间只留最小间距，左侧竖线才能连成一条。
                        // 引用里的代码块同样算作引用行，竖线保持连续。
                        let quote_run = quote_level_of(block).is_some()
                            && blocks
                                .get(idx + 1)
                                .is_some_and(|b| quote_level_of(b).is_some());
                        let is_active = idx == active;
                        // 活动块始终保持编辑态（TextEdit），哪怕正在跨块拖选：
                        // 一旦切回渲染态，块高/间距会变化，下方内容整体位移，
                        // 指针会突然落到块间空档里，选区就此断掉（用户反馈的
                        // 「从标题拖到段落，有时候只选中一部分」）。
                        // 活动块自己的选区高亮由下面统一补画（selection_shapes）。
                        let editing = is_active
                            && !state.read_only
                            && !fold_titles_only
                            && !matches!(block, Block::FrontMatter { .. });

                        // 代码块/图表/表格/图片等不经过 text_response，没有自己的文字
                        // 选区高亮。它们多半画在不透明面板里（panel_frame 自带底色），
                        // 垫在下面的蓝底会被面板底色盖住，所以改为在块内容之上叠加
                        // 一层半透明选区色——文字依然清晰，又能看出这块被选中了。
                        // 活动块也照常叠加，拖选扫过它时同样有反馈。
                        // 代码块（展开态）除外：它有逐行的精确高亮（render::code_panel），
                        // 整块叠色会变成「选一行亮一块」。折叠态没有文字可画，仍用整块底色。
                        let sel_overlay = (!text_selection_block(block)
                            && !(line_selectable_block(block) && !state.folded.contains(&idx))
                            && atomic_block_selected(state.cross_sel, idx))
                        .then(|| render::selection_overlay(theme));

                        // 活动块（TextEdit）的跨块选区底色：先占绘制槽，排版完成后
                        // 回填，保证底色垫在文字下层（选区色是不透明的）。
                        let active_sel_slot =
                            editing.then(|| ui.painter().add(egui::Shape::Noop));

                        // 「折叠正文」标题卡片：底色在文字之前铺，圆角 9、主题强调色浅底 + 细描边。
                        let fold_h_card: Option<(egui::Rect, bool)> =
                            if fold_titles_only && body_fold::is_heading(block) {
                                let card = body_fold::fold_card_rect(band);
                                let open_view = state.body_fold.is_section_open_view(idx);
                                let hovered = card.intersects(ui.clip_rect())
                                    && ctx
                                        .input(|i| i.pointer.hover_pos())
                                        .is_some_and(|pt| card.contains(pt));
                                body_fold::paint_fold_card_bg(
                                    ui.painter(),
                                    card,
                                    theme,
                                    open_view,
                                    hovered,
                                );
                                Some((card, open_view))
                            } else {
                                None
                            };

                        // 本块这一帧是否已经按「精确位置」上报过拖选（代码块代码区、
                        // 表格单元格）。报了就不再走下面的「整块」端点兜底，
                        // 否则精确端点会被块尾覆盖，表现成「一拖就选中整块」。
                        let action_start = actions.len();
                        let resp = if editing && matches!(block, Block::Table { .. }) {
                            // 表格：像 Typora 一样直接在表格单元格里编辑，不看管道源码。
                            if let Block::Table {
                                head, rows, align, ..
                            } = block
                            {
                                let need =
                                    !matches!(&state.table_draft, Some((i, _, _)) if *i == idx);
                                if need {
                                    let mut grid: Vec<Vec<String>> = Vec::new();
                                    // 单元格草稿用真实换行：inline_cell_source 先按渲染口径
                                    // 取出 `<br>`，再转成 `\n` 让编辑态的 TextEdit 真的断行；
                                    // 写回时由 table_source 转回 `<br>`，源码口径不变。
                                    grid.push(
                                        head
                                            .iter()
                                            .map(|c| {
                                                cell_source_to_draft(
                                                    &crate::ast::inline_cell_source(c),
                                                )
                                            })
                                            .collect(),
                                    );
                                    for r in rows.iter() {
                                        grid.push(
                                            r.iter()
                                                .map(|c| {
                                                    cell_source_to_draft(
                                                        &crate::ast::inline_cell_source(c),
                                                    )
                                                })
                                                .collect(),
                                        );
                                    }
                                    state.table_draft = Some((idx, grid, align.clone()));
                                    // 首次进入编辑：默认聚焦第一个单元格。若渲染态刚
                                    // 报上来 TableCellClick，app 已把 table_focus 设为
                                    // 点击的格子，这里不要覆盖它。
                                    if state.table_focus.is_none() {
                                        state.table_focus = Some((0, 0));
                                    }
                                }
                            }
                            let mut edited = false;
                            let pal = render::table_palette(theme);
                            let frame = egui::Frame::new()
                                .fill(pal.paper)
                                .corner_radius(16.0)
                                .inner_margin(egui::Margin::ZERO);
                            // 光标所在单元格要在借用 draft 前读出（Copy 类型），
                            // 否则 state 同时被可变借用 + 读取会编译失败
                            let focus = state.table_focus;
                            // 结构操作在草稿里改的是 grid，这里只记下操作；聚焦请求要等
                            // draft 的可变借用结束后再写进 state，否则借用冲突。
                            let mut op_done: Option<TableOp> = None;
                            let mut any_cell_focus = false;
                            let inner = frame.show(ui, |ui| {
                                let mut deleted = false;
                                if let Some((_, grid, aligns)) = state.table_draft.as_mut() {
                                    ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 0.0);
                                    let cols = grid
                                        .iter()
                                        .map(|r| r.len())
                                        .max()
                                        .unwrap_or(1)
                                        .max(1);
                                    let cursor_cell = state
                                        .table_cell
                                        .filter(|(b, _, _, _)| *b == idx)
                                        .map(|(_, r, c, _)| (r, c));
                                    let cell_key = Id::unique(("table_cell_ref", idx));
                                    let active_cell = focus
                                        .or(cursor_cell)
                                        .or_else(|| {
                                            ui.ctx().memory(|m| {
                                                m.data.get_temp::<(usize, usize)>(cell_key)
                                            })
                                        })
                                        .map(|(r, c)| {
                                            (r.min(grid.len().saturating_sub(1)), c.min(cols - 1))
                                        });
                                    // ---------------- 快捷工具条 ----------------
                                    if !state.table_bar_hidden {
                                        let out = render::table_bar(
                                            ui,
                                            theme,
                                            render::TableBarParams {
                                                idx,
                                                rows: grid.len(),
                                                cols,
                                                active: active_cell,
                                                aligns,
                                                show_bar: true,
                                            },
                                        );
                                        if let Some(op) = out.op {
                                            match op {
                                                TableOp::Delete => deleted = true,
                                                other => {
                                                    if table_op_on_grid(grid, aligns, other) {
                                                        edited = true;
                                                        op_done = Some(other);
                                                    }
                                                }
                                            }
                                        }
                                        if out.copy {
                                            ctx.copy_text(render::table_tsv(grid));
                                            actions.push(render::Action::Notify(
                                                "已复制表格内容（含表头）".to_string(),
                                            ));
                                        }
                                        if out.delete {
                                            // 交给 app 层弹确认窗，避免误点直接丢数据。
                                            actions.push(render::Action::AskDeleteTable(idx));
                                        }
                                        if let Some(v) = out.set_show {
                                            state.table_bar_hidden = !v;
                                            render::set_table_bar_visible(ctx, v);
                                            actions.push(render::Action::SetTableQuickBar(v));
                                        }
                                        if out.open_settings {
                                            actions
                                                .push(render::Action::OpenTableSettings);
                                        }
                                        if let Some(msg) = out.notify {
                                            actions.push(render::Action::Notify(msg));
                                        }
                                    }
                                    // 结构操作可能改变行列数，绘图前重新取一遍。
                                    let cols = grid
                                        .iter()
                                        .map(|r| r.len())
                                        .max()
                                        .unwrap_or(1)
                                        .max(1);
                                    let active_draw = active_cell.map(|(r, c)| {
                                        (r.min(grid.len().saturating_sub(1)), c.min(cols - 1))
                                    });
                                    let col_w =
                                        (ui.available_width().min(page_w).max(60.0) / cols as f32)
                                            .max(28.0);
                                    ui.set_min_width(col_w * cols as f32);
                                    // 与渲染态一致：表格表头和正文都用正文字号，
                                    // 避免编辑态/渲染态切换时字号跳动，也解决小字发虚。
                                    let head_size = theme.body;
                                    let body_size = theme.body;
                                    let mut row_rects: Vec<Vec<egui::Rect>> = Vec::new();
                                    egui::Grid::new(("table_edit", idx))
                                        .spacing(egui::Vec2::new(0.0, 0.0))
                                        .min_col_width(col_w)
                                        .max_col_width(col_w)
                                        .show(ui, |ui| {
                                            for (ri, row) in grid.iter_mut().enumerate() {
                                                let mut cell_rects: Vec<egui::Rect> = Vec::new();
                                                for (ci, cell) in row.iter_mut().enumerate() {
                                                    let is_head = ri == 0;
                                                    let active_here =
                                                        active_draw == Some((ri, ci));
                                                    let active_row =
                                                        active_draw.map(|(r, _)| r) == Some(ri);
                                                    let active_col =
                                                        active_draw.map(|(_, c)| c) == Some(ci);
                                                    let base = if is_head {
                                                        pal.mix(
                                                            pal.paper,
                                                            pal.primary,
                                                            if pal.dark { 0.09 } else { 0.065 },
                                                        )
                                                    } else {
                                                        pal.paper
                                                    };
                                                    let fill = if active_here {
                                                        pal.mix(
                                                            base,
                                                            pal.primary,
                                                            if is_head { 0.05 } else { 0.06 },
                                                        )
                                                    } else if active_row {
                                                        pal.mix(
                                                            base,
                                                            pal.primary,
                                                            if is_head { 0.02 } else { 0.05 },
                                                        )
                                                    } else if active_col {
                                                        pal.mix(
                                                            base,
                                                            pal.primary,
                                                            if is_head { 0.035 } else { 0.026 },
                                                        )
                                                    } else {
                                                        base
                                                    };
                                                    let color = if is_head {
                                                        pal.head_ink()
                                                    } else if ci == 0 {
                                                        pal.ink
                                                    } else {
                                                        pal.ink_soft
                                                    };
                                                    let text_size =
                                                        if is_head { head_size } else { body_size };
                                                    let family = if is_head || ci == 0 {
                                                        egui::FontFamily::Name("markd-bold".into())
                                                    } else {
                                                        egui::FontFamily::Proportional
                                                    };
                                                    let a = aligns
                                                        .get(ci)
                                                        .copied()
                                                        .unwrap_or(crate::ast::Align::Left);
                                                    let align2 = match a {
                                                        crate::ast::Align::Left => {
                                                            egui::Align2::LEFT_CENTER
                                                        }
                                                        crate::ast::Align::Center => {
                                                            egui::Align2::CENTER_CENTER
                                                        }
                                                        crate::ast::Align::Right => {
                                                            egui::Align2::RIGHT_CENTER
                                                        }
                                                    };
                                                    let will_focus =
                                                        state.table_focus == Some((ri, ci));
                                                    let r = ui.add(
                                                        egui::TextEdit::multiline(cell)
                                                            .desired_rows(1)
                                                            .desired_width((col_w - 26.0).max(8.0))
                                                            .align(align2)
                                                            .font(egui::FontId::new(
                                                                text_size, family,
                                                            ))
                                                            .text_color(color)
                                                            .frame(
                                                                egui::Frame::NONE
                                                                    .fill(fill)
                                                                    .inner_margin(egui::Margin {
                                                                        left: 13,
                                                                        right: 13,
                                                                        top: 8,
                                                                        bottom: 8,
                                                                    }),
                                                            ),
                                                    );
                                                    cell_rects.push(r.rect);
                                                    // 聚焦请求：点击进入那一格时按点击位置放光标；
                                                    // Tab / Enter / 插入行列后全选内容。
                                                    if will_focus {
                                                        state.table_focus = None;
                                                        let select_all = state.table_focus_select_all;
                                                        state.table_focus_select_all = false;
                                                        let mut ts = egui::TextEdit::load_state(
                                                            ui.ctx(),
                                                            r.id,
                                                        )
                                                        .unwrap_or_default();
                                                        let len = cell.chars().count();
                                                        if select_all {
                                                            ts.cursor.set_char_range(Some(
                                                                egui::text::CCursorRange::two(
                                                                    egui::text::CCursor::new(0),
                                                                    egui::text::CCursor::new(len),
                                                                ),
                                                            ));
                                                        } else {
                                                            let pos = state
                                                                .table_focus_caret
                                                                .take()
                                                                .unwrap_or(if state.table_caret_end {
                                                                    len
                                                                } else {
                                                                    0
                                                                })
                                                                .min(len);
                                                            ts.cursor.set_char_range(Some(
                                                                egui::text::CCursorRange::one(
                                                                    egui::text::CCursor::new(pos),
                                                                ),
                                                            ));
                                                        }
                                                        ts.store(ui.ctx(), r.id);
                                                        r.request_focus();
                                                    }
                                                    // 单元格空值与未聚焦时显示柔和破折号占位。
                                                    if cell.trim().is_empty()
                                                        && !r.has_focus()
                                                        && !will_focus
                                                    {
                                                        let p = ui.painter();
                                                        let ph = pal.alpha(pal.muted, 0.5);
                                                        let g = p.layout_no_wrap(
                                                            "—".to_owned(),
                                                            egui::FontId::proportional(text_size),
                                                            ph,
                                                        );
                                                        let x = match a {
                                                            crate::ast::Align::Left => {
                                                                r.rect.left() + 13.0
                                                            }
                                                            crate::ast::Align::Center => {
                                                                r.rect.center().x - g.size().x / 2.0
                                                            }
                                                            crate::ast::Align::Right => {
                                                                r.rect.right() - 13.0 - g.size().x
                                                            }
                                                        };
                                                        p.galley(
                                                            egui::Pos2::new(
                                                                x,
                                                                r.rect.center().y - g.size().y / 2.0,
                                                            ),
                                                            g,
                                                            ph,
                                                        );
                                                    }
                                                    if r.changed() {
                                                        edited = true;
                                                    }
                                                    // 记下光标所在单元格（含格内光标下标）。
                                                    // 只在持有焦点时刷新：点工具条按钮后编辑框失焦，
                                                    // 上一帧记下的位置才是用户真正在改的那一格。
                                                    if r.has_focus() {
                                                        any_cell_focus = true;
                                                        let caret = egui::TextEdit::load_state(
                                                            ui.ctx(),
                                                            r.id,
                                                        )
                                                        .and_then(|ts| ts.cursor.char_range())
                                                        .map(|cr| cr.primary.index.0)
                                                        .unwrap_or_else(|| cell.chars().count());
                                                        state.table_cell =
                                                            Some((idx, ri, ci, caret));
                                                    }
                                                    // 「换行」按钮 / HTML 弹窗的请求：往这一格的
                                                    // 草稿里插标签。必须在本帧置 edited，草稿才会
                                                    // 写回源码，否则下一次按键会用旧草稿把标签盖掉。
                                                    let pending = state
                                                        .table_inline_req
                                                        .as_ref()
                                                        .filter(|((bi, br, bc, _), _)| {
                                                            (*bi, *br, *bc) == (idx, ri, ci)
                                                        })
                                                        .map(|((_, _, _, bp), tag)| {
                                                            (*bp, tag.clone())
                                                        });
                                                    if let Some((bp, tag)) = pending {
                                                        state.table_inline_req = None;
                                                        let mut cs: Vec<char> =
                                                            cell.chars().collect();
                                                        let at = bp.min(cs.len());
                                                        cs.splice(at..at, tag.chars());
                                                        let next = at + tag.chars().count();
                                                        *cell = cs.into_iter().collect();
                                                        let mut ts =
                                                            egui::TextEdit::load_state(
                                                                ui.ctx(),
                                                                r.id,
                                                            )
                                                            .unwrap_or_default();
                                                        ts.cursor.set_char_range(Some(
                                                            egui::text::CCursorRange::one(
                                                                egui::text::CCursor::new(next),
                                                            ),
                                                        ));
                                                        ts.store(ui.ctx(), r.id);
                                                        state.table_cell =
                                                            Some((idx, ri, ci, next));
                                                        edited = true;
                                                    }
                                                }
                                                row_rects.push(cell_rects);
                                                ui.end_row();
                                            }
                                        });
                                    state.table_keyboard_focus = any_cell_focus;

                                    // 单元格里拖选：只选中经过的那几格（与渲染态同一套规则），
                                    // 拖出表格边界才把整张表交给跨块选区，好连着上下文一起选走。
                                    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
                                    let pressed = ui.ctx().input(|i| {
                                        i.pointer.button_pressed(egui::PointerButton::Primary)
                                    });
                                    let down = ui.ctx().input(|i| i.pointer.primary_down());
                                    let dragging =
                                        ui.ctx().input(|i| i.pointer.is_decidedly_dragging());
                                    let press_pt =
                                        ui.ctx().input(|i| i.pointer.press_origin()).or(pointer);
                                    let surrender = |ui: &egui::Ui| {
                                        if let Some(fid) = ui.ctx().memory(|m| m.focused()) {
                                            ui.ctx().memory_mut(|m| m.surrender_focus(fid));
                                        }
                                    };
                                    if pressed {
                                        state.table_drag_from = pointer
                                            .and_then(|p| table_cell_at(&row_rects, p))
                                            .map(|(r, c)| (idx, r, c));
                                    } else if !down {
                                        state.table_drag_from = None;
                                    } else if let Some(range) = render::table_drag_range(
                                        &row_rects,
                                        press_pt,
                                        pointer,
                                        dragging,
                                    ) {
                                        match range {
                                            Some((from, to)) => {
                                                if to != from {
                                                    state.table_sel = Some((idx, from, to));
                                                    surrender(ui);
                                                }
                                            }
                                            None => {
                                                state.table_drag_from = None;
                                                state.table_sel = None;
                                                state.cross_sel = Some((
                                                    idx,
                                                    0,
                                                    idx,
                                                    block.plain().chars().count(),
                                                ));
                                                surrender(ui);
                                            }
                                        }
                                    }
                                    if let Some(sel) = state.table_sel.filter(|s| s.0 == idx) {
                                        let sel = table_sel_rect(sel);
                                        render::paint_table_sel(ui, theme, &row_rects, sel);
                                    }
                                    // 单线分隔 + 活动单元格描边，与渲染态一致。
                                    let p = ui.painter();
                                    if let Some(head_rects) = row_rects.first() {
                                        let left = head_rects
                                            .first()
                                            .map(|x| x.left())
                                            .unwrap_or(0.0);
                                        let right = head_rects
                                            .last()
                                            .map(|x| x.right())
                                            .unwrap_or(0.0);
                                        let grid_top = head_rects
                                            .first()
                                            .map(|x| x.top())
                                            .unwrap_or(0.0);
                                        let grid_bottom = row_rects
                                            .last()
                                            .and_then(|r| r.first())
                                            .map(|x| x.bottom())
                                            .unwrap_or(grid_top);
                                        for i in 1..row_rects.len() {
                                            let y = row_rects[i]
                                                .first()
                                                .map(|x| x.top())
                                                .unwrap_or(grid_top);
                                            let color = if i == 1 {
                                                pal.line_strong
                                            } else {
                                                pal.line
                                            };
                                            p.line_segment(
                                                [
                                                    egui::Pos2::new(left, y),
                                                    egui::Pos2::new(right, y),
                                                ],
                                                egui::Stroke::new(1.0, color),
                                            );
                                        }
                                        for k in 1..head_rects.len() {
                                            let x = head_rects[k].left();
                                            p.line_segment(
                                                [
                                                    egui::Pos2::new(x, grid_top),
                                                    egui::Pos2::new(x, grid_bottom),
                                                ],
                                                egui::Stroke::new(1.0, pal.line),
                                            );
                                        }
                                        if let Some((r, c)) = active_draw
                                            && let Some(rect) = row_rects
                                                .get(r)
                                                .and_then(|row| row.get(c))
                                                .copied()
                                        {
                                            p.rect_stroke(
                                                rect.shrink(1.0),
                                                0.0,
                                                egui::Stroke::new(
                                                    1.5,
                                                    pal.alpha(pal.primary, 0.62),
                                                ),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                    }
                                }
                                // 删除表格：清空草稿并把写回源码置空（整块变空段落）
                                if deleted {
                                    state.table_draft = None;
                                    table_edit_src = Some(String::new());
                                    changed = true;
                                }
                            });
                            // 编辑态单元格背景同样是直角矩形，会遮住圆角描边：
                            // 在子内容之上裁圆角并重描完整外框。
                            render::paint_table_rounded_frame(
                                ui.painter(),
                                inner.response.rect,
                                16.0,
                                theme.bg,
                                egui::Stroke::new(1.0, pal.line_strong),
                            );
                            if let Some(op) = op_done
                                && let Some((_, grid, _)) = state.table_draft.as_ref()
                            {
                                let cols_after = grid.iter().map(|r| r.len()).max().unwrap_or(1);
                                let rows_after = grid.len();
                                focus_after_table_op(state, idx, op, rows_after, cols_after);
                            }
                            if edited {
                                if let Some((_, grid, aligns)) = state.table_draft.as_ref() {
                                    table_edit_src = Some(table_source(grid, aligns));
                                }
                                changed = true;
                            }
                            // 编辑态不要给整块再盖一层点击感应：那层会挡住单元格 TextEdit
                            // 的点击聚焦，表现为「点了没反应」。单元格自己处理点击。
                            inner.response
                        } else if editing {
                            let id = Id::unique(("block_edit", tab_key, idx));
                            // 标题只编辑文字、代码块只编辑代码（不含围栏），像 Typora 一样直接改。
                            // 代码块的行数 + 1 对齐渲染态：渲染态的 code_job 会在末尾
                            // 补一个换行（多一行视觉空行），编辑态用 desired_rows 预留
                            // 同样高度，点击进入/退出编辑时内容不跳。
                            let rows = if matches!(
                                edit_kind,
                                EditKind::Code { .. } | EditKind::FrontMatter
                            ) {
                                active_buf.lines().count().max(1) + 1
                            } else if block.is_multiline() {
                                2
                            } else {
                                1
                            };
                            // 整段只有图片（一张或多张连续图片）时，编辑态在上方
                            // 原样露出 `![文件名](路径)` 源码、下方保留图片预览；
                            // 点击别处就退出编辑，只剩图片。
                            let image_blocks: Option<Vec<(String, String, Option<u32>)>> =
                                match block {
                                    Block::Paragraph { content, .. } => {
                                        let has_image = content
                                            .iter()
                                            .any(|i| matches!(i, crate::ast::Inline::Image { .. }));
                                        let only_images = has_image
                                            && content.iter().all(|i| {
                                                matches!(
                                                    i,
                                                    crate::ast::Inline::Image { .. }
                                                        | crate::ast::Inline::Break
                                                )
                                            });
                                        only_images.then(|| {
                                            content
                                                .iter()
                                                .filter_map(|i| match i {
                                                    crate::ast::Inline::Image {
                                                        alt,
                                                        url,
                                                        width,
                                                    } => Some((alt.clone(), url.clone(), *width)),
                                                    _ => None,
                                                })
                                                .collect()
                                        })
                                    }
                                    _ => None,
                                };
                            // 编辑态行内排版：缓冲区还是原始 Markdown，但标记被隐藏，
                            // 看起来就是渲染后的富文本，而不是源码。
                            // 光标位置传给排版器：紧挨光标的标记要显示出来，
                            // 不然在加粗文字旁边按 Shift+8 打的星号会看不见。
                            let caret = state.last_cursor;
                            // 上一帧的选区：行内代码被选中时用它把代码片底色换成选区色。
                            let sel = state.sel;
                            // 「设置 → 段落」只作用于普通段落；标题 / 列表 / 引用
                            // 仍沿用各自样式，所以这里只对 Block::Paragraph 套段落口径。
                            let paragraph_style_opt = match block {
                                Block::Paragraph { .. } => Some(theme.paragraph.clone()),
                                _ => None,
                            };
                            let mut layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                    let base_size = paragraph_style_opt
                                        .as_ref()
                                        .map(|s| s.size)
                                        .unwrap_or(theme.body);
                                    let mut job = render::inline_job(
                                        buf.as_str(),
                                        theme,
                                        base_size,
                                        theme.text,
                                        wrap,
                                        if drag_in_progress {
                                            None
                                        } else {
                                            Some(caret)
                                        },
                                        sel,
                                    );
                                    if let Some(style) = paragraph_style_opt.as_ref() {
                                        render::apply_paragraph_layout(&mut job, style, theme.text);
                                    }
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            // 代码块编辑时也走高亮排版：缓冲区是纯代码，用同一套词法着色，
                            // 边打字边能看到关键字/字符串的颜色，而不是退化成一片纯文本。
                            let code_lang = match &edit_kind {
                                EditKind::Code { lang: l, .. } | EditKind::Diagram(l) => l.as_str(),
                                EditKind::CodeGroup { items, tab } => items
                                    .get(*tab)
                                    .map(|i| i.lang.as_str())
                                    .unwrap_or_default(),
                                // Front Matter 正文恒按 yaml 高亮，与渲染态一致。
                                EditKind::FrontMatter => "yaml",
                                _ => "",
                            };
                            // 非换行只对普通代码块 / 代码组生效；YAML Front Matter 固定折行。
                            let code_always_wrap = matches!(edit_kind, EditKind::FrontMatter);
                            let code_no_wrap = !state.code_wrap && !code_always_wrap;
                            let mut code_layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                    let mut job =
                                        render::code_job_edit(buf.as_str(), code_lang, theme);
                                    if code_no_wrap {
                                        // `code_job_edit` 固定 `break_anywhere = true`，
                                        // 非换行时连任意字符断行也要关掉，整行交给横向滚动。
                                        job.wrap.max_width = f32::INFINITY;
                                        job.wrap.break_anywhere = false;
                                    } else {
                                        job.wrap.max_width = wrap;
                                        job.wrap.break_anywhere = true;
                                    }
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            // 非换行编辑时 TextEdit 默认把内容宽度锁在 `desired_width`，长行会被
                            // 裁在面板内、横向 ScrollArea 也拿不到溢出宽度；先量出最长行的排版宽度，
                            // 再把 TextEdit 的 `desired_width` 撑到它（同源码模式口径）。
                            let code_content_w = if code_no_wrap
                                && matches!(
                                    edit_kind,
                                    EditKind::Code { .. } | EditKind::CodeGroup { .. }
                                ) {
                                code_layouter(ui, &active_buf, 0.0).size().x
                            } else {
                                0.0
                            };
                            // 图表（architecture）的部分源码模式：本地图片是几千行的
                            // data:image/svg+xml;base64 单行，按视口宽度软换行会铺满屏幕。
                            // 折叠版把它压成一行摘要；text 与缓冲区逐字节一致，光标不错位。
                            let mut diagram_layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                    let mut job = render::code_job_edit_folded(
                                        buf.as_str(),
                                        code_lang,
                                        theme,
                                    );
                                    job.wrap.max_width = wrap;
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            let heading_style_opt = match &edit_kind {
                                EditKind::Heading(level) => {
                                    Some(theme.heading_style(*level).clone())
                                }
                                _ => None,
                            };
                            let mut heading_layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                    let style = heading_style_opt.as_ref().unwrap();
                                    let mix = |a: egui::Color32, b: egui::Color32, t: f32| {
                                        let f = |x: u8, y: u8| {
                                            (x as f32 + (y as f32 - x as f32) * t).round() as u8
                                        };
                                        egui::Color32::from_rgba_unmultiplied(
                                            f(a.r(), b.r()),
                                            f(a.g(), b.g()),
                                            f(a.b(), b.b()),
                                            f(a.a(), b.a()),
                                        )
                                    };
                                    let underline = if style.underline {
                                        egui::Stroke::new(
                                            1.0,
                                            mix(theme.accent, theme.heading, 0.58),
                                        )
                                    } else {
                                        egui::Stroke::NONE
                                    };
                                    let mut job = egui::text::LayoutJob::default();
                                    job.wrap.max_width = wrap;
                                    job.halign = style.align.egui_align();
                                    let fmt = egui::text::TextFormat {
                                        font_id: egui::FontId::new(
                                            style.size,
                                            style.font_family(),
                                        ),
                                        color: theme.heading,
                                        underline,
                                        line_height: Some(style.size * style.lh),
                                        ..Default::default()
                                    };
                                    job.append(buf.as_str(), 0.0, fmt);
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            let mut heading_marker: Option<(String, egui::FontId)> = None;
                            let mut te = TextEdit::multiline(&mut active_buf)
                                .id(id)
                                .desired_rows(rows)
                                .desired_width(page_w);
                            te = match &edit_kind {
                                EditKind::Heading(level) => {
                                    let style = heading_style_opt.as_ref().unwrap();
                                    let font = egui::FontId::new(
                                        style.size,
                                        style.font_family(),
                                    );
                                    heading_marker = Some((
                                        format!("{} ", "#".repeat(*level as usize)),
                                        font.clone(),
                                    ));
                                    let align = style.align.egui_align();
                                    let align2 = match align {
                                        egui::Align::Min => egui::Align2::LEFT_CENTER,
                                        egui::Align::Center => egui::Align2::CENTER_CENTER,
                                        egui::Align::Max => egui::Align2::RIGHT_CENTER,
                                    };
                                    te.layouter(&mut heading_layouter)
                                        .text_color(theme.heading)
                                        .align(align2)
                                        .frame(egui::Frame::NONE)
                                        .return_key(Option::<egui::KeyboardShortcut>::None)
                                }
                                // 代码块：外层 panel_frame 提供盒子（按钮行 + 代码同盒，
                                // 与渲染态一致），TextEdit 自身不再带底色边距。
                                // 宽度对齐渲染态：盒子内可用宽 = page_w - 两侧边距 24。
                                EditKind::Code { .. } => {
                                    let base_w = (page_w - 24.0).max(80.0);
                                    let w = if code_no_wrap && code_content_w > base_w {
                                        code_content_w + 8.0
                                    } else {
                                        base_w
                                    };
                                    te.font(egui::FontId::new(
                                        theme.mono,
                                        egui::FontFamily::Monospace,
                                    ))
                                    .text_color(theme.text)
                                    .layouter(&mut code_layouter)
                                    .desired_width(w)
                                    .frame(egui::Frame::NONE)
                                }
                                // Front Matter：等宽 + yaml 高亮，盒子由下面单独的
                                // 分支画成常驻功能栏 + 编辑区（同代码块）。
                                // 关键：不要给这个分支设 return_key(None)——那正是
                                // 以前走 Source 时回车被吞、无法换行的根因。
                                EditKind::FrontMatter => te
                                    .font(egui::FontId::new(
                                        theme.mono,
                                        egui::FontFamily::Monospace,
                                    ))
                                    .text_color(theme.text)
                                    .layouter(&mut code_layouter)
                                    .desired_width((page_w - 24.0).max(80.0))
                                    .frame(egui::Frame::NONE)
                                    .margin(egui::Margin::ZERO),
                                // 代码组：与代码块同款等宽高亮，只是缓冲是当前标签的代码。
                                EditKind::CodeGroup { .. } => {
                                    let base_w = (page_w - 24.0).max(80.0);
                                    let w = if code_no_wrap && code_content_w > base_w {
                                        code_content_w + 8.0
                                    } else {
                                        base_w
                                    };
                                    te.font(egui::FontId::new(
                                        theme.mono,
                                        egui::FontFamily::Monospace,
                                    ))
                                    .text_color(theme.text)
                                    .layouter(&mut code_layouter)
                                    .desired_width(w)
                                    .frame(egui::Frame::NONE)
                                }
                                EditKind::Diagram(_) => te
                                    .font(egui::FontId::new(
                                        theme.mono,
                                        egui::FontFamily::Monospace,
                                    ))
                                    .text_color(theme.text)
                                    .layouter(&mut diagram_layouter)
                                    .frame(
                                        egui::Frame::NONE
                                            .fill(theme.code_bg)
                                            .inner_margin(12.0)
                                            .corner_radius(6.0),
                                    ),
                                // 段落/列表：TextEdit 主题默认的垂直 margin 会让
                                // 编辑态比渲染态（Label 无 margin）高约 5px，点击进入
                                // 编辑时整块往下跳。归零后两态高度一致，块不再跳动。
                                EditKind::Source
                                | EditKind::List { .. }
                                | EditKind::Quote { .. } => {
                                    // `return_key(None)` 会吞掉 TextEdit 里的回车。
                                    // 单行块需要它：帧末靠 Enter 把光标后的文字拆成新块。
                                    // 多行块（公式 `$$...$$`、Div 等）本来就该在块内
                                    // 换行——帧末的拆块分支已用 `active_multiline` 跳过，
                                    // 这里再吞回车就只剩「按了没反应」。与代码块 /
                                    // Front Matter 的口径统一：多行块让 TextEdit 自己换行。
                                    let mut styled = if image_blocks.is_some() {
                                        // 图片源码原样显示 `![文件名](路径)`：
                                        // 隐藏标记的 inline_job 会把地址折掉，
                                        // 看不到完整路径，不符合图片源码模式的预期。
                                        te.font(egui::FontId::new(
                                            theme.body * 0.85,
                                            egui::FontFamily::Monospace,
                                        ))
                                        .text_color(theme.dim)
                                        .frame(egui::Frame::NONE)
                                        .margin(egui::Margin::ZERO)
                                        .desired_width(page_w)
                                    } else {
                                        te.font(egui::FontId::new(
                                            theme.body,
                                            egui::FontFamily::Proportional,
                                        ))
                                        .frame(egui::Frame::NONE)
                                        .margin(egui::Margin::ZERO)
                                        .layouter(&mut layouter)
                                    };
                                    if !active_multiline {
                                        styled = styled
                                            .return_key(Option::<egui::KeyboardShortcut>::None);
                                    }
                                    styled
                                }
                            };
                            // 代码块编辑态：按钮行（删除/复制/语言）与代码同在一个
                            // panel_frame 盒子里，与渲染态完全一致——否则点击进入
                            // 编辑后按钮会"跳到"盒子右上方之外。
                            //
                            // 编辑态关闭自动换行时，正文放进横向 ScrollArea：记录视口裁剪矩形
                            // 与滚动条上缘，供后面的选区高亮裁剪与点击判定排除滚动条。
                            let mut code_scroll: Option<(egui::Rect, Option<f32>)> = None;
                            let (out, row_resp) = if let EditKind::Code { lang, quote } = &edit_kind
                            {
                                let quote_level = *quote;
                                let mut copied = false;
                                // 功能栏矩形与「是否点了功能栏控件」：点按钮/下拉时不抢焦点，
                                // 点功能栏空白处仍然把焦点交还给代码编辑框。
                                let mut header_rect = egui::Rect::NOTHING;
                                let mut header_clicked = false;
                                // 引用内的代码块：左侧留出缩进 + 竖线位置，
                                // 编辑时也保持引用竖线，与渲染态一致。
                                let hr = ui.horizontal(|ui| {
                                    if quote_level > 0 {
                                        ui.add_space(quote_level.min(4) as f32 * 8.0 + 11.0);
                                    }
                                    // 外层横向布局会传染给面板内容，显式回到纵向。
                                    let fr = ui
                                        .vertical(|ui| {
                                            render::code_panel_frame(theme).show(ui, |ui| {
                                                // 功能栏：左语言 + 右操作按钮（与渲染态同款布局）
                                                header_rect = render::code_header_frame(theme)
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            if let Some(l) = render::language_combo(
                                                                ui,
                                                                ("code_lang_edit", tab_key, idx),
                                                                lang,
                                                            ) {
                                                                lang_change = Some(l);
                                                                header_clicked = true;
                                                            }
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if ui
                                                                    .button(
                                                                        egui::RichText::new("折叠")
                                                                            .size(
                                                                                theme.body * 0.85,
                                                                            ),
                                                                    )
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::Default,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    header_clicked = true;
                                                                    actions.push(
                                                                        render::Action::FoldToggle(
                                                                            idx,
                                                                        ),
                                                                    );
                                                                    // 折叠的是活动块：把它让给相邻块，立即退出编辑态看到折叠效果。
                                                                    new_active = Some(
                                                                        if idx + 1
                                                                            < doc.blocks.len()
                                                                        {
                                                                            idx + 1
                                                                        } else {
                                                                            idx.saturating_sub(1)
                                                                        },
                                                                    );
                                                                }
                                                                    if ui
                                                                    .button(
                                                                        egui::RichText::new("删除")
                                                                            .size(
                                                                                theme.body * 0.85,
                                                                            ),
                                                                    )
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::Default,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    header_clicked = true;
                                                                    actions.push(
                                                                render::Action::AskDeleteBlock(idx),
                                                            );
                                                                }
                                                                    if ui
                                                                    .button(
                                                                        egui::RichText::new("复制")
                                                                            .size(
                                                                                theme.body * 0.85,
                                                                            ),
                                                                    )
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::Default,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    copied = true;
                                                                    header_clicked = true;
                                                                }
                                                                    if render::code_wrap_button(ui, theme, state.code_wrap) {
                                                                        header_clicked = true;
                                                                        actions.push(render::Action::ToggleCodeWrap);
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    })
                                                    .response
                                                    .rect;
                                                ui.add_space(6.0);
                                                render::code_divider(ui, theme);
                                                ui.add_space(6.0);
                                                if state.code_wrap {
                                                    te.show(ui)
                                                } else {
                                                    ui.scope(|ui| {
                                                        render::apply_code_scroll_style(ui, theme);
                                                        let sc = egui::ScrollArea::horizontal()
                                                            .id_salt((
                                                                "code_scroll_edit",
                                                                tab_key,
                                                                idx,
                                                            ))
                                                            .auto_shrink([false, true])
                                                            .show(ui, |ui| te.show(ui));
                                                        let has_hscroll = sc.content_size.x
                                                            > sc.inner_rect.width() + 0.5;
                                                        let clip = sc
                                                            .inner_rect
                                                            .intersect(ui.clip_rect());
                                                        code_scroll = Some((
                                                            clip,
                                                            has_hscroll
                                                                .then_some(sc.inner_rect.bottom()),
                                                        ));
                                                        sc.inner
                                                    })
                                                    .inner
                                                }
                                            })
                                        })
                                        .inner;
                                    if quote_level > 0 {
                                        // 竖线高度跟随整个代码面板（含功能栏），
                                        // 连续引用时用帧末的补接逻辑连成一条。
                                        let rect = fr.response.rect;
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(rect.left() - 11.0, rect.top()),
                                                egui::pos2(rect.left() - 8.0, rect.bottom()),
                                            ),
                                            1.0,
                                            theme.accent,
                                        );
                                    }
                                    fr
                                });
                                let fr = hr.inner;
                                if copied {
                                    let html = crate::export::source_html(&active_buf);
                                    crate::clipboard::copy_rich(ctx, &active_buf, &html);
                                    actions.push(Action::Notify("复制成功".to_string()));
                                }
                                // 整块矩形（左侧引用缩进 + 功能栏 + 代码区）：
                                // 1) 用作 block_rects，点在这些留白上不算「点空白」，
                                //    否则空白点会把光标甩到文档末尾（看起来像代码块不能编辑）；
                                // 2) 点在代码区（功能栏以下）时聚焦代码编辑框，并把光标放到点击处。
                                let code_row = hr.response.union(fr.response);
                                let popup_open = egui::Popup::is_any_open(ui.ctx());
                                let te_rect = fr.inner.response.response.rect;
                                if let Some(p) = ui.input(|i| i.pointer.interact_pos())
                                    && ui.input(|i| i.pointer.primary_clicked())
                                    && code_row.rect.contains(p)
                                    // TextEdit 自己的点击交给它处理；只接管它没覆盖到的留白。
                                    && !te_rect.contains(p)
                                    && !(header_rect.contains(p) && (header_clicked || popup_open))
                                    // 非换行时的横向滚动条不属于编辑区：拖滚动条/点滑块
                                    // 不能顺带把焦点和光标拽到代码里。
                                    && !code_scroll.is_some_and(|(_, bar)| {
                                        bar.is_some_and(|bt| p.y >= bt)
                                    })
                                    // 弹层盖在代码块上方时，点击归弹层所有，
                                    // 不能被这里当成代码区留白抢走焦点。
                                    && render::pointer_on_ui_layer(ui, p)
                                {
                                    let had_focus = fr.inner.response.response.has_focus();
                                    fr.inner.response.response.request_focus();
                                    // 点击处在代码区才按点击位置放光标；功能栏空白保持原光标。
                                    if !had_focus && !header_rect.contains(p) {
                                        let ci = fr
                                            .inner
                                            .galley
                                            .cursor_from_pos(p - fr.inner.galley_pos)
                                            .index
                                            .0;
                                        let pos = ci.min(active_buf.chars().count());
                                        let mut ts = fr.inner.state.clone();
                                        ts.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(
                                                egui::text::CCursor::new(pos),
                                            ),
                                        ));
                                        ts.store(ui.ctx(), id);
                                        cursor_idx = pos;
                                        selection = None;
                                    }
                                }
                                (fr.inner, code_row)
                            } else if let EditKind::FrontMatter = &edit_kind {
                                // Front Matter 编辑态：与代码块同款常驻功能栏
                                //（左侧标签用主题强调色，右侧复制 / 删除 / 折叠）+ 分隔线
                                // + yaml 编辑区，占满整行。渲染态的「悬浮按钮 + 占位输入框」
                                // 保持不变，两者各自独立。
                                let mut copied = false;
                                let mut header_rect = egui::Rect::NOTHING;
                                let mut header_clicked = false;
                                let fr = ui.vertical(|ui| {
                                    ui.set_min_width(ui.available_width());
                                    render::code_panel_frame(theme).show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        header_rect = render::code_header_frame(theme)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new("YAML Front Matter")
                                                            .size(theme.body * 0.95)
                                                            .strong()
                                                            .color(theme.accent),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .button(
                                                                    egui::RichText::new("折叠")
                                                                        .size(theme.body * 0.85),
                                                                )
                                                                .on_hover_cursor(
                                                                    egui::CursorIcon::Default,
                                                                )
                                                                .clicked()
                                                            {
                                                                header_clicked = true;
                                                                actions
                                                                    .push(Action::FoldToggle(idx));
                                                                new_active = Some(
                                                                    if idx + 1 < doc.blocks.len() {
                                                                        idx + 1
                                                                    } else {
                                                                        idx.saturating_sub(1)
                                                                    },
                                                                );
                                                            }
                                                            if ui
                                                                .button(
                                                                    egui::RichText::new("删除")
                                                                        .size(theme.body * 0.85),
                                                                )
                                                                .on_hover_cursor(
                                                                    egui::CursorIcon::Default,
                                                                )
                                                                .clicked()
                                                            {
                                                                header_clicked = true;
                                                                actions.push(
                                                                    Action::AskDeleteBlock(idx),
                                                                );
                                                            }
                                                            if ui
                                                                .button(
                                                                    egui::RichText::new("复制")
                                                                        .size(theme.body * 0.85),
                                                                )
                                                                .on_hover_cursor(
                                                                    egui::CursorIcon::Default,
                                                                )
                                                                .clicked()
                                                            {
                                                                copied = true;
                                                                header_clicked = true;
                                                            }
                                                        },
                                                    );
                                                });
                                            })
                                            .response
                                            .rect;
                                        ui.add_space(6.0);
                                        render::code_divider(ui, theme);
                                        ui.add_space(6.0);
                                        // 部分源码模式：点进编辑区就把 `---` 围栏露出来。
                                        // 缓冲里只有 yaml 正文（围栏由 `EditKind::rebuild`
                                        // 写回时补），这两行是**只读标记**，与行内 `**` /
                                        // `==` 光标落入时露出同一个口径。
                                        render::front_matter_fence(ui, theme);
                                        let out = te.show(ui);
                                        // 闭合围栏紧贴正文最后一行：它画在编辑框多留的那一行
                                        // 空档上（`desired_rows` 比正文多一行，是为与渲染态
                                        // 等高），因此不占布局、也不会把块再撑高一行。
                                        render::front_matter_fence_below(ui, &out, theme);
                                        out
                                    })
                                });
                                if copied {
                                    let html = crate::export::source_html(&active_buf);
                                    crate::clipboard::copy_rich(ctx, &active_buf, &html);
                                    actions.push(Action::Notify("复制成功".to_string()));
                                }
                                // 与代码块同款：点功能栏空白/编辑区留白都把焦点还给编辑框，
                                // 点三个按钮时不抢焦点（否则按钮点了等于白点）。
                                let fm_row = fr.response.clone();
                                let popup_open = egui::Popup::is_any_open(ui.ctx());
                                let te_rect = fr.inner.inner.response.rect;
                                if let Some(p) = ui.input(|i| i.pointer.interact_pos())
                                    && ui.input(|i| i.pointer.primary_clicked())
                                    && fm_row.rect.contains(p)
                                    && !te_rect.contains(p)
                                    && !(header_rect.contains(p) && (header_clicked || popup_open))
                                    && render::pointer_on_ui_layer(ui, p)
                                {
                                    let had_focus = fr.inner.inner.response.has_focus();
                                    fr.inner.inner.response.request_focus();
                                    if !had_focus && !header_rect.contains(p) {
                                        // 点在露出的 `---` 围栏上时按 y 落光标：光标在缓冲
                                        // 里没有对应位置，靠 `cursor_from_pos` 会被钳到最近
                                        // 一行——点顶部围栏落到正文第一行的第几列、点底部
                                        // 围栏落到最后一行中间。上面那行 → 文首，下面那行 → 文末。
                                        let g = &fr.inner.inner;
                                        let dy = p.y - g.galley_pos.y;
                                        let ci = if dy < 0.0 {
                                            0
                                        } else if dy > g.galley.size().y {
                                            active_buf.chars().count()
                                        } else {
                                            g.galley.cursor_from_pos(p - g.galley_pos).index.0
                                        };
                                        let pos = ci.min(active_buf.chars().count());
                                        let mut ts = fr.inner.inner.state.clone();
                                        ts.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(
                                                egui::text::CCursor::new(pos),
                                            ),
                                        ));
                                        ts.store(ui.ctx(), id);
                                        cursor_idx = pos;
                                        selection = None;
                                    }
                                }
                                (fr.inner.inner, fm_row)
                            } else if let EditKind::CodeGroup { items, tab } = &edit_kind {
                                let tab = (*tab).min(items.len().saturating_sub(1));
                                let mut header_rect = egui::Rect::NOTHING;
                                let mut copied = false;
                                let mut wrap_clicked = false;
                                let hr = ui.horizontal(|ui| {
                                    let fr = ui
                                        .vertical(|ui| {
                                            render::code_panel_frame(theme).show(ui, |ui| {
                                                // 功能栏：左侧语言标签，右侧与代码块同款按钮。
                                                header_rect = render::code_header_frame(theme)
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            // 先「+ / −」增删标签，再是语言标签。
                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                            let (a, r) = render::code_group_tab_buttons(
                                                                ui,
                                                                theme,
                                                                items.len() > 1,
                                                            );
                                                            group_add_tab |= a;
                                                            group_remove_tab |= r;
                                                            for (i, it) in items.iter().enumerate() {
                                                                if render::code_group_tab(
                                                                    ui,
                                                                    theme,
                                                                    i == tab,
                                                                    &it.lang,
                                                                ) {
                                                                    group_tab_switch = Some(i);
                                                                }
                                                            }
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.spacing_mut().item_spacing.x =
                                                                        8.0;
                                                                    if ui
                                                                        .button(
                                                                            egui::RichText::new(
                                                                                "折叠",
                                                                            )
                                                                            .size(
                                                                                theme.body * 0.85,
                                                                            ),
                                                                        )
                                                                        .on_hover_cursor(
                                                                            egui::CursorIcon::Default,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        group_tab_switch = None;
                                                                        actions.push(
                                                                            render::Action::FoldToggle(
                                                                                idx,
                                                                            ),
                                                                        );
                                                                        new_active = Some(
                                                                            if idx + 1
                                                                                < doc.blocks.len()
                                                                            {
                                                                                idx + 1
                                                                            } else {
                                                                                idx.saturating_sub(1)
                                                                            },
                                                                        );
                                                                    }
                                                                    if ui
                                                                        .button(
                                                                            egui::RichText::new("删除")
                                                                                .size(
                                                                                    theme.body
                                                                                        * 0.85,
                                                                                ),
                                                                        )
                                                                        .on_hover_cursor(
                                                                            egui::CursorIcon::Default,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        actions.push(
                                                                        render::Action::AskDeleteBlock(idx),
                                                                    );
                                                                    }
                                                                    if ui
                                                                        .button(
                                                                            egui::RichText::new("复制")
                                                                                .size(
                                                                                    theme.body
                                                                                        * 0.85,
                                                                                ),
                                                                        )
                                                                        .on_hover_cursor(
                                                                            egui::CursorIcon::Default,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        copied = true;
                                                                    }
                                                                    if render::code_wrap_button(
                                                                        ui,
                                                                        theme,
                                                                        state.code_wrap,
                                                                    ) {
                                                                        wrap_clicked = true;
                                                                        actions.push(
                                                                            render::Action::ToggleCodeWrap,
                                                                        );
                                                                    }
                                                                    if let Some(l) = render::language_combo(
                                                                        ui,
                                                                        (
                                                                            "code_group_lang_edit",
                                                                            tab_key,
                                                                            idx,
                                                                        ),
                                                                        &items[tab].lang,
                                                                    ) {
                                                                        group_lang_change = Some(l);
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    })
                                                    .response
                                                    .rect;
                                                ui.add_space(6.0);
                                                render::code_divider(ui, theme);
                                                ui.add_space(6.0);
                                                if state.code_wrap {
                                                    te.show(ui)
                                                } else {
                                                    ui.scope(|ui| {
                                                        render::apply_code_scroll_style(
                                                            ui, theme,
                                                        );
                                                        let sc = egui::ScrollArea::horizontal()
                                                            .id_salt((
                                                                "code_group_scroll_edit",
                                                                tab_key,
                                                                idx,
                                                            ))
                                                            .auto_shrink([false, true])
                                                            .show(ui, |ui| te.show(ui));
                                                        let has_hscroll = sc.content_size.x
                                                            > sc.inner_rect.width() + 0.5;
                                                        let clip = sc
                                                            .inner_rect
                                                            .intersect(ui.clip_rect());
                                                        code_scroll = Some((
                                                            clip,
                                                            has_hscroll.then_some(
                                                                sc.inner_rect.bottom(),
                                                            ),
                                                        ));
                                                        sc.inner
                                                    })
                                                    .inner
                                                }
                                            })
                                        })
                                        .inner;
                                    fr
                                });
                                let fr = hr.inner;
                                if copied {
                                    let code = items[tab].code.clone();
                                    let html = crate::export::source_html(&code);
                                    crate::clipboard::copy_rich(ctx, &code, &html);
                                    actions.push(render::Action::Notify("复制成功".to_string()));
                                }
                                // 点代码区留白聚焦编辑框；点标签/按钮不抢焦点。
                                let code_row = hr.response.union(fr.response);
                                let popup_open = egui::Popup::is_any_open(ui.ctx());
                                let te_rect = fr.inner.response.response.rect;
                                let header_clicked = group_tab_switch.is_some()
                                    || group_lang_change.is_some()
                                    || group_add_tab
                                    || group_remove_tab
                                    || wrap_clicked;
                                if let Some(p) = ui.input(|i| i.pointer.interact_pos())
                                    && ui.input(|i| i.pointer.primary_clicked())
                                    && code_row.rect.contains(p)
                                    && !te_rect.contains(p)
                                    && !(header_rect.contains(p)
                                        && (header_clicked || popup_open))
                                    // 与代码块一致：非换行时的横向滚动条不属于编辑区。
                                    && !code_scroll.is_some_and(|(_, bar)| {
                                        bar.is_some_and(|bt| p.y >= bt)
                                    })
                                    && render::pointer_on_ui_layer(ui, p)
                                {
                                    let had_focus = fr.inner.response.response.has_focus();
                                    fr.inner.response.response.request_focus();
                                    if !had_focus && !header_rect.contains(p) {
                                        let ci = fr
                                            .inner
                                            .galley
                                            .cursor_from_pos(p - fr.inner.galley_pos)
                                            .index
                                            .0;
                                        let pos = ci.min(active_buf.chars().count());
                                        let mut ts = fr.inner.state.clone();
                                        ts.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(
                                                egui::text::CCursor::new(pos),
                                            ),
                                        ));
                                        ts.store(ui.ctx(), id);
                                        cursor_idx = pos;
                                        selection = None;
                                    }
                                }
                                (fr.inner, code_row)
                            } else if let EditKind::List {
                                indent,
                                marker,
                                checked,
                            } = &edit_kind
                            {
                                let indent_px = (*indent).min(12) as f32 * 8.0;
                                let hr = ui.horizontal(|ui| {
                                    ui.add_space(indent_px);
                                    // 与渲染态一致：标记贴近正文、复选框与圆点放大。
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    match checked {
                                        Some(c) => {
                                            let style = crate::ast::marker_style(marker).unwrap_or("");
                                            if style.is_empty() || style == "checkbox" {
                                                ui.spacing_mut().icon_width = 19.0;
                                                ui.spacing_mut().icon_width_inner = 11.0;
                                                ui.spacing_mut().icon_spacing = 3.0;
                                                let v = &mut ui.visuals_mut().widgets;
                                                v.inactive.bg_stroke =
                                                    egui::Stroke::new(1.0, theme.dim);
                                                v.hovered.bg_stroke =
                                                    egui::Stroke::new(1.0, theme.accent);
                                                v.active.bg_stroke =
                                                    egui::Stroke::new(1.0, theme.accent);
                                                let mut cb_state = *c;
                                                let cb = ui.checkbox(&mut cb_state, "");
                                                if cb.clicked() {
                                                    actions.push(render::Action::ToggleTask(idx));
                                                }
                                            } else {
                                                ui.spacing_mut().item_spacing.x = 7.0;
                                                let d = (theme.body * 0.82).clamp(13.0, 18.0);
                                                let color = if *c {
                                                    theme.dim
                                                } else {
                                                    theme.dim.lerp_to_gamma(theme.text, 0.55)
                                                };
                                                let resp = render::task_list_marker(
                                                    ui, style, *c, color, d,
                                                );
                                                if resp.clicked() {
                                                    actions.push(render::Action::ToggleTask(idx));
                                                }
                                            }
                                        }
                                        None => {
                                            // 与渲染态一致：层级的标记样式随缩进变化。
                                            let level = render::list_level(*indent);
                                            if crate::ast::is_ordered_marker(marker) {
                                                let mut f = theme.fmt(theme.body);
                                                f.color = theme.dim;
                                                let mut job = egui::text::LayoutJob::default();
                                                job.append(
                                                    &render::ordered_list_marker(marker, level),
                                                    0.0,
                                                    f,
                                                );
                                                ui.label(job);
                                            } else if let Some(style) = crate::ast::marker_style(marker) {
                                                let d = (theme.body * 0.78).clamp(12.0, 18.0);
                                                let color =
                                                    theme.dim.lerp_to_gamma(theme.text, 0.55);
                                                render::draw_list_bullet_style(
                                                    ui, style, level, color, d,
                                                );
                                            } else {
                                                let d = (theme.body * 0.6).clamp(7.0, 14.0);
                                                let color =
                                                    theme.dim.lerp_to_gamma(theme.text, 0.55);
                                                render::draw_list_bullet(ui, level, color, d);
                                            }
                                        }
                                    }
                                    // Tab / Shift+Tab 在列表项里表示调整缩进层级，
                                    // 不能让它变成 \t 插进正文，也不能把焦点移走。
                                    let shift_tab = ui.input(|i| {
                                        i.events.iter().find_map(|e| match e {
                                            egui::Event::Key {
                                                key: Key::Tab,
                                                pressed: true,
                                                modifiers,
                                                ..
                                            } => Some(modifiers.shift),
                                            _ => None,
                                        })
                                    });
                                    if let Some(shift_tab) = shift_tab {
                                        list_tab = Some(shift_tab);
                                        ui.ctx().input_mut(|i| {
                                            i.events.retain(|e| {
                                                !matches!(
                                                    e,
                                                    egui::Event::Key {
                                                        key: Key::Tab,
                                                        pressed: true,
                                                        ..
                                                    }
                                                )
                                            });
                                        });
                                    }
                                    let te = te
                                        .event_filter(egui::EventFilter {
                                            tab: true,
                                            ..Default::default()
                                        })
                                        .desired_width((ui.available_width() - 8.0).max(80.0));
                                    // 行内代码的圆角底色垫在文字下层。
                                    let code_bg = ui.painter().add(egui::Shape::Noop);
                                    let out = te.show(ui);
                                    let mut shapes = render::inline_code_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                    );
                                    let tag_hover = ui.input(|i| i.pointer.hover_pos());
                                    shapes.extend(render::tag_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        tag_hover,
                                    ));
                                    if !shapes.is_empty() {
                                        ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                                    }
                                    out
                                });
                                (hr.inner, hr.response)
                            } else if let EditKind::Quote { level } = &edit_kind {
                                // 引用编辑态与渲染态一致：左侧竖线 + 缩进，正文加粗、
                                // 引用配色，不显示 `>` 源码标记。
                                let indent_px = (*level).min(4) as f32 * 8.0;
                                let bold_family = egui::FontFamily::Name("markd-bold".into());
                                let mut quote_layouter =
                                    |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                                        let mut job = render::inline_job(
                                            buf.as_str(),
                                            theme,
                                            theme.body,
                                            theme.quote,
                                            wrap,
                                            if drag_in_progress {
                                                None
                                            } else {
                                                Some(caret)
                                            },
                                            sel,
                                        );
                                        // 只把引用正文（普通文字，颜色为引用色）换成粗体；
                                        // 透明标记、链接、行内代码等保持原样式。
                                        for section in &mut job.sections {
                                            if section.format.font_id.family
                                                == egui::FontFamily::Proportional
                                                && section.format.color == theme.quote
                                            {
                                                section.format.font_id = egui::FontId::new(
                                                    theme.body,
                                                    bold_family.clone(),
                                                );
                                            }
                                        }
                                        ui.fonts_mut(|f| f.layout_job(job))
                                    };
                                let hr = ui.horizontal(|ui| {
                                    ui.add_space(indent_px);
                                    // 竖线先不占固定高度：给正文留出「线宽 + 间距」，
                                    // 等 TextEdit 排版完成后再按它的实际高度画，
                                    // 软换行/多行时竖线会一直延伸到最底部。
                                    ui.add_space(11.0);
                                    let te = te
                                        .text_color(theme.quote)
                                        .layouter(&mut quote_layouter)
                                        .desired_width((ui.available_width() - 8.0).max(80.0));
                                    // 行内代码的圆角底色垫在文字下层。
                                    let code_bg = ui.painter().add(egui::Shape::Noop);
                                    let out = te.show(ui);
                                    let mut shapes = render::inline_code_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                    );
                                    let tag_hover = ui.input(|i| i.pointer.hover_pos());
                                    shapes.extend(render::tag_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        tag_hover,
                                    ));
                                    if !shapes.is_empty() {
                                        ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                                    }
                                    // 竖线按文字的 galley 矩形画，不用 TextEdit 的响应矩形：
                                    // 响应矩形比文字高 1px、上缘还高 0.5px，点击进入编辑时
                                    // 引用竖线会当场抖一下（渲染态 block.rs 用的就是文字矩形，
                                    // 两态必须同口径才能「点进去边框不动」）。
                                    let g = egui::Rect::from_min_size(
                                        out.galley_pos,
                                        out.galley.rect.size(),
                                    );
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::pos2(g.left() - 11.0, g.top()),
                                            egui::pos2(g.left() - 8.0, g.bottom()),
                                        ),
                                        1.0,
                                        theme.accent,
                                    );
                                    out
                                });
                                (hr.inner, hr.response)
                            } else {
                                // 图片块：上方露出 `![文件名](路径)` 源码，
                                // 下方保留图片预览（可拖动右下角缩放）；
                                // 点别处即退出这种模式。
                                let (out, preview) = if let Some(imgs) = &image_blocks {
                                    let mut prev: Option<egui::Response> = None;
                                    let out = ui
                                        .vertical(|ui| {
                                            let out = show_edit_text(
                                                ui,
                                                te,
                                                heading_marker.as_ref(),
                                                id,
                                                theme,
                                            );
                                            ui.add_space(2.0);
                                            for (no, (alt, url, width)) in imgs.iter().enumerate() {
                                                let (r, resized) = render::image_preview(
                                                    ui,
                                                    alt,
                                                    url,
                                                    theme,
                                                    ctx,
                                                    images,
                                                    base_dir,
                                                    *width,
                                                    (idx, no),
                                                );
                                                if let Some(w) = resized {
                                                    actions.push(render::Action::ResizeImage(
                                                        idx, no, w,
                                                    ));
                                                }
                                                if let Some(a) = render::image_context_action(
                                                    &r, url, ctx,
                                                ) {
                                                    actions.push(a);
                                                }
                                                prev = Some(match prev.take() {
                                                    Some(p) => p.union(r),
                                                    None => r,
                                                });
                                            }
                                            out
                                        })
                                        .inner;
                                    (out, prev)
                                } else {
                                    // 行内代码的圆角底色垫在文字下层。
                                    let code_bg = ui.painter().add(egui::Shape::Noop);
                                    let out = show_edit_text(
                                        ui,
                                        te,
                                        heading_marker.as_ref(),
                                        id,
                                        theme,
                                    );
                                    let mut shapes = render::inline_code_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                    );
                                    let tag_hover = ui.input(|i| i.pointer.hover_pos());
                                    shapes.extend(render::tag_bg_shapes(
                                        &out.galley,
                                        out.galley_pos,
                                        theme,
                                        tag_hover,
                                    ));
                                    if !shapes.is_empty() {
                                        ui.painter().set(code_bg, egui::Shape::Vec(shapes));
                                    }
                                    (out, None)
                                };
                                let mut row = out.response.response.clone();
                                if let Some(p) = preview {
                                    row = row.union(p);
                                }
                                (out, row)
                            };

                            // 编辑态书签标记：按 galley 里的标签位置叠画，点击打开书签弹窗。
                            if !matches!(
                                edit_kind,
                                EditKind::Code { .. }
                                    | EditKind::Diagram(_)
                                    | EditKind::CodeGroup { .. }
                                    | EditKind::FrontMatter
                            ) && let Some(id) = render::draw_bookmark_markers(
                                ui,
                                theme,
                                &out.galley,
                                out.galley_pos,
                                idx,
                                &[],
                            ) {
                                actions.push(Action::BookmarkClick(id));
                            }

                            // 图表部分源码模式：折叠后的超长 data URI 行右侧叠加一个
                            // 提示标签「[内嵌图片 128KB]」，让用户知道这里藏了图片、多大。
                            // 提示只画在 painter 上，不进缓冲区 → 光标/文本完全不受影响。
                            if matches!(edit_kind, EditKind::Diagram(_)) {
                                for (line, bytes) in render::fold_hint_lines(&active_buf) {
                                    if let Some(placed) = out.galley.rows.get(line) {
                                        let kb = bytes / 1024;
                                        let label = if kb > 0 {
                                            format!("[内嵌图片 {kb} KB]")
                                        } else {
                                            "[内嵌图片]".to_string()
                                        };
                                        let x = out.galley_pos.x + placed.row.size.x + 10.0;
                                        let y = out.galley_pos.y + placed.pos.y
                                            + placed.row.size.y * 0.5;
                                        ui.painter().text(
                                            egui::pos2(x, y),
                                            egui::Align2::LEFT_CENTER,
                                            label,
                                            egui::FontId::proportional(theme.body * 0.85),
                                            theme.accent,
                                        );
                                    }
                                }
                            }

                            // 编辑态里 Cmd/Ctrl+单击链接才打开；普通点击只把光标
                            // 放进链接，并露出 `[标签](地址)` 源码供修改。
                            if out.response.response.clicked()
                                && ui.input(|i| i.modifiers.command || i.modifiers.ctrl)
                            {
                                if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                                    let ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
                                    if let Some(url) = render::link_at_markdown(&active_buf, ci) {
                                        actions.push(Action::OpenLink(url));
                                    }
                                }
                            }
                            // 点击进入编辑：把光标放到刚才点击的位置，而不是跳到末尾/居中
                            if let Some(off) = state.pending_caret.take() {
                                let ccursor = out.galley.cursor_from_pos(off);
                                let mut ts = out.state.clone();
                                ts.cursor
                                    .set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                                ts.store(ui.ctx(), id);
                                cursor_idx = ccursor.index.0.min(active_buf.chars().count());
                            }
                            // 查找/替换跳转：把命中的文字选中（字符下标按当前缓冲算）。
                            if let Some((bi, a, b)) = state.select_req
                                && bi == idx
                            {
                                state.select_req = None;
                                let len = active_buf.chars().count();
                                let (a, b) = (a.min(len), b.min(len));
                                let mut ts = out.state.clone();
                                ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(a),
                                    egui::text::CCursor::new(b),
                                )));
                                ts.store(ui.ctx(), id);
                                out.response.request_focus();
                                cursor_idx = a;
                            }
                            let cr = out.cursor_range;
                            // 原生 TextEdit 选区（Shift+方向键、源码模式外未转成跨块的选区）
                            // 选中空行时 egui 只画半行高的一小条；补一条整行宽的高亮，
                            // 全选时空白行也能一眼看出被选中了（空行没有文字，盖在上面无妨）。
                            if state.cross_sel.is_none()
                                && let Some(r) = cr
                            {
                                let (a, b) = (r.primary.index.0, r.secondary.index.0);
                                if a != b {
                                    let band_left = out
                                        .response
                                        .rect
                                        .left()
                                        .min(out.galley_pos.x);
                                    let band_right = out
                                        .response
                                        .rect
                                        .right()
                                        .max(out.galley_pos.x + out.galley.size().x);
                                    let shapes = render::selected_empty_row_bands(
                                        &out.galley,
                                        out.galley_pos,
                                        (a, b),
                                        band_left,
                                        band_right,
                                        theme.selection,
                                    );
                                    if !shapes.is_empty() {
                                        match code_scroll {
                                            Some((clip, _)) => {
                                                ui.painter()
                                                    .with_clip_rect(clip)
                                                    .add(egui::Shape::Vec(shapes));
                                            }
                                            None => {
                                                ui.painter().add(egui::Shape::Vec(shapes));
                                            }
                                        }
                                    }
                                }
                            }
                            // VS Code 风格的当前行高亮：从行号栏右侧铺到正文列右缘，
                            // 半透明垫在文字之下也不会影响阅读；编辑器失焦时仍然保留。
                            // 右缘只到正文列（不是整个编辑区），空文档里它才不会变成
                            // 一条紧贴工具条、横贯全屏的色带。
                            // 失焦后 TextEdit 不再返回 cursor_range，用上次记录的光标位置兜底。
                            // 跨块选区覆盖活动块时不画：它在槽位回填的选区底色之后绘制，
                            // 叠上去会把光标所在那一行的选区染深一档（accent 14 alpha），
                            // 造成「其它行一种蓝、某一行更深」的割裂效果。
                            let cross_sel_on_block = render::cross_sel_chars(
                                state.cross_sel,
                                idx,
                                block.plain().chars().count(),
                            )
                            .is_some();
                            if !cross_sel_on_block {
                                let caret_idx = cr
                                    .map(|r| r.primary.index.0)
                                    .unwrap_or_else(|| {
                                        state.last_cursor.min(active_buf.chars().count())
                                    });
                                let mut acc = 0usize;
                                let mut band: Option<(f32, f32)> = None;
                                for row in &out.galley.rows {
                                    let n = row.char_count_including_newline().0;
                                    if caret_idx < acc + n {
                                        band =
                                            Some((out.galley_pos.y + row.pos.y, row.row.size.y));
                                        break;
                                    }
                                    acc += n;
                                }
                                if band.is_none() {
                                    if let Some(row) = out.galley.rows.last() {
                                        band =
                                            Some((out.galley_pos.y + row.pos.y, row.row.size.y));
                                    }
                                }
                                // 空块的 galley 只有一条高度为 0 的空 row，
                                // 用编辑框实际高度兜底，光标停在空行时也能看到整行高亮。
                                let band = band.filter(|(_, h)| *h > 0.5).or_else(|| {
                                    let r = out.response.rect;
                                    (r.height() > 0.0).then_some((r.top(), r.height()))
                                });
                                if let Some((top, h)) = band {
                                    let left = clip.left() + gutter_w + pad;
                                    let right = (left + body_w).min(clip.right() - 4.0).max(left + 1.0);
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            egui::Pos2::new(left, top),
                                            egui::Pos2::new(right, top + h),
                                        ),
                                        0.0,
                                        theme.line_highlight(),
                                    );
                                }
                            }
                            let resp = out.response;
                            // 活动块（含空行）起拖由 text_response 的兜底分支接管：
                            // 拖出本块落到别的渲染态块时以光标为锚点建立跨块选区。
                            // 这里不再在按下帧预置选区，否则普通点击会残留。
                            if resp.changed() {
                                changed = true;
                            }
                            let len = active_buf.chars().count();
                            // 跨块选区的字符坐标以「所见文本」计，编辑态 galley 用的是
                            // 缓冲区原文（可能含 **、[](…) 等隐藏标记），需要换算。
                            let plain_text = block.plain();
                            let plain_len = plain_text.chars().count();
                            let selected_text_block = text_selection_block(block);
                            // 代码块同样能按字符定位（缓冲 == 所见文本 == 代码本身），
                            // 只是它不走 text_response，所以单独放行；它的下标换算必须
                            // 恒等：plain_char_index/buffer_char_range 会跳过换行符，
                            // 用在多行代码上会把锚点整体往上挪几行。
                            let code_block = line_selectable_block(block);
                            let char_addressable = selected_text_block || code_block;
                            let galley_to_plain =
                                |gi: usize| -> usize {
                                    if code_block {
                                        gi
                                    } else {
                                        render::plain_char_index(&out.galley, &plain_text, gi)
                                    }
                                };
                            // 跨块选区扫过活动块：补画选中底色（垫在文字下层，
                            // 槽位在 TextEdit 之前已预留），并按指针位置上报精确
                            // 终点字符。没有这一段，选区拖回活动块时就会断掉。
                            // 活动块的行带：横向从内容列左缘铺到可用宽度右缘，
                            // 纵向给 ±8px 容差（块间距里的按下也算落在本行）。
                            // 与渲染态 text_response 的行带口径一致，否则同一个
                            // 选区在活动块/渲染态块交界处会出现一边能拖一边不能拖、
                            // 高宽窄也不一样的断层。
                            let band_left = ui.min_rect().left().min(out.galley_pos.x);
                            let band_right = ui.max_rect().right().max(out.galley_pos.x + out.galley.size().x);
                            let band_hit = egui::Rect::from_min_max(
                                egui::pos2(band_left - 8.0, resp.response.rect.top() - 8.0),
                                egui::pos2(band_right, resp.response.rect.bottom() + 8.0),
                            );
                            // 终点延伸只认活动块自身的行高（横向仍铺满内容列），
                            // 块与块之间的空档交给下方统一的「最近块」兜底：
                            // 否则活动块 ±8px 的按下容差会把离下一块更近的空档
                            // 也抢成自己的行尾，拖到下一块上沿时选不到下一块。
                            let row_hit = egui::Rect::from_min_max(
                                egui::pos2(band_left - 8.0, resp.response.rect.top()),
                                egui::pos2(band_right, resp.response.rect.bottom()),
                            );
                            if char_addressable
                                && let Some((s0, e0)) = render::cross_sel_chars(
                                    state.cross_sel,
                                    idx,
                                    plain_len,
                                )
                            {
                                let range = if code_block {
                                    (s0, e0)
                                } else {
                                    render::buffer_char_range(&out.galley, &plain_text, (s0, e0))
                                };
                                // 活动块同样按行带铺色：左到内容列左缘、右到可用宽度
                                // 右缘，和渲染态块对齐，选区跨块时不会出现宽窄不一的断层。
                                // 代码编辑框画在不透明 panel 里，垫底的选区色会被面板盖住：
                                // 改成半透明叠在文字之上（与渲染态代码块同一口径）。
                                let (color, slot) = if code_block {
                                    (render::selection_overlay(theme), None)
                                } else {
                                    (theme.selection, active_sel_slot)
                                };
                                let shapes = render::selection_shapes(
                                    &out.galley,
                                    out.galley_pos,
                                    range,
                                    color,
                                    Some((band_left, band_right)),
                                );
                                if !shapes.is_empty() {
                                    match slot {
                                        Some(slot) => {
                                            ui.painter().set(slot, egui::Shape::Vec(shapes));
                                        }
                                        None => match code_scroll {
                                            // 非换行代码编辑区：选区高亮按内容视口裁剪，
                                            // 横向滚动时不会伸到面板外或盖住滚动条。
                                            Some((clip, _)) => {
                                                ui.painter()
                                                    .with_clip_rect(clip)
                                                    .add(egui::Shape::Vec(shapes));
                                            }
                                            None => {
                                                ui.painter().add(egui::Shape::Vec(shapes));
                                            }
                                        },
                                    }
                                }
                            }
                            if char_addressable
                                && state.cross_sel.is_some()
                                && ui.input(|i| i.pointer.primary_down())
                                && let Some(p) = ui.input(|i| i.pointer.interact_pos())
                                && row_hit.contains(p)
                            {
                                let ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
                                let ci = galley_to_plain(ci);
                                actions.push(Action::CrossDrag(idx, ci.min(plain_len), false));
                            }
                            if let Some(r) = cr {
                                let a = r.primary.index.0;
                                let b = r.secondary.index.0;
                                cursor_idx = a.min(len);
                                selection = if a == b {
                                    None
                                } else {
                                    Some((a.min(b).min(len), a.max(b).min(len)))
                                };
                            }
                            // 在编辑态块内按下鼠标 → 记下按下位置，作为从本块
                            // 拖出时的跨块选区锚点（否则锚点会变成拖出时已到行尾的光标）。
                            let pressed_now = ui
                                .input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
                            if pressed_now
                                // 用锁定的按下点，不用当前指针：按下帧里指针往往已经
                                // 微移了几像素（事件批处理），换算出的字符格就偏一个字。
                                && let Some(p) = ui
                                    .input(|i| i.pointer.press_origin())
                                    .or_else(|| ui.input(|i| i.pointer.interact_pos()))
                                // 按在行首标记/上下留白里也要记录锚点，否则会退回
                                // 上一次光标位置，拖出的选区就只覆盖「一部分」。
                                && band_hit.contains(p)
                            {
                                // 用点击位置直接在 galley 上映射字符：按下那一帧
                                // TextEdit 可能还没返回 cursor_range，cursor_idx
                                // 仍是初始值（行尾），会把锚点记错。
                                // 缓冲区下标 → 所见文本下标（跳过 ** 等隐藏标记）。
                                let (cell, caret) =
                                    render::press_cells(&out.galley, p - out.galley_pos);
                                state.press_hit = Some(PressHit {
                                    block: idx,
                                    cell: galley_to_plain(cell).min(plain_len),
                                    caret: galley_to_plain(caret).min(plain_len),
                                });
                            }
                            // 编辑态文本块内直接拖动也要建立跨块选区。此前活动块
                            // 完全依赖 TextEdit 原生选区，而标题（大字号、无自定义
                            // layouter）和含行内代码/加粗等隐藏标记的段落，原生选区
                            // 在这类 galley 上常常只定位光标、拖不出高亮（用户反馈
                            // 「点标题能动光标，拖却选不中」）。这里在按下锚点已记录、
                            // 且确认为拖动后，用所见文本坐标主动建立 cross_sel，
                            // 终点由上面的分支逐帧延伸，高亮由 selection_shapes 统一绘制。
                            if selected_text_block
                                && state.cross_sel.is_none()
                                && ui.input(|i| i.pointer.primary_down())
                                && ui.input(|i| i.pointer.is_decidedly_dragging())
                                && let Some(hit) = state.press_hit.filter(|h| h.block == idx)
                                && let Some(p) = ui.input(|i| i.pointer.interact_pos())
                                && band_hit.contains(p)
                            {
                                let buf_ci = out.galley.cursor_from_pos(p - out.galley_pos).index.0;
                                let ci = render::plain_char_index(&out.galley, &plain_text, buf_ci);
                                let ci = ci.min(plain_len);
                                // 起点用按下点所在的字符格、终点用当前指针；
                                // CrossDrag(start) 会让帧末聚合以锚点建选区，
                                // 随后再延伸终点。锚点要按方向把按下那个字算进来，
                                // 否则按在字符右半边时「第一个字」选不上。
                                actions.push(Action::CrossDrag(idx, hit.anchor(ci, plain_len), true));
                                actions.push(Action::CrossDrag(idx, ci, false));
                            }
                            // 格式按钮（加粗/斜体等）用完选区后，把文本框里存的
                            // 旧选区收敛成单点光标，不然那段文字会一直保持选中。
                            if let Some((bi, pos)) = state.caret_req
                                && bi == idx
                            {
                                state.caret_req = None;
                                let pos = pos.min(len);
                                let mut ts = out.state.clone();
                                ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(pos),
                                )));
                                ts.store(ui.ctx(), id);
                                cursor_idx = pos;
                                selection = None;
                                resp.request_focus();
                            }
                            if let Some(f) = state.focus_req {
                                if f == idx {
                                    resp.request_focus();
                                }
                            }
                            // 整行响应 = TextEdit ∪ 行首标记区：点复选框/圆点不算
                            // 「点在空白」，否则空白点击会把活动块切到文档末尾。
                            resp.response.union(row_resp)
                        } else {
                            let mut env = RenderEnv {
                                theme,
                                ctx,
                                images,
                                base_dir,
                                outline,
                                actions,
                                max_width: page_w,
                                cross_sel: state.cross_sel,
                                folded: &state.folded,
                                group_tab: state.group_tab(idx),
                                code_wrap: state.code_wrap,
                            };
                            render::render_block(ui, idx, block, &mut env, focus_mode)
                        };
                        // 非文本块的选区叠加层：必须画在块内容之后（面板底色会盖住
                        // 画在前面的形状），半透明所以不影响阅读。
                        if let Some(color) = sel_overlay {
                            if resp.rect.is_positive() {
                                ui.painter().rect_filled(resp.rect.expand(1.0), 3.0, color);
                            }
                        }
                        // 非文本块也参与跨块拖选：指针拖到它上面时把选区端点延伸进来。
                        // 这类块没有可映射的字符位置，按「整块」计——向下拖取块尾、
                        // 向上拖取块首，保证选区能跨过代码块/图表/图片继续延伸。
                        // 本块自己已经上报过精确端点时（代码块里拖代码、表格里拖单元格）跳过。
                        let drag_reported = actions[action_start..].iter().any(|a| {
                            matches!(a,
                                Action::CrossDrag(i, _, _) | Action::TableDrag(i, Some(_)) if *i == idx
                            )
                        });
                        if !text_selection_block(block)
                            && !drag_reported
                            && resp.rect.is_positive()
                            // 展开的代码块且锚点就在本块的字符上：指针暂时飘到功能栏
                            // 或面板里没有文字的位置时，宁可让端点停在最后一次落点，
                            // 也不能改取「块首/块尾」——那正是「选一行变成选中整块」。
                            // 真正拖出本块矩形时由后面的按行兜底继续跨块延伸。
                            && !(line_selectable_block(block)
                                && !state.folded.contains(&idx)
                                && state.cross_sel.is_some_and(|(a, ..)| a == idx))
                        {
                            let over = drag_pos.is_some_and(|p| resp.rect.contains(p));
                            let down = ctx.input(|i| i.pointer.primary_down());
                            let dragging = ctx.input(|i| i.pointer.is_decidedly_dragging());
                            let len = block.plain().chars().count();
                            if over && down && press_in_editor {
                                // 已有选区：把端点延伸进本块（向下取块尾、向上取块首）。
                                if let Some((a, _, _, _)) = state.cross_sel {
                                    actions.push(Action::CrossDrag(
                                        idx,
                                        if idx >= a { len } else { 0 },
                                        false,
                                    ));
                                } else if let Some(hit) = state.press_hit {
                                    // 从活动块（TextEdit）里拖出来：以按下点为锚点，
                                    // 终点按本块在锚点下方/上方取块首/块尾。
                                    // 按下点就在本块内时不处理，避免抢走 TextEdit
                                    // 自己的拖选（代码块里选一段代码）。
                                    if hit.block != idx {
                                        actions.push(Action::ShiftClick(
                                            idx,
                                            if idx >= hit.block { len } else { 0 },
                                        ));
                                    }
                                } else if !editing && in_viewport && dragging {
                                    // 在渲染态非文本块上起拖：整块作为锚点。
                                    // 必须核对「按下点」在本块内，而不是当前指针：
                                    // 从块间留白起拖时，指针第一段路往往正好扫过空行块，
                                    // 用当前指针会把锚点抢到空行上，漏掉上方文字块。
                                    let over_press = ctx
                                        .input(|i| i.pointer.press_origin())
                                        .is_some_and(|p| resp.rect.contains(p));
                                    if over_press {
                                        actions.push(Action::CrossDrag(idx, 0, true));
                                    }
                                }
                            }
                        }
                        // 行号：画在编辑区最左侧固定 70px 行号栏内，右缘固定缩进，
                        // 不随窗口宽度（版心居中）或模式移动。
                        if show_line_numbers {
                            let num_x = viewport_left + gutter_w - gutter_pad;
                            if num_x - theme.body > ui.clip_rect().left() {
                                ui.painter().text(
                                    egui::Pos2::new(num_x, resp.rect.top() + theme.body * 0.5),
                                    egui::Align2::RIGHT_CENTER,
                                    &line_nos[k].to_string(),
                                    egui::FontId::proportional(theme.body),
                                    theme.dim.gamma_multiply(0.75),
                                );
                            }
                        }
                        if resp.rect.is_positive() {
                            let rect_for_list = fold_h_card.map(|(c, _)| c).unwrap_or(resp.rect);
                            block_rects.push((idx, rect_for_list));
                            if let Some(level) = quote_level_of(block) {
                                // 渲染态 resp 是文字/面板矩形（竖线在左侧 11px 处）；
                                // 编辑态 resp 是整条横向区域（文字前留了缩进 + 11px）。
                                let x = if editing {
                                    resp.rect.left() + level.min(4) as f32 * 8.0
                                } else {
                                    resp.rect.left() - 11.0
                                };
                                quote_bars.push((
                                    idx,
                                    egui::Rect::from_min_max(
                                        egui::pos2(x, resp.rect.top()),
                                        egui::pos2(x + 3.0, resp.rect.bottom()),
                                    ),
                                ));
                            }
                        }
                        if let Some((card, open_view)) = fold_h_card {
                            let ptr = ctx.input(|i| i.pointer.hover_pos());
                            let hovered = card.intersects(ui.clip_rect())
                                && ui.clip_rect().contains(ptr.unwrap_or(egui::Pos2::ZERO))
                                && ptr.is_some_and(|pt| card.contains(pt));
                            body_fold::paint_fold_card_chevron(
                                ui.painter(),
                                card,
                                theme,
                                if open_view { 1.0 } else { 0.0 },
                                hovered,
                            );
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                        }
                        if resp.clicked() && fold_h_card.is_none() {
                            new_active = Some(idx);
                            state.clicked = true;
                            state.editor_clicked = true;
                            // 点击进入编辑：清除跨块选区（拖选才产生它）
                            if state.cross_sel.is_some() {
                                state.cross_sel = None;
                            }
                        }
                        if is_active {
                            active_rect = Some(resp.rect);
                            if !editing {
                                state.sel = None;
                            }
                        }
                            if quote_run {
                                ui.add_space(1.0);
                            } else if matches!(block, Block::Paragraph { .. })
                                && blocks
                                    .get(idx + 1..)
                                    .and_then(|rest| {
                                        rest.iter().find(|b| !matches!(b, Block::Blank { .. }))
                                    })
                                    .is_some_and(|b| matches!(b, Block::Paragraph { .. }))
                            {
                                // 普通段落接普通段落：用「设置 → 段落」里的段落间距。
                                ui.add_space(theme.paragraph.spacing.max(0.0));
                            } else {
                                ui.add_space(if compact { 1.0 } else { 6.0 });
                            }
                            // 本块这一帧实际推进了多少（含块后间距），回写排版表；
                            // 下一帧的可见区间与滚动条长度都靠它。
                            ui.cursor().min.y - band.min.y
                        })
                        .inner;
                        measured.push((idx, adv));
                        y += adv;
                    }
                    // 实测高度统一回写：放在循环之外，避免和循环体内对 state 的借用打架。
                    // 行数顺带算准（只算可见块），行号表因此无需整篇重扫。
                    for (idx, adv) in measured {
                        let lines = blocks
                            .get(idx)
                            .map(|b| b.source().split('\n').count() as u32)
                            .unwrap_or(1);
                        state.layout.measure(idx, adv, lines);
                    }
                    // 空白编辑区的空行小圆点标记：贴在「最新空行」左侧，不跟随光标。
                    // 即使鼠标点了上一行让 active 移走，标记仍停留在最新空行上。
                    if !state.blank_marker_hidden
                        && let Some(m) = state.blank_marker
                        && blocks.get(m).is_some_and(|b| {
                            matches!(b, Block::Blank { .. } | Block::Paragraph { .. })
                                && b.plain().trim().is_empty()
                        })
                        && let Some(&(_, rect)) =
                            block_rects.iter().find(|(i, _)| *i == m)
                    {
                        let view_clip = ui.clip_rect();
                        let body_left = view_clip.left() + gutter_w + pad;
                        let cx = (body_left - 11.0).max(view_clip.left() + 5.0);
                        let cy = rect.center().y;
                        let center = egui::Pos2::new(cx, cy);
                        // 用应用主题的紫色主色（#6366f1 系），不要用默认 VS Code 蓝色 accent。
                        let a = render::table_palette(theme).primary;
                        ui.painter().circle_filled(
                            center,
                            5.5,
                            egui::Color32::from_rgba_unmultiplied(
                                a.r(), a.g(), a.b(), 36,
                            ),
                        );
                        ui.painter().circle_filled(center, 2.6, a);
                    }
                    // 连续引用的竖线要连成一条：egui 会在相邻块之间自动留
                    // item_spacing，单块各自的竖线在块间距处会断开。这里用同色
                    // 小矩形把相邻两个引用块竖线之间的空隙补上。
                    for pair in quote_bars.windows(2) {
                        let ((i, a), (j, b)) = (pair[0], pair[1]);
                        if j != i + 1 {
                            continue;
                        }
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(a.left(), a.bottom()),
                                egui::pos2(a.left() + 3.0, b.top() + 1.0),
                            ),
                            0.0,
                            theme.accent,
                        );
                    }
                });
            });
            // 只在「本帧真的在输入」时跟随滚动。若每帧都检查，用户用滚轮滚开
            // 会被立刻拉回活动块，表现就是滚轮失效、来回跳。
            if !state.read_only && changed {
                if let Some(r) = active_rect {
                    if !ui.clip_rect().contains_rect(r) {
                        ui.scroll_to_rect(r, None);
                    }
                }
            }
            // 打字机模式只在光标移动时居中。以前每帧都强制 scroll_to_rect，
            // 会把用户用滚轮翻到的位置立刻拉回去，表现就是「滚轮滚不动」。
            if typewriter && !state.read_only && cursor_idx != state.last_cursor {
                if let Some(r) = active_rect {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
            }
            // 大纲 / TOC / 新建块等显式跳转请求。必须 take()：
            // 之前只写不读，所以点大纲标题完全不会滚动。
            if state.scroll_req.take().is_some() {
                if let Some(r) = active_rect {
                    // 换行/新建块只做「最小滚动」：上面的文字保持不动，只有超出视口才滚。
                    let align = if state.scroll_top {
                        Some(egui::Align::TOP)
                    } else {
                        None
                    };
                    ui.scroll_to_rect(r, align);
                }
                state.scroll_top = false;
            }

            #[cfg(any(test, feature = "test-support"))]
            {
                // 测试基准：本帧各块真实矩形（含表格面板、代码块功能栏这类
                // 比文字大了一圈的块），供「拖拽网格」用例判定归属块。
                state.last_block_rects = block_rects
                    .iter()
                    .map(|(i, r)| (*i, (r.left(), r.top(), r.right(), r.bottom())))
                    .collect();
            }
            let pointer_down = ctx.input(|i| i.pointer.primary_down());
            let dragging = ctx.input(|i| i.pointer.is_decidedly_dragging());
            // 按下点必须在编辑区里：按在工具条 / 菜单上时不能延伸正文选区。
            let press_in_editor = ctx
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| ui.clip_rect().expand2(egui::vec2(48.0, 8.0)).contains(p));
            // 与块内拖选一致：指针甩出视口时钳到边缘，越界也能持续延伸选区。
            let clip = ui.clip_rect();
            let drag_pointer = ctx.input(|i| i.pointer.interact_pos()).map(|p| {
                if clip.contains(p) {
                    p
                } else {
                    egui::Pos2::new(p.x, p.y.clamp(clip.top() + 1.0, clip.bottom() - 1.0))
                }
            });
            let over_active_edit = block_rects
                .iter()
                .any(|(i, r)| *i == active && drag_pointer.is_some_and(|p| r.contains(p)));
            let plain_len = |i: usize| -> usize {
                doc.blocks
                    .get(i)
                    .map(|b| b.plain().chars().count())
                    .unwrap_or(0)
            };
            // 两张矩形表只在真正拖拽的这一帧才构造：静置、滚动、敲字帧不分配
            // （1000 万字实测静置一帧约 1.8 ms，不能被每帧的向量化挤掉）。
            let drag_happening = pointer_down && dragging && press_in_editor;
            // 矩形表含空白行：指针停在空行上时，选区落到该空行（锚点仍由文字块/
            // 按下块决定，不会缩成零长度），与逐行选择的用户预期一致。
            // 注意不要把空白行从候选里剔掉——旧做法因此把端点停在上一个块，
            // 表现为「拖到一半只选中一部分」。
            let all_rects: Vec<(usize, egui::Rect)> = if drag_happening {
                block_rects.iter().copied().collect()
            } else {
                Vec::new()
            };
            // 指针压在哪个块上：先按矩形精确命中，再放宽到「同一行带内、左右各 24px」。
            // 表格单元、代码块功能栏、图片预览这些子控件自己不接拖拽事件，
            // 只能在这里按块归属兜住，否则按下它们时选区会退回上一次光标所在块。
            let owner_of = |p: egui::Pos2| -> Option<usize> {
                all_rects
                    .iter()
                    .find(|(_, r)| r.contains(p))
                    .map(|(i, _)| *i)
                    .or_else(|| {
                        all_rects
                            .iter()
                            .filter(|(_, r)| p.y >= r.top() - 3.0 && p.y <= r.bottom() + 3.0)
                            .filter(|(_, r)| p.x >= r.left() - 24.0 && p.x <= r.right() + 24.0)
                            .min_by_key(|(_, r)| {
                                ((p.x - (r.left() + r.right()) * 0.5).abs() * 1000.0) as i32
                            })
                            .map(|(i, _)| *i)
                    })
            };
            // 按下点落在「块内子控件不吃拖拽事件」的原子块（表格单元、代码块功能栏、图片预览）上时，
            // 渲染层这一帧不上报锚点；不先补锚，聚合里 ShiftClick 的「无选区」分支会拿上一次光标当锚点，
            // 表现为「从表格起拖，表格和它前面的内容整块漏掉」。
            // 展开的代码块不在其列：它自己按字符报锚点（渲染态走代码区、编辑态走
            // press_hit），这里再补一个「块首」锚点会把精确落点抹成 0。
            if drag_happening && state.cross_sel.is_none() {
                let press_atomic_owner = ctx
                    .input(|i| i.pointer.press_origin())
                    .and_then(owner_of)
                    .filter(|o| {
                        doc.blocks.get(*o).is_some_and(|b| {
                            !matches!(b, Block::Blank { .. })
                                && !text_selection_block(b)
                                && (!line_selectable_block(b) || state.folded.contains(o))
                        })
                    })
                    // 按下点落在表格单元格里（编辑态）：这一帧起就在按单元格选，
                    // 不能再补「块首」锚点，否则下一帧的互斥判定会把单元格选区清掉。
                    .filter(|o| state.table_drag_from.is_none_or(|(b, ..)| b != *o));
                if let Some(o) = press_atomic_owner {
                    state.cross_sel = Some((o, 0, o, 0));
                    // 与 CrossDrag(start) 一致：开始跨块选区时放弃 TextEdit 焦点。
                    if let Some(fid) = ctx.memory(|m| m.focused()) {
                        ctx.memory_mut(|m| m.surrender_focus(fid));
                    }
                }
            }
            // 按下点落在块间留白（更大段距 / 空行两侧的空白）时，各文本块的
            // 行带容差都够不着它，本帧不会上报 PressCell / CrossDrag。
            // 此时按锁定按下点就近选锚点：空白上方的文字块取块尾，下方取块首，
            // 与拖选终点兜底同一口径；否则从留白起拖永远建立不了选区。
            let has_press_report = actions.iter().any(|a| {
                matches!(
                    a,
                    Action::PressCell(..)
                        | Action::CrossDrag(..)
                        | Action::TableDrag(..)
                        | Action::ShiftClick(..)
                )
            });
            if drag_happening
                && state.cross_sel.is_none()
                && state.press_hit.is_none()
                && !has_press_report
                && !over_active_edit
                && let Some(po) = ctx.input(|i| i.pointer.press_origin())
            {
                let anchor_at_press = if let Some((i, _)) =
                    all_rects.iter().find(|(_, r)| r.contains(po))
                {
                    Some((*i, 0))
                } else if let Some((i, _)) = all_rects
                    .iter()
                    .filter(|(i, r)| {
                        !matches!(doc.blocks.get(*i), Some(Block::Blank { .. }))
                            && po.y >= r.top()
                            && po.y <= r.bottom()
                            && po.x >= r.left() - 24.0
                            && po.x <= r.right() + 24.0
                    })
                    .min_by_key(|(_, r)| ((po.x - (r.left() + r.right()) * 0.5).abs() * 1000.0) as i32)
                {
                    // 竖直方向确实落在该块行高内、只是横向偏出左右 24px
                    // （例如贴着代码面板右缘外侧按下）：仍归属该块，锚点取块首。
                    // 块间空隙不能靠按下容差抢锚点，仍走下方最近块逻辑。
                    Some((*i, 0))
                } else {
                    // 空行本身在留白里只占一条窄带，不能因为中点落进空行
                    // 就把锚点缩到空行上；按视觉上的整段文字就近归属。
                    let near = all_rects.iter().filter(|(i, _)| {
                        !matches!(doc.blocks.get(*i), Some(Block::Blank { .. }))
                    });
                    let above = near
                        .clone()
                        .filter(|(_, r)| r.bottom() <= po.y)
                        .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
                    let below = near
                        .clone()
                        .filter(|(_, r)| r.top() >= po.y)
                        .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
                    match (above, below) {
                        (Some(a), Some(b)) => {
                            if po.y - a.1.bottom() <= b.1.top() - po.y {
                                Some((a.0, plain_len(a.0)))
                            } else {
                                Some((b.0, 0))
                            }
                        }
                        (Some(a), None) => Some((a.0, plain_len(a.0))),
                        (None, Some(b)) => Some((b.0, 0)),
                        (None, None) => None,
                    }
                };
                if let Some((ai, ac)) = anchor_at_press {
                    state.cross_sel = Some((ai, ac, ai, ac));
                    if let Some(fid) = ctx.memory(|m| m.focused()) {
                        ctx.memory_mut(|m| m.surrender_focus(fid));
                    }
                }
            }

            // 跨块拖选聚合：渲染态块上报的 CrossDrag 在这里聚成全局选区，
            // 并从 actions 中移除（app 层无需关心）。拖选开始时放弃编辑态
            // 焦点，否则活动块的 TextEdit 会抢先消费键盘输入。
            // 双击选词 / 三击选整段 / Shift+点击扩选 也在此聚成 cross_sel。
            let press_origin_for_press_hit = ctx.input(|i| i.pointer.press_origin());
            let mut cross_drag_reported = false;
            actions.retain(|a| match a {
                // 按下点落在哪个字符格：先记下，下面 CrossDrag 建选区时用它算锚点。
                Action::PressCell(i, cell, caret) => {
                    // 相邻块行带边距重叠时可能同帧上报多个 PressCell：按锁定按下点到
                    // 块矩形的距离保留真正所属的那一块，避免按下点被邻块抢写。
                    let candidate = PressHit {
                        block: *i,
                        cell: *cell,
                        caret: *caret,
                    };
                    let keep_candidate = match (state.press_hit, press_origin_for_press_hit) {
                        (Some(prev), Some(po)) if prev.block != candidate.block => {
                            let dist = |bi: usize| {
                                all_rects
                                    .iter()
                                    .find(|(bi2, _)| *bi2 == bi)
                                    .map(|(_, r)| {
                                        let dx = (r.left() - po.x).max(po.x - r.right()).max(0.0);
                                        let dy = (r.top() - po.y).max(po.y - r.bottom()).max(0.0);
                                        dx * dx + dy * dy
                                    })
                                    .unwrap_or(f32::INFINITY)
                            };
                            dist(candidate.block) < dist(prev.block)
                        }
                        (None, _) => true,
                        _ => true,
                    };
                    if keep_candidate {
                        state.press_hit = Some(candidate);
                    }
                    false
                }
                Action::CrossDrag(i, c, start) => {
                    cross_drag_reported = true;
                    if *start {
                        state.cross_sel = Some((*i, *c, *i, *c));
                        if let Some(fid) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(fid));
                        }
                    } else if let Some(sel @ (a, ..)) = state.cross_sel {
                        // 起拖后锚点按方向补正一次：按下那帧只能记下最近的插入
                        // 点，按在字符右半边时按下那个字会漏在选区外（见
                        // `correct_anchor`）。有了长度之后锚点冻住，往回拖不能
                        // 跟着收。
                        let anchor = correct_anchor(sel, state, (*i, *c), plain_len);
                        state.cross_sel = Some((a, anchor, *i, *c));
                    }
                    false
                }
                // 表格内拖选：Some = 只选中经过的单元格（跨块选区让位）；
                // None = 指针已拖出表格，清除单元格选区，整块端点由同帧的
                // CrossDrag / 越界兜底负责。
                Action::TableDrag(i, range) => {
                    match range {
                        Some((a, b)) => {
                            state.table_sel = Some((*i, *a, *b));
                            state.cross_sel = None;
                            if let Some(fid) = ctx.memory(|m| m.focused()) {
                                ctx.memory_mut(|m| m.surrender_focus(fid));
                            }
                        }
                        None => state.table_sel = None,
                    }
                    false
                }
                // 双击选词：把跨块选区直接设成词区间
                Action::WordSel(i, a, z) => {
                    state.press_hit = None;
                    state.cross_sel = Some((*i, *a, *i, *z));
                    false
                }
                // 三击选中整块（整行/整段）
                Action::BlockSel(i) => {
                    state.press_hit = None;
                    let len = doc
                        .blocks
                        .get(*i)
                        .map(|b| b.plain().chars().count())
                        .unwrap_or(0);
                    state.cross_sel = Some((*i, 0, *i, len));
                    false
                }
                // Shift+点击：有选区时保持锚点、把终点移到点击处；
                // 无选区时从光标（活动块 + 光标字符）选到点击处
                Action::ShiftClick(i, c) => {
                    if state.cross_sel.is_some() {
                        // 已有选区：保持锚点、把终点移到点击/拖到的地方。锚点还
                        // 是零长度时同样按方向补正——按下后指针一跳就进了邻块，
                        // 块内那条逐帧上报根本没机会跑（见 `correct_anchor`）。
                        let sel = state.cross_sel.unwrap_or((*i, *c, *i, *c));
                        let a = sel.0;
                        let anchor = correct_anchor(sel, state, (*i, *c), plain_len);
                        state.cross_sel = Some((a, anchor, *i, *c));
                    } else {
                        let buf_len = doc
                            .blocks
                            .get(active)
                            .map(|b| b.plain().chars().count())
                            .unwrap_or(0);
                        // 优先用「按下鼠标时的位置」当锚点（从编辑态段落拖出的场景），
                        // 没有记录时退回当前光标。锚点按拖动方向取按下那个字的
                        // 左界/右界，否则按在字符右半边时起始那个字会漏选。
                        let anchor = state
                            .press_hit
                            .filter(|h| h.block == active)
                            .map(|h| h.anchor_for(*i, *c, buf_len))
                            .unwrap_or_else(|| state.last_cursor.min(buf_len));
                        state.cross_sel = Some((active, anchor, *i, *c));
                        // 从编辑态的 TextEdit 里拖出来时，放弃它的焦点，
                        // 否则 TextEdit 会继续吃键盘/拖拽、和跨块选区打架。
                        if let Some(fid) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(fid));
                        }
                    }
                    false
                }
                _ => true,
            });
            // 拖选端点兜底：指针落在块与块之间的空档、正文上下方的空白，
            // 或者列表圆点/复选框这类块内留白时，没有任何块上报 CrossDrag，
            // 选区就会停在最后一个命中块（用户反馈的「拖到底选不全」）。
            // 这里按指针的竖直位置补一个端点：向下拖取块尾、向上拖取块首，
            // 拖到正文下方即选中到文档末尾。
            if pointer_down
                && dragging
                && press_in_editor
                && !cross_drag_reported
                && (state.cross_sel.is_some() || state.press_hit.is_some())
                && !(state.cross_sel.is_none() && over_active_edit)
                && let Some(p) = drag_pointer
            {
                let buf_len = doc
                    .blocks
                    .get(active)
                    .map(|b| b.plain().chars().count())
                    .unwrap_or(0);
                let anchor_block = state
                    .cross_sel
                    .map(|(a, ..)| a)
                    .or_else(|| state.press_hit.map(|h| h.block))
                    .unwrap_or(active);
                let endpoint_at = |i: usize| (i, if i >= anchor_block { plain_len(i) } else { 0 });
                // 指针竖直方向压在某个块上（哪怕 x 在标记/留白区）→ 取该块端点。
                // 候选含空白行：指针停在空行上时选区就落到那一行（锚点仍是文字块，
                // 不会缩成零长度），与逐行选择的用户预期一致。
                let mut endpoint = all_rects
                    .iter()
                    .find(|(_, r)| p.y >= r.top() && p.y <= r.bottom())
                    .map(|(i, _)| endpoint_at(*i));
                // 在块与块的空档里：取竖直距离最近的一块，上方取块尾、下方取块首；
                // 正文上方没有任何块时取第一块块首。
                if endpoint.is_none() {
                    let above = all_rects
                        .iter()
                        .filter(|(_, r)| r.bottom() <= p.y)
                        .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
                    let below = all_rects
                        .iter()
                        .filter(|(_, r)| r.top() >= p.y)
                        .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
                    endpoint = match (above, below) {
                        (Some(a), Some(b)) => {
                            if p.y - a.1.bottom() <= b.1.top() - p.y {
                                Some(endpoint_at(a.0))
                            } else {
                                Some((b.0, 0))
                            }
                        }
                        (Some(a), None) => Some(endpoint_at(a.0)),
                        (None, Some(b)) => Some((b.0, 0)),
                        (None, None) => None,
                    };
                }
                // 端点又落回锚点所在的展开代码块、且指针还在它的矩形里（功能栏、
                // 面板留白这些没有字符的位置）：这一步不做改动，保留上一次的精确端点。
                // 拖出该块矩形时指针落在邻块或空档，仍然照常跨块延伸。
                if endpoint.is_some_and(|(ei, _)| {
                    ei == anchor_block
                        && doc.blocks.get(ei).is_some_and(|b| {
                            line_selectable_block(b) && !state.folded.contains(&ei)
                        })
                        && all_rects.iter().any(|(i, r)| *i == ei && r.contains(p))
                }) {
                    endpoint = None;
                }
                if let Some((ei, ec)) = endpoint {
                    let anchor_char = match state.cross_sel {
                        Some(sel) => correct_anchor(sel, state, (ei, ec), plain_len),
                        None => state
                            .press_hit
                            .filter(|h| h.block == anchor_block)
                            .map(|h| h.anchor_for(ei, ec, plain_len(anchor_block)))
                            .unwrap_or_else(|| state.last_cursor.min(buf_len)),
                    };
                    let anchor = (anchor_block, anchor_char);
                    if state.cross_sel.is_none() {
                        // 和 ShiftClick 分支一致：开始跨块选区时放弃 TextEdit 焦点。
                        if let Some(fid) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(fid));
                        }
                    }
                    state.cross_sel = Some((anchor.0, anchor.1, ei, ec));
                }
            }
            // 拖选越界自动滚动：按住左键拖到编辑区可视范围之外时，
            // 按超出距离持续滚动，选区随之延伸（Typora / VS Code 行为）。
            // 指针停住不动时系统不再送鼠标事件，必须主动请求重绘，
            // 否则只会滚一帧就停住（用户反馈的「拖到底不会继续滚」）。
            // 用 scroll_to_rect 而不是 scroll_with_delta：后者的位移在
            // ScrollArea 里不会生效（实测 offset 始终为 0）。
            // press_hit 也要算进来：在活动段落（TextEdit）里一直往下拖、
            // 段落本身比视口高时还没有跨块选区，但同样应该自动滚动。
            // 本次按下必须落在编辑区内：点工具条时指针在编辑区上方，
            // 若只凭遗留的 cross_sel 就按指针位置滚，正文会被向上拽一截
            // （用户看到的就是「点下划线，滚动条往上跳」）。
            let press_in_editor = ctx
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| ui.clip_rect().contains(p));
            if press_in_editor
                && (state.cross_sel.is_some() || state.press_hit.is_some())
                && ctx.input(|i| i.pointer.primary_down())
                && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
            {
                let view = ui.clip_rect();
                let (overflow, below) = if p.y > view.bottom() {
                    (p.y - view.bottom(), true)
                } else if p.y < view.top() {
                    (view.top() - p.y, false)
                } else {
                    (0.0, false)
                };
                if overflow > 0.0 {
                    // 越界越远滚得越快。
                    let step = (overflow * 0.6).clamp(3.0, 40.0);
                    let y = if below {
                        view.bottom() + step
                    } else {
                        view.top() - step
                    };
                    // 在视口边缘外放一个 1px 的虚拟目标，让 ScrollArea 把内容滚过去。
                    let target =
                        egui::Rect::from_min_size(egui::pos2(view.left(), y), egui::vec2(1.0, 1.0));
                    ui.scroll_to_rect_animation(target, None, egui::style::ScrollAnimation::none());
                    ctx.request_repaint();
                }
            }
        });

    // 记下本帧的实际滚动偏移：排版表只有内容坐标，视口位置只有这里知道。
    state.scroll_offset = scroll_out.state.offset().y;
    state.scroll_content_h = scroll_out.content_size.y;
    state.scroll_viewport_h = scroll_out.inner_rect.height();
    // 用户拖滚动条 / 内容不足一屏把目标夹掉时，实际偏移会和动画期望对不上：停止动画。
    state.settle_scroll_anim(anim_y);
    note_scrollbar_offset(state, scroll_out.state.offset(), now);
    let scrollbar_alpha = scrollbar_opacity(state, now, ctx);
    let vbar = scroll_out.content_size.y > scroll_out.inner_rect.height() + 0.5;

    // ---------------- 悬浮滚动条上的滑块与光标位置标记 ----------------
    // 位置取自排版表，不取本帧画出来的块矩形：锚点本来就是表算的，两者一致，
    // 而活动块被滚出视口时表是唯一还说得清它在哪儿的东西（它仍为键盘而排版）。
    // 内容不超出一屏、或滚动条已淡出时不画；隐藏时它不占宽度也不拦截点击。
    if active < doc.blocks.len() && vbar && scrollbar_alpha > 0.0 {
        let caret_y = state.layout.top(active) + state.layout.height_of(active) * 0.5;
        paint_scrollbar_marks(
            ui,
            theme,
            scroll_out.inner_rect,
            scroll_out.content_size.y,
            scroll_out.state.offset().y,
            caret_y,
            scrollbar_alpha,
        );
    }

    // 空白点击判定：不依赖哪个控件抢到这次点击，直接看指针落点。
    // 条件：在编辑区范围内、不在任何块（含块里的链接/按钮）上、且事件归属
    // 编辑区这一层（弹窗/对话框盖在上面时不算）。滚动条那一条也要排除。
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let primary_clicked = ctx.input(|i| i.pointer.primary_clicked());
    // 悬浮层（角落跳转按钮）覆盖的区域：几何判定要避开，避免「点按钮」同时被当成点正文空白。
    let guard = state.pointer_guard;
    let on_guard = |p: egui::Pos2| guard.is_some_and(|g| g.contains(p));
    let bar_zone = if vbar && scrollbar_alpha > 0.0 {
        scroll_bar_zone(ui, scroll_out.inner_rect)
    } else {
        egui::Rect::NOTHING
    };
    let blank_pos = pointer.filter(|p| {
        ui.max_rect().contains(*p)
            && !on_guard(*p)
            && !bar_zone.contains(*p)
            && !block_rects.iter().any(|(_, r)| r.contains(*p))
            && ctx
                .layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    // 已存在但还没被点亮的空行（Block::Blank）：它没有编辑控件，点击矩形内部
    // 同样不能吞掉事件。按空白处理并激活这一行本身，而不是甩到文档最后。
    let blank_block_pos = pointer
        .filter(|p| {
            ui.max_rect().contains(*p)
                && !on_guard(*p)
                && !bar_zone.contains(*p)
                && ctx
                    .layer_id_at(*p)
                    .is_none_or(|layer| layer == ui.layer_id())
        })
        .and_then(|p| {
            block_rects
                .iter()
                .find(|(i, r)| {
                    doc.blocks
                        .get(*i)
                        .is_some_and(|b| matches!(b, Block::Blank { .. }))
                        && r.contains(p)
                })
                .map(|(i, _)| *i)
        });
    // bg 是兜底：极端情况下拿不到指针坐标，但底层热区仍然命中了。
    // bg 是整块编辑区的兜底热区：点在代码块功能栏/分隔线/列表圆点等块内留白时，
    // 没有具体控件消费点击，bg 就会命中。这类点击必须排除，否则会被当成
    // 「点空白」把光标甩到文档末尾（用户反馈的「代码块里没法写代码」）。
    let bg_blank =
        bg.clicked() && pointer.is_none_or(|p| !block_rects.iter().any(|(_, r)| r.contains(p)));
    let blank_clicked =
        (primary_clicked && (blank_pos.is_some() || blank_block_pos.is_some())) || bg_blank;

    // 编辑区右键：记录弹出位置，由 app 层统一绘制上下文菜单。
    //
    // 不再要求落点必须「绕开块矩形」。块矩形通常是整行宽度，段落右侧的
    // 视觉留白也在矩形内，之前的严格判断会表现为「有时能弹、有时不能弹」。
    // 现在只要右键落在编辑区可见范围、不压在滚动条上、且事件归属编辑区
    // 这一层，就打开菜单；块内按钮/链接仍会优先处理自己的右键。
    let right_click_pos = pointer.filter(|p| {
        (ui.max_rect().contains(*p) || ui.clip_rect().contains(*p))
            && !on_guard(*p)
            && !bar_zone.contains(*p)
            && ctx
                .layer_id_at(*p)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    if !state.read_only
        && ctx.input(|i| i.pointer.secondary_clicked())
        && let Some(p) = right_click_pos
    {
        state.context_menu = Some(p);
    }

    if !state.read_only {
        let prev_cursor = state.last_cursor;
        let prev_sel = state.sel;
        state.last_cursor = cursor_idx;
        state.sel = selection;
        // 工具条在编辑区之前绘制，光标/选区本帧变了就立刻排下一帧，
        // 否则格式激活态要等到下一次输入或光标闪烁才跟着变。
        if state.last_cursor != prev_cursor || state.sel != prev_sel {
            ctx.request_repaint();
        }
        if let Some((a, z)) = selection {
            state.last_sel = Some((active, a, z));
        }
    }
    if std::env::var("MARKD_TRACE_FOCUS").is_ok() {
        eprintln!(
            "[focus] req={:?} focused={:?} editing_block={} active={}",
            state.focus_req,
            ctx.memory(|m| m.focused()),
            !state.read_only,
            active
        );
    }
    state.focus_req = None;

    // 点在编辑区空白处：重新聚焦并把光标放回去。
    // - 新建文档只有一个块：无论点多少次，光标都回到第一行闪烁（caret 0）。
    // - 多块文档：聚焦离落点最近的块；点在正文下方时放到最后一块末尾，方便继续写。
    // 这一步要放在 `focus_req = None` 之后，否则请求会被同一帧清掉，
    // 下一帧 TextEdit 拿不到焦点，光标依旧不闪。
    // 「折叠正文」标题卡片点击：直接用绘制卡片所用的同一矩形（已写入 block_rects）
    // 做一次权威几何命中，避免在标题 Label 上叠第二套 interact 控件时发生命中错配。
    if state.body_fold.titles_only
        && primary_clicked
        && let Some(p) = pointer.filter(|p| !on_guard(*p))
        && let Some(&(h_idx, _)) = block_rects.iter().find(|(idx, r)| {
            *idx < doc.blocks.len() && body_fold::is_heading(&doc.blocks[*idx]) && r.contains(p)
        })
    {
        if state.body_fold.toggle_section(h_idx, &doc.blocks, now) {
            state.cross_sel = None;
            state.sel = None;
            ctx.request_repaint();
        }
    }

    if blank_clicked {
        state.editor_clicked = true;
        // 可复用的空行：已有 Blank 块 / 空段落，不需要再插一块。
        let reusable_empty = |blocks: &[Block], i: usize| {
            matches!(blocks.get(i), Some(Block::Blank { .. }))
                || matches!(
                    blocks.get(i),
                    Some(Block::Paragraph { content, .. }) if content.is_empty()
                )
        };
        let mut target: Option<usize> = blank_block_pos;
        let mut insert_before: Option<usize> = None;
        let mut insert_after: Option<usize> = None;
        if target.is_none() && let Some(p) = blank_pos.or(pointer) {
            // ① 指针竖直落在某个块的行高内、只是横向在页边距：直接激活该块。
            if let Some((i, _)) = block_rects
                .iter()
                .find(|(_, r)| p.y >= r.top() && p.y <= r.bottom())
            {
                target = Some(*i);
            } else {
                let above = block_rects
                    .iter()
                    .filter(|(_, r)| r.bottom() <= p.y)
                    .max_by(|a, b| a.1.bottom().total_cmp(&b.1.bottom()));
                let below = block_rects
                    .iter()
                    .filter(|(_, r)| r.top() >= p.y)
                    .min_by(|a, b| a.1.top().total_cmp(&b.1.top()));
                // ② 空档紧邻已有的空行（例如标题与空行之间那几像素行距）：
                // 直接点亮那一行，光标就出现在两块中间，不额外插空块。
                let blank_near = match (above, below) {
                    (Some(a), Some(b)) => {
                        if reusable_empty(&doc.blocks, a.0) && reusable_empty(&doc.blocks, b.0) {
                            if p.y - a.1.bottom() <= b.1.top() - p.y {
                                Some(a.0)
                            } else {
                                Some(b.0)
                            }
                        } else if reusable_empty(&doc.blocks, a.0) {
                            Some(a.0)
                        } else if reusable_empty(&doc.blocks, b.0) {
                            Some(b.0)
                        } else {
                            None
                        }
                    }
                    (Some(a), None) if reusable_empty(&doc.blocks, a.0) => Some(a.0),
                    (None, Some(b)) if reusable_empty(&doc.blocks, b.0) => Some(b.0),
                    _ => None,
                };
                if let Some(i) = blank_near {
                    target = Some(i);
                } else if let Some((bi, _)) = below {
                    // ③ 两块之间没有空行：在下一块之前插入一个空段落，
                    // 光标立刻落在两块中间。
                    insert_before = Some(*bi);
                } else if let Some((ai, _)) = above {
                    // ④ 正文下方空白：在最后一块之后补一个空段落，
                    // 让编辑区域（空行 + 光标）立即出现，而不是把光标甩回旧块末尾。
                    insert_after = Some(*ai);
                } else if !doc.blocks.is_empty() {
                    // 编辑区里一块都没有时退回到最后一块。
                    target = Some(doc.blocks.len() - 1);
                }
            }
        }
        let mut inserted = false;
        if let Some(bi) = insert_before {
            doc.record();
            doc.insert_block_before(bi, "");
            target = Some(bi);
            inserted = true;
        } else if let Some(ai) = insert_after {
            doc.record();
            doc.insert_block_after(ai, "");
            target = Some(ai + 1);
            inserted = true;
        }
        let target = target.unwrap_or_else(|| doc.blocks.len().saturating_sub(1));
        // 空行/新插入的段落从行首开始；旧块兜底仍放到末尾方便继续写。
        let caret = if inserted || reusable_empty(&doc.blocks, target) {
            0
        } else {
            doc.blocks
                .get(target)
                .map(|b| block_buffer(b).chars().count())
                .unwrap_or(0)
        };
        state.active = target;
        if inserted {
            state.blank_marker = Some(target);
        }
        state.focus_req = Some(target);
        state.caret_req = Some((target, caret));
        state.last_cursor = caret;
        state.sel = None;
        state.last_sel = None;
        state.pending_caret = None;
        if inserted {
            // 新块刚插到最后一块之后时可能刚好在视口下沿，滚一下让它露出来。
            state.scroll_req = Some(target);
            state.scroll_top = false;
        }
        // 立即把焦点设过去，不等下一帧的 TextEdit 重新请求：
        // 中间任何一帧都不会出现「没有光标」的空窗。
        ctx.memory_mut(|m| m.request_focus(Id::unique(("block_edit", tab_key, target))));
        state.clicked = true;
        // 空白点击：清除跨块选区（拖选才产生它）
        state.cross_sel = None;
        ctx.request_repaint();
        trace_blank(
            &blank_pos,
            &format!(
                "block {target} caret {caret} inserted={inserted} (blocks={})",
                doc.blocks.len()
            ),
        );
    } else {
        trace_blank(
            &blank_pos,
            &format!(
                "miss: primary_clicked={primary_clicked} blocks={} bg_clicked={}",
                block_rects.len(),
                bg.clicked()
            ),
        );
    }

    // ---------------- 结构性按键（回车 / 退格 / Tab）----------------
    // 终端持有键盘焦点时（read_only = true），按键全部归终端：
    // 编辑区不再处理回车/退格/Tab，否则在终端里按回车，编辑区的段落也跟着换行。
    if state.read_only {
        return EditorEvent::None;
    }

    // ---------------- 跨块选区：输入替换 / 退格删除 ----------------
    // 拖选出的跨块选区存在时，键盘输入优先作用于选区（Typora 行为）：
    // 打字 → 删除选中内容并插入新文字；退格 → 删除选中内容；
    // 选区由拖选建立时编辑框已失焦，不会与 TextEdit 的输入处理冲突。
    if state.cross_sel.is_some() {
        let typed: Option<String> = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Text(t) => Some(t.clone()),
                _ => None,
            })
        });
        if backspace || typed.is_some() {
            apply_cross_sel_edit(doc, state, typed.as_deref());
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
    }

    // ---------------- 代码组：增删标签 / 切换标签 / 改当前标签语言 ----------------
    // 三种操作前都要先把当前标签的最新代码写回，否则刚输入的内容会丢。
    if group_add_tab || group_remove_tab {
        if let EditKind::CodeGroup { items, tab } = &edit_kind {
            let mut items = items.clone();
            if let Some(it) = items.get_mut(*tab) {
                it.code = active_buf.clone();
            }
            let next_tab = if group_add_tab {
                items.push(crate::ast::CodeGroupItem {
                    lang: String::new(),
                    code: String::new(),
                });
                items.len() - 1
            } else if items.len() > 1 {
                items.remove(*tab);
                (*tab).min(items.len() - 1)
            } else {
                // 只剩一个标签：按钮已禁用，这里兜底不改文档。
                return EditorEvent::None;
            };
            doc.record();
            doc.edit_block(active, &crate::ast::code_group_source(&items));
            state.code_group_tab.insert(active, next_tab);
            state.focus_req = Some(active);
            state.caret_req = Some((active, 0));
            state.last_cursor = 0;
            state.sel = None;
            state.last_sel = None;
            ctx.request_repaint();
            return EditorEvent::Changed;
        }
    }
    // 切标签前必须先写回当前标签的代码，否则刚输入的内容会丢。
    if let Some(next) = group_tab_switch {
        if changed {
            doc.maybe_record();
            doc.edit_block(active, &edit_kind.rebuild(&active_buf));
        }
        state.code_group_tab.insert(active, next);
        state.focus_req = Some(active);
        state.caret_req = Some((active, 0));
        state.last_cursor = 0;
        state.sel = None;
        state.last_sel = None;
        ctx.request_repaint();
        return if changed {
            EditorEvent::Changed
        } else {
            EditorEvent::None
        };
    }
    if let (EditKind::CodeGroup { items, tab }, Some(lang)) = (&edit_kind, group_lang_change) {
        let mut items = items.clone();
        if let Some(it) = items.get_mut(*tab) {
            // 缓冲里是本帧最新的代码，一起写回，避免换语言时丢字。
            it.code = active_buf.clone();
            it.lang = lang;
        }
        doc.record();
        doc.edit_block(active, &crate::ast::code_group_source(&items));
        state.focus_req = Some(active);
        state.caret_req = Some((active, state.last_cursor.min(active_buf.chars().count())));
        state.sel = None;
        ctx.request_repaint();
        return EditorEvent::Changed;
    }

    // ---------------- 代码块换语言 ----------------
    // 先把本帧可能发生的文本修改按旧语言写回，再整体重建源码换语言，
    // 避免旧的 edit_kind 把新语言覆盖回去。
    if let Some(new_lang) = lang_change.take() {
        if changed {
            doc.maybe_record();
            let src = edit_kind.rebuild(&active_buf);
            doc.edit_block(active, &src);
        }
        let mut code = active_buf.trim_end_matches('\n').to_string();
        code.push('\n');
        doc.record();
        doc.edit_block(active, &format!("```{new_lang}\n{code}```"));
        return EditorEvent::Changed;
    }

    // ---------------- 行首退格：并回上一块 ----------------
    // 放在写回之前：以前这段在 `if changed { return }` 之后，删空那块文本的那一帧
    // 会直接提前返回，导致「行首退格」永远执行不到。
    // 围栏块（代码块/图表/代码组）例外：并块会把 ` ``` ` 连同代码一起塞进上一段，
    // 用户只想删第一行行首前那一个字符，结果整块代码掉成普通文字。
    // 这类块的退格保持光标不动，退出走空块连按两次回车或块头「删除」。
    if backspace
        && active > 0
        && state.sel.is_none()
        && (buf_was_empty || state.last_cursor == 0)
        && !edit_kind.is_fenced()
    {
        merge_into_previous_block(doc, state, &active_buf);
        return EditorEvent::Changed;
    }

    // ---------------- 代码块末尾空行回车：退出代码块 ----------------
    // 光标在末尾空行上再按一次回车，退出代码块编辑（Typora 行为）：
    // 去掉末尾空行写回，在下方插入普通段落块并聚焦。判定条件：
    // 1) 本帧按了回车且 TextEdit 真的处理了它（changed 为真要求持有焦点）；
    // 2) 按键前缓冲已以换行结尾（末行是空行）——第一次回车只是新建行，不会命中；
    // 3) 本帧的改动恰好是在末尾追加一个换行且光标仍在缓冲末尾，
    //    排除「同帧打字 + 回车」「行中间回车」的误判。
    if enter
        && changed
        && matches!(edit_kind, EditKind::Code { .. } | EditKind::Diagram(_))
        && buf_ended_nl
        && state.sel.is_none()
        && cursor_idx == active_buf.chars().count()
        && active_buf == format!("{pre_buf}\n")
    {
        let code = active_buf.trim_end_matches('\n').to_string();
        doc.record();
        if code.is_empty() {
            // 空代码块退出：整块直接变成普通段落，不再插入新块
            doc.edit_block(active, "");
        } else {
            doc.edit_block(active, &edit_kind.rebuild(&code));
            doc.insert_block_after(active, "");
            state.active = active + 1;
        }
        state.blank_marker = Some(state.active);
        state.focus_req = Some(state.active);
        state.scroll_req = Some(state.active);
        state.scroll_top = false;
        state.last_cursor = 0;
        state.sel = None;
        return EditorEvent::Changed;
    }

    // ---------------- 自动配对（括号与引号） ----------------
    if changed && state.auto_pair {
        if let Some(close) = &typed_pair {
            let pos = cursor_idx.min(active_buf.chars().count());
            pair_insert = Some((pos, close.clone()));
        }
    }
    if let Some((pos, close)) = pair_insert {
        active_buf = insert_at_char(&active_buf, pos, &close);
        changed = true;
    }

    // ---------------- 普通输入写回 ----------------
    // 只在本帧真的改到了字时写回：egui 对「空代码块里按一次退格」这类没删掉
    // 任何东西的按键也报 changed，照写会把 "```rust\n```" 重排成带空行的等价
    // 源码，白白把文档标脏、撤销栈多塞一步空操作。
    // 表格要比对草稿重建出的源码：单元格里编辑的是草稿，`active_buf` 那份整块源码
    // 从头到尾没动过，照老口径判断会把每一次按键都当成「没改到字」而丢掉。
    let text_differs = match &table_edit_src {
        Some(src) => doc
            .blocks
            .get(active)
            .map(|b| b.source() != src.as_str())
            .unwrap_or(true),
        None => doc
            .blocks
            .get(active)
            .map(|b| block_editable_text(b) != active_buf)
            .unwrap_or(true),
    };
    if changed && text_differs {
        doc.maybe_record();
        let src = table_edit_src.clone().unwrap_or_else(|| {
            // 删空了就落成空段落：不要把标题的 #、列表的 - 这些残留标记
            // 当正文写回去，否则下一次退格只会在标记里删字符，永远合并不回上一行。
            // 围栏块反过来：` ``` ` 是块语义本身，正文删空（或只剩空格/缩进）
            // 也要把围栏写回去，否则「删掉最后一个字符」那一帧就把整块代码打回段落。
            if active_buf.trim().is_empty() && !edit_kind.is_fenced() {
                String::new()
            } else {
                edit_kind.rebuild(&active_buf)
            }
        });
        doc.edit_block(active, &src);
        return EditorEvent::Changed;
    }

    // ---------------- 结构性按键 ----------------
    if let Some(i) = new_active {
        if i != active {
            state.active = i;
            state.focus_req = Some(i);
            state.last_cursor = 0;
            ctx.request_repaint();
        }
    }

    if enter && !active_multiline {
        let buf = active_buf.clone();
        let pos = state.last_cursor.min(buf.chars().count());
        let (left, right) = split_at_char(&buf, pos);
        // 列表项（含任务项）/ 引用块：编辑缓冲已去掉行首标记，不能用
        // inherited_marker(buf)，要从 EditKind 拿到当前标记来继承。
        // Typora 行为：非空项回车继承同类标记；空项再回车退出该块级格式。
        let (marker, exit_prefix) = match &edit_kind {
            EditKind::List {
                indent,
                marker,
                checked,
                ..
            } => {
                // 已勾选的任务项回车，新项从「未勾选」开始（Typora 行为）；
                // 有序列表回车时序号自动 +1。
                let inherited = if checked == &Some(true) {
                    replace_task_checkbox(marker)
                } else if checked.is_none() {
                    next_ordered_marker(marker)
                } else {
                    marker.clone()
                };
                let prefix = format!("{}{} ", " ".repeat(*indent), inherited);
                if buf.trim().is_empty() {
                    // 空列表项回车：当前块去掉标记变普通段落，不再插入新块
                    (String::new(), true)
                } else {
                    (prefix, false)
                }
            }
            EditKind::Quote { level } => {
                if buf.trim().is_empty() {
                    // 空引用回车：当前块去掉 `>` 变普通段落，不再插入新块
                    (String::new(), true)
                } else {
                    // 新行继承相同引用层级（连续 `>`）。
                    (format!("{} ", ">".repeat((*level).max(1))), false)
                }
            }
            EditKind::Source => (inherited_marker(&buf), false),
            _ => (String::new(), false),
        };
        doc.record();
        if exit_prefix {
            // 退出列表 / 引用：当前空块直接写回正文（无标记），光标留在原块
            doc.edit_block(active, buf.trim_end());
            state.focus_req = Some(active);
            state.last_cursor = 0;
            return EditorEvent::Changed;
        }
        doc.edit_block(active, &edit_kind.rebuild(&left));
        doc.insert_block_after(active, &format!("{}{}", marker, right));
        state.active = active + 1;
        state.blank_marker = Some(state.active);
        state.focus_req = Some(state.active);
        state.scroll_req = Some(state.active);
        state.scroll_top = false;
        state.last_cursor = marker.chars().count();
        return EditorEvent::Changed;
    }

    if up && state.last_cursor == 0 && active > 0 {
        state.active = active - 1;
        state.focus_req = Some(state.active);
        state.last_cursor = 0;
        ctx.request_repaint();
    }
    if down && state.active + 1 < doc.blocks.len() {
        state.active = active + 1;
        state.focus_req = Some(state.active);
        state.last_cursor = 0;
        ctx.request_repaint();
    }
    if tab {
        if let Some(shift_tab) = list_tab {
            // 列表项：Tab 增加一级缩进（成为子列表），Shift+Tab 退回上一级。
            if let EditKind::List {
                indent,
                marker,
                checked,
            } = &edit_kind
            {
                let step = state.tab_size.max(1);
                let new_indent = if shift_tab {
                    indent.saturating_sub(step)
                } else {
                    indent + step
                };
                if new_indent != *indent {
                    doc.record();
                    let ek = EditKind::List {
                        indent: new_indent,
                        marker: marker.clone(),
                        checked: *checked,
                    };
                    doc.edit_block(active, &ek.rebuild(&active_buf));
                    // 保持焦点与光标：缩进只改源码前缀，正文缓冲不变。
                    state.focus_req = Some(active);
                    return EditorEvent::Changed;
                }
            }
        } else if !matches!(edit_kind, EditKind::List { .. }) {
            let cur = active_buf.clone();
            let indent = " ".repeat(state.tab_size.max(1));
            let updated = if shift {
                cur.strip_prefix(indent.as_str())
                    .unwrap_or(&cur)
                    .to_string()
            } else {
                format!("{indent}{cur}")
            };
            if updated != cur {
                doc.record();
                doc.edit_block(active, &updated);
                return EditorEvent::Changed;
            }
        }
    }

    EditorEvent::None
}
