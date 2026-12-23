//! 行号栏（gutter）与源码模式的字号/行高换算。

use super::super::*;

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
pub(in crate::editor) fn gutter_width(ctx: &egui::Context, show: bool, total_lines: usize) -> f32 {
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
pub(in crate::editor) fn gutter_bucket(total_lines: usize) -> i32 {
    let digits = total_lines.max(1).checked_ilog10().unwrap_or(0) + 1;
    digits.saturating_sub(3) as i32
}

/// 画行号栏的占位：填充**与正文完全相同的底色**，不画分隔线，让行号直接浮在
/// 正文背景上——VS Code 的行号栏就是这个观感（实测图里行号区与正文区背景同色、
/// 没有任何竖线）。矩形仍画出来是为了给测试一个可定位的锚点，以及保证横向
/// 滚动裁剪有明确的右缘；因为颜色与正文一致，用户看不到任何"栏"的痕迹。
///
/// 竖向范围取视口裁剪区的 top/bottom，横向起点取 `max_rect().left()`（不是
/// `clip_rect().left()`——两种 ScrollArea 的 clip 左缘不同，详见函数内注释）。
/// 这一块固定在屏幕上不随滚动移动，与行号数字（同样按 max_rect 定位）对齐。
pub(in crate::editor) fn paint_gutter(ui: &egui::Ui, theme: &crate::theme::Theme, gutter_w: f32) {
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
pub(in crate::editor) fn gutter_pad(ctx: &egui::Context) -> f32 {
    markd_platform::display::cm_to_pt_for_window(ctx, 0.4)
}

/// 源码模式行高：字号 × 配置的「源码模式行距」倍数（默认 16 × 1.4 = 22.4pt）。
/// 与设置面板口径一致：字号变大时行高同步放大，行号间距也跟着对齐。
pub(in crate::editor) fn source_row_height(theme: &Theme) -> f32 {
    theme.mono * theme.line_height
}

/// 源码模式字号：与正文同字号，跟随设置里的「字体大小」（`theme.mono`）。
/// 代码与正文字号在 `lifecycle` 里都从同一个 `config.font_size` 注入，
/// 所以用户在设置里调字号时，源码模式也必须一起变——不能写死物理尺寸。
pub(in crate::editor) fn source_font_size(theme: &Theme) -> f32 {
    theme.mono
}
