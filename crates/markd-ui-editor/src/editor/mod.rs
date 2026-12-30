//! Author: aurelianus <aurelianus@126.com>

//! Hybrid View 编辑器：活动块显示源码，其余块实时渲染成富文本。
//!
//! 子模块按职责拆分：
//! - `folds`：代码块折叠状态的持久化；
//! - `text`：字符位置与行首标记工具；
//! - `commands`：块级格式命令；
//! - `inline_ops`：行内样式与链接；
//! - `layout`：块高/行号排版表（视口裁剪的几何基础）；
//! - `table`：表格结构操作；
//! - `edit_kind`：编辑态块的源码重建；
//! - `selection`：跨块选区；
//! - `source_mode` / `view`：源码模式与混合模式的主绘制入口。

use crate::ast::Block;
use crate::document::{Document, OutlineItem};
use crate::render::{self, Action, ImageCache, RenderEnv};
use crate::theme::Theme;
use egui::{self, Id, Key, Sense, TextEdit};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod body_fold;
mod code_indent;
mod commands;
mod edit_kind;
mod folds;
mod inline_ops;
mod layout;
mod selection;
mod source_mode;
mod table;
#[cfg(test)]
mod tests;
mod text;
mod view;

pub use self::edit_kind::*;
pub use self::view::block_drag::{BlockDragActive, BlockDragState, BlockFlash};
pub use self::{
    body_fold::BodyFold, commands::*, folds::*, inline_ops::*, layout::BlockLayout, selection::*,
    source_mode::SourceCache, table::*, view::*,
};
use self::{source_mode::*, text::*};

/// 一次按下：按下点换算到「字符格 + 插入点」，作为拖选锚点的依据。
///
/// 只用插入点当锚点会漏掉按下那个字：`cursor_from_pos` 返回的是最近的插入点，
/// 按在字符右半边就落到该字之后，于是从前往后拖时第一个字、从后往前拖时最后
/// 一个字都选不上（用户反馈的「第一个字没被拖拽住」）。两个下标都按该块的
/// 所见文本（plain）计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PressHit {
    pub block: usize,
    /// 按下点所在字符格的左界（字素簇首字符下标）。
    pub cell: usize,
    /// 按下点所在字符格的右界（多码点字素簇如 emoji + 变体选择符时大于 `cell + 1`）。
    pub cell_end: usize,
    /// 离按下点最近的插入点（已对齐到字素簇边界）。
    pub caret: usize,
}

impl PressHit {
    /// 拖选锚点：`head` 是本块当前拖动端点的插入点（所见文本下标），`len` 是本块文字长度。
    ///
    /// 往右拖（`head` 越过字符格左界）取格左界，往左拖取格右界——任意 `head` 下
    /// 选区都严格包含按下的那个字符格 `[cell, cell+1)`，绝不会在按下点附近因
    /// 插入点 `caret` 相等而塌成零长度漏掉首字。
    pub fn anchor(&self, head: usize, len: usize) -> usize {
        self.anchor_for(self.block, head, len)
    }

    /// 跨块版本：终点在 `(head_block, head_char)` 时锚点应取的位置。
    ///
    /// 锚点每次由「按下字符格 + 当前终点」直接算出，不依赖上一帧锚点：
    /// 拖出去再反向拖回时，锚点会自动换到字符格的另一侧，按下那个字始终留在选区里。
    pub fn anchor_for(&self, head_block: usize, head_char: usize, len: usize) -> usize {
        if self.cell >= len {
            return len;
        }
        let rightward = if head_block != self.block {
            head_block > self.block
        } else {
            head_char > self.cell
        };
        if rightward {
            self.cell
        } else {
            self.cell_end.max(self.cell + 1).min(len)
        }
    }
}

/// 流式写入刚落地时的主题色高亮：几秒内淡出。
#[derive(Clone, Debug)]
pub struct AiWriteHighlight {
    pub blocks: Vec<usize>,
    pub started: std::time::Instant,
    pub duration: f32,
}

/// 智能体自动补全的「幽灵文字」：只画在编辑区，不写入 `Document` 源码。
///
/// `doc_rev` / `block` / `cursor` 用来校验请求是否已经过期：文档被编辑、
/// 切换活动块或移动光标后，旧补全立即失效，不会错贴到别的位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GhostCompletion {
    pub block: usize,
    pub cursor: usize,
    pub doc_rev: u64,
    pub text: String,
}

/// 表格单元格里的幽灵补全：绑定到具体表格块、行列、格内光标与文档版本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableGhostCompletion {
    pub block: usize,
    pub row: usize,
    pub col: usize,
    pub cursor: usize,
    pub doc_rev: u64,
    pub text: String,
}

#[derive(Default)]
pub struct EditorState {
    pub active: usize,
    /// 空行小圆点标记所在的块（最新创建的空行）。与 `active` / 光标解耦：
    /// 用回车新建空行后即使点击上一行，标记仍停在最新空行。
    pub blank_marker: Option<usize>,
    /// 所有由回车 / 右键插入段落 / 渲染块后补空段等方式新生成、供用户直接落字的
    /// 空段落下标（按完整段落行高 + 段落外边距排版）；区别于点击/文件里的普通分隔空行。
    pub enter_blanks: std::collections::BTreeSet<usize>,
    /// 空行标记是否隐藏（由 app 从 Config.show_blank_line_marker 注入）；默认显示。
    pub blank_marker_hidden: bool,
    pub focus_req: Option<usize>,
    pub scroll_req: Option<usize>,
    /// true = 把目标块对齐到视口顶部（大纲跳转）；false = 只做最小滚动（新建/换行）。
    pub scroll_top: bool,
    /// true = 把目标块对齐到视口中央（AI 流式写入跟随）；优先于 `scroll_top`，用一次就清。
    pub scroll_follow: bool,
    /// 一键回到文档开头：由主编辑区右下角按钮置位，下一帧滚动区开始一段平滑滚动把
    /// 纵向偏移归零。不改 `active` / 光标，只动视口；用一次就清。
    pub scroll_to_top_req: bool,
    /// 一键前往文档结尾：与 `scroll_to_top_req` 对称，主编辑区右上角按钮置位，
    /// 下一帧滚动区开始平滑滚动到文档末尾（`scroll_content_h - scroll_viewport_h`）。
    pub scroll_to_bottom_req: bool,
    /// 平滑滚动动画（回到开头 / 前往结尾）。`Some` 时滚动区每帧按
    /// [`EditorState::scroll_anim_offset`] 施加偏移，模拟浏览器 `scrollTo({behavior:'smooth'})`。
    pub scroll_anim: Option<ScrollAnim>,
    /// 平滑滚动期间「实际偏移与动画期望值对不上」的连续帧数（见 [`Self::settle_scroll_anim`]）。
    pub scroll_anim_stall: u8,
    /// 上一帧编辑区滚动区的可视高度 / 内容总高（pt），用于计算「前往结尾」的目标偏移。
    pub scroll_viewport_h: f32,
    pub scroll_content_h: f32,
    /// 上一帧编辑区滚动区的实际偏移（y）。排版表算的是内容坐标，视口位置只有
    /// ScrollArea 知道；回归测试靠它区分「视口真的滚了」和「块高变了导致的排版位移」。
    pub scroll_offset: f32,
    /// 悬浮层（主编辑区角落的跳转按钮等）当帧占用的可点击矩形（屏幕坐标）。
    /// 空白点击 / 右键菜单 / 折叠标题点击这些**几何判定**不走 egui 命中测试，
    /// 靠它避开悬浮层，免得点按钮时同时把光标甩到文档末尾。
    pub pointer_guard: Option<egui::Rect>,
    pub last_cursor: usize,
    /// 当前光标在文档中的行号 / 列号（1 起），由编辑视图每帧刷新，供底部状态栏显示。
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub sel: Option<(usize, usize)>,
    /// 表格刚成为活动块时要聚焦的单元格：(行, 列)，用一次就清。
    pub table_focus: Option<(usize, usize)>,
    /// 聚焦表格单元格时光标是否落到文字末尾（点击文字右半边进入编辑时为 true）。
    pub table_caret_end: bool,
    /// 单元格聚焦请求的精确光标位置：删行后把原光标位置带到下移的那格。
    /// 用一次就清；None 时沿用 `table_caret_end` 的开头/末尾口径。
    pub table_focus_caret: Option<usize>,
    /// 最近一次有效选区：(块下标, 起, 止)。点工具条按钮时编辑框已经失焦、`sel` 被清空，
    /// 加粗/斜体/行内代码这些按钮靠它才能作用在刚选中的文字上。
    pub last_sel: Option<(usize, usize, usize)>,
    /// 当前选区在屏幕上的定位矩形（选中文字快捷工具栏的锚点）。
    /// 由编辑视图每帧根据块矩形与选区状态更新，没有选区时为 `None`。
    pub selbar_anchor: Option<egui::Rect>,
    /// 当前插入光标在屏幕上的矩形（最近一帧自定义光标的落点）。
    /// 超链接等轻弹窗以它为锚点，弹在光标上方；没有选区时用它定位。
    pub caret_anchor: Option<egui::Rect>,
    /// 锚点所属的选区起点块，避免跨块选择切换时沿用旧锚点。
    pub selbar_anchor_block: Option<usize>,
    /// 本次拖选的按下起点：用来把快捷栏锚在选区中点的上方。
    pub selbar_drag_start: Option<egui::Pos2>,
    /// 自定义编辑光标的闪烁计时：最近一次输入/点击/光标移动的时间（egui input time，秒）。
    pub caret_blink_anchor: f64,
    /// 闪烁计时对应的 (活动块, 光标字符下标)，切换时重新计时。
    pub caret_blink_key: Option<(usize, usize)>,
    /// 终端持有键盘焦点时置 true：编辑区不渲染可编辑控件，避免把焦点抢回来。
    pub read_only: bool,
    /// 上一帧活动块的编辑框是否持有键盘焦点（自动补全只在用户真正在正文输入时触发）。
    pub editor_focused: bool,
    /// 当前帧文档版本（由编辑视图每帧写入），用于让幽灵文字在文档变化后立即失效。
    pub doc_rev: u64,
    /// 智能体上下文自动补全的半透明幽灵文字（不进入文档源码，Tab 接受 / Esc 取消）。
    pub ghost_completion: Option<GhostCompletion>,
    /// 表格单元格编辑态的半透明幽灵文字（Tab 接受写回当前单元格草稿）。
    pub table_ghost_completion: Option<TableGhostCompletion>,
    /// AI 流式写入完成后给新写入区域叠加的主题色高亮（自动淡出）。
    pub ai_write_highlight: Option<AiWriteHighlight>,
    /// 本帧是否点击了某个块（app 用它把焦点从终端交还给编辑区）。
    pub clicked: bool,
    /// 用户是否点进过编辑区里的某个块。加粗/换行这类工具条按钮靠它区分
    /// 「刚点进段落、active 有效」和「打开文档后一直没点、active 停在默认块 0」——
    /// 后者直接插会在开头改文档、把视口拉回首页，看起来像按钮乱跳。
    pub editor_clicked: bool,
    /// 正在原地编辑的表格草稿：(块下标, 单元格文本, 对齐)。
    pub table_draft: Option<(usize, Vec<Vec<String>>, Vec<crate::ast::Align>)>,
    /// 光标所在单元格：(块下标, 行, 列, 格内光标)。每帧由单元格的文本框刷新，
    /// 换行按钮靠它才知道该往哪一格的哪个位置插 `<br>`。
    pub table_cell: Option<(usize, usize, usize, usize)>,
    /// 一次性插标签请求：((块下标, 行, 列, 格内光标), 标签原文)。「换行」按钮与
    /// HTML 弹窗在表格里挂上，由视图帧内的单元格循环消费——草稿改了必须同一帧写回
    /// 源码，否则下次按键会盖掉。标签原文随请求走，才能插 `<br>` 以外的片段。
    pub table_inline_req: Option<((usize, usize, usize, usize), String)>,
    /// 表格里按下鼠标的起点：(块下标, 行, 列)。从该单元格拖到别的单元格时，
    /// 只选中经过的那几格（`table_sel`）；拖出表格边界才把整张表交给跨块选区。
    pub table_drag_from: Option<(usize, usize, usize)>,
    /// 表格单元格选区：`(块下标, 起点单元格, 终点单元格)`，行列含表头行。
    /// 在表格里按住拖动产生，Cmd+C 复制选中的单元格；与 `cross_sel` 互斥
    /// （每帧开始处统一保证）。
    pub table_sel: Option<selection::TableSel>,
    /// 单元格内文字选区：(表格块下标, 行, 列, 起, 止)（格内字符下标）。
    /// 由表格编辑器每帧从 TextEdit 的光标/选区刷新；点工具条或按快捷键导致
    /// 编辑框失焦后仍保留，用来给加粗/斜体/下划线/链接等行内格式定位。
    pub table_text_sel: Option<(usize, usize, usize, usize, usize)>,
    /// 程序改写了 `table_draft`（单元格行内格式 / 粘贴 TSV / 快捷键加行列），
    /// 表格编辑器下一帧必须据此把草稿写回源码。
    pub table_draft_dirty: bool,
    /// 聚焦单元格时选中的字符区间 `(起, 止)`：行内格式包好标记后保持选中，
    /// 再按一次同一快捷键就能取消。用一次就清。
    pub table_focus_range: Option<(usize, usize)>,
    /// 表格快捷工具条是否隐藏（由 app 从 Config.table_quick_bar 注入）。
    pub table_bar_hidden: bool,
    /// 单元格 Tab 导航是否关闭（由 app 从 Config.table_tab_nav 注入）。
    pub table_tab_nav_off: bool,
    /// 代码块 / 代码组是否自动换行（由 app 从 Config.code_wrap 注入）。
    pub code_wrap: bool,
    /// 源码模式长行是否自动换行（由 app 从 Config.source_wrap 注入；默认开启）。
    pub source_wrap: bool,
    /// 正文左边距（pt，由 app 从 Config.editor_margin_left 注入）；`None` 表示默认自适应。
    pub margin_left: Option<f32>,
    /// 正文右边距（pt，由 app 从 Config.editor_margin_right 注入）；`None` 表示默认自适应。
    pub margin_right: Option<f32>,
    /// 是否显示编辑区右侧的文档缩略图（由 app 从 Config.show_minimap 注入）。
    pub show_minimap: bool,
    /// 文档缩略图点击/拖动后的目标滚动偏移（用一次就清）。
    pub scroll_to_y_req: Option<f32>,
    /// 上一帧实际生效的正文左边距（编辑区左缘 → 正文左缘，pt），供边距面板展示。
    pub applied_margin_left: f32,
    /// 上一帧实际生效的正文右边距（正文右缘 → 编辑区右缘，pt），供边距面板展示。
    pub applied_margin_right: f32,
    /// 上一帧是否有表格单元格持有键盘焦点（Tab/Enter 导航只在此时接管）。
    pub table_keyboard_focus: bool,
    /// 下一次聚焦表格单元格时全选其内容（Tab / Enter / 插入行列后）。
    pub table_focus_select_all: bool,
    /// 点击进入编辑时，光标应落在的位置（相对块左上角）。
    pub pending_caret: Option<egui::Vec2>,
    /// 查找/替换跳转要求选中的文字：(块下标, 起始字符, 结束字符)，用后清零。
    pub select_req: Option<(usize, usize, usize)>,
    /// 本次 `select_req` 只做预览高亮、不把键盘焦点从查找框抢回编辑区（用后清零）。
    pub select_no_focus: bool,
    /// 跨块选区 (锚块, 锚字符, 头块, 头字符)：在渲染态块上按住拖动产生，
    /// 覆盖首尾块之间的所有内容。Cmd+C 复制、输入/退格替换、单击清除。
    /// 字符按各块所见文本（plain）计，与渲染态 galley 光标同体系。
    pub cross_sel: Option<(usize, usize, usize, usize)>,
    /// 按下鼠标时的落点（见 `PressHit`）。
    /// 从编辑态段落往下/上拖到别的块时，跨块选区以这个按下点为锚点，
    /// 否则锚点会变成"拖出去时已经跑到行尾的光标"，起始那一段就选不上。
    pub press_hit: Option<PressHit>,
    /// 拖选开始时冻结的文本光标（缓冲区下标）：让已进入部分源码模式露出的
    /// `<span …>` 标签在拖动期间保持展开、不因光标离开而收起导致布局跳动；
    /// 松手即清。
    pub drag_reveal_cursor: Option<usize>,
    /// 刚给选区套完 `<span>` 颜色/高亮时置位：此时 caret_req 把光标落在开标签
    /// 边界，但那是程序移动而非用户点击，若立刻按「部分源码模式」露出标签，
    /// 整段文字会当场跳版。等到用户再次点击编辑区或按键后才恢复边界露出。
    pub suppress_span_reveal: bool,
    /// 测试专用：最近一帧各块的真实矩形 (块下标, (left, top, right, bottom))。
    /// 「拖拽网格」用它当归属块判定基准，避免用文字带近似出假阳性。
    #[cfg(any(test, feature = "test-support"))]
    pub last_block_rects: Vec<(usize, (f32, f32, f32, f32))>,
    /// 测试专用：上一帧文档缩略图面板的屏幕矩形（未开启或窗口过小时为 None）。
    #[cfg(any(test, feature = "test-support"))]
    pub last_minimap_rect: Option<egui::Rect>,
    /// 格式按钮用完选区后把光标收敛成单点：(块下标, 字符下标)，用后清零。
    /// 不然文本框里存的旧选区会让刚处理过的文字一直保持选中状态。
    pub caret_req: Option<(usize, usize)>,
    /// 缩进空格数（设置里可调）。
    pub tab_size: usize,
    /// 是否自动补全括号/引号。
    pub auto_pair: bool,
    /// 编辑区空白处右键菜单的弹出位置；None 表示菜单关闭。
    pub context_menu: Option<egui::Pos2>,
    /// 打开编辑区右键菜单时指针命中的块下标（用于区分代码块 / 代码组与普通内容）；
    /// 与 `context_menu` 同生命周期，源码模式或空白处右键为 None。
    pub context_menu_block: Option<usize>,
    /// 已折叠的代码块下标集合（渲染态折叠，切换标签/文档时随 EditorState 一起保存）。
    pub folded: HashSet<usize>,
    /// 代码组当前显示的标签：(块下标 → 标签下标)。
    pub code_group_tab: HashMap<usize, usize>,
    /// 块高/行号排版表：主绘制循环靠它只排版视口内的块。
    pub layout: BlockLayout,
    /// 「折叠正文」总览模式状态（只保留标题显示与单章节动态展开，不改正文内容，也不持久化到 folds.json）。
    pub body_fold: BodyFold,
    /// 源码模式的整篇派生数据（源码串、行首表、最长行宽度），按文档修订号失效。
    pub source: SourceCache,
    /// 悬浮滚动条最近一次活动的时间（egui 时钟秒）：滚轮、触控板滑动、滚动偏移变化
    /// 或拖动滚动条时刷新。单纯移动鼠标不会刷新它。`None` 表示还没滚动过，滚动条
    /// 保持隐藏，不占编辑区宽度。
    pub scrollbar_active_at: Option<f64>,
    /// 上一帧观察到的滚动偏移：用来发现键盘、大纲跳转、拖条等不经过滚轮的滚动。
    pub scrollbar_seen_offset: Option<egui::Vec2>,
    /// 块（Block）模型拖拽：悬浮手柄、提示气泡、Ghost 卡片、落点线与闪动。
    pub block_drag: BlockDragState,
}

/// 平滑滚动的时长（秒）：与参考页按钮「正在回到开头 / 正在前往结尾」的点击窗口
///（720ms）和箭头跳动动画（580ms）同一节奏，滚完时点击窗口还没结束。
pub const SCROLL_ANIM_DURATION: f64 = 0.46;

/// 平滑滚动的动画状态：`from` → `to`（纵向偏移，pt），从 `start`（egui 时钟秒）起
/// 用 CSS `cubic-bezier(.22, 1, .36, 1)` 推进 `dur` 秒。
#[derive(Clone, Copy, Debug)]
pub struct ScrollAnim {
    pub from: f32,
    pub to: f32,
    pub start: f64,
    pub dur: f64,
}

/// CSS `cubic-bezier(x1, y1, x2, y2)` 求值：先反解 `x(t) == x` 的参数 `t`，再取 `y(t)`。
/// 允许 `y` 超出 `[0, 1]`（弹簧回弹曲线，如 `.34, 1.56, .64, 1`）；`x1` / `x2` 必须在
/// `[0, 1]` 内，保证 `x(t)` 在 `[0, 1]` 上单调、反解唯一，做 Newton 迭代。
pub fn cubic_bezier_ease(x: f32, c: (f32, f32, f32, f32)) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2) = (c.0 as f64, c.1 as f64, c.2 as f64, c.3 as f64);
    let cx =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * x1 + 3.0 * (1.0 - t) * t.powi(2) * x2 + t * t * t;
    let cy =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * y1 + 3.0 * (1.0 - t) * t.powi(2) * y2 + t * t * t;
    let mut t = x as f64;
    for _ in 0..8 {
        let err = cx(t) - x as f64;
        if err.abs() < 1e-7 {
            return cy(t) as f32;
        }
        let dt = 1e-5;
        let deriv = (cx((t + dt).min(1.0)) - cx((t - dt).max(0.0))) / 2.0 / dt;
        if deriv.abs() < 1e-7 {
            break;
        }
        t = (t - err / deriv).clamp(0.0, 1.0);
    }
    cy(t) as f32
}

/// 滚动动画缓动：CSS `cubic-bezier(.22, 1, .36, 1)`（与大纲折叠 / 箭头跳动同一条曲线）。
pub fn scroll_ease(x: f32) -> f32 {
    cubic_bezier_ease(x, (0.22, 1.0, 0.36, 1.0))
}

impl EditorState {
    /// 在 `at` 位置插入了一个新块：同步回车空块集合里的下标。
    pub fn note_block_inserted(&mut self, at: usize) {
        self.enter_blanks = self
            .enter_blanks
            .iter()
            .map(|&i| if i >= at { i + 1 } else { i })
            .collect();
    }

    /// 删除了 `at` 位置的块：同步回车空块集合里的下标。
    pub fn note_block_removed(&mut self, at: usize) {
        self.enter_blanks = self
            .enter_blanks
            .iter()
            .filter_map(|&i| {
                if i == at {
                    None
                } else if i > at {
                    Some(i - 1)
                } else {
                    Some(i)
                }
            })
            .collect();
    }

    /// 代码组块当前显示的标签下标（没有记录时为 0）。
    pub fn group_tab(&self, idx: usize) -> usize {
        self.code_group_tab.get(&idx).copied().unwrap_or(0)
    }

    /// 开始一段平滑滚动到纵向偏移 `to`（pt）。起点取上一帧的实际滚动偏移；
    /// 已经在目标附近（< 1pt）就不起动画。
    pub fn start_scroll_anim(&mut self, now: f64, to: f32) {
        let from = self.scroll_offset;
        let to = to.max(0.0);
        if (to - from).abs() < 1.0 {
            self.scroll_anim = None;
            return;
        }
        self.scroll_anim = Some(ScrollAnim {
            from,
            to,
            start: now,
            dur: SCROLL_ANIM_DURATION,
        });
        self.scroll_anim_stall = 0;
    }

    /// 程序化平滑滚动接管前调用：把指定 ScrollArea 的持久化状态清回默认。
    ///
    /// `ScrollArea` 自己的 `offset_target`（egui 内置滚动动画）与惯性速度是在 begin 之后
    /// 才参与偏移计算的，会盖掉 `vertical_scroll_offset`；不清掉的话「刚滚完就点回到开头」
    /// 会被上一轮滚轮残留的动画拖住。
    pub fn reset_scroll_area(&mut self, ui: &egui::Ui, ctx: &egui::Context, salt: &'static str) {
        let id = ui.make_persistent_id(egui::IdSalt::new(salt));
        egui::scroll_area::State::default().store(ctx, id);
    }

    /// 滚动区展示完本帧后调用（`scroll_offset` 已更新为本帧实际值）。
    ///
    /// 期望偏移和实际偏移对不上时不能立刻停动画：egui ScrollArea 自己残留的滚轮惯性 /
    /// `offset_target` 动画会在一两帧内盖掉 `vertical_scroll_offset`（滚动后马上点
    /// 「回到开头」就会撞上），那是瞬态。连续 3 帧仍对不上才是真的被夹住 / 用户拖了
    /// 滚动条，这时停动画交还控制权。
    pub fn settle_scroll_anim(&mut self, want: Option<f32>) {
        match want {
            Some(w) if (self.scroll_offset - w).abs() > 2.0 => {
                self.scroll_anim_stall = self.scroll_anim_stall.saturating_add(1);
                if self.scroll_anim_stall >= 3 {
                    self.scroll_anim = None;
                    self.scroll_anim_stall = 0;
                }
            }
            _ => self.scroll_anim_stall = 0,
        }
    }

    /// 当前帧动画应该施加的滚动偏移；不在动画中返回 `None`，到点那一帧返回终点并结束动画。
    pub fn scroll_anim_offset(&mut self, now: f64) -> Option<f32> {
        let anim = self.scroll_anim?;
        let p = ((now - anim.start) / anim.dur) as f32;
        if p >= 1.0 {
            self.scroll_anim = None;
            return Some(anim.to);
        }
        if p <= 0.0 {
            return Some(anim.from);
        }
        Some(anim.from + (anim.to - anim.from) * scroll_ease(p))
    }
}

pub enum EditorEvent {
    None,
    Changed,
}

// ---------------------------------------------------------------- 折叠状态持久化
//
// 折叠状态按文档绝对路径存到 ~/.markd/folds.json，内容是
// `{ 文档路径: [折叠代码块的 source 字符串] }`。
//
// 用块的 source（含围栏的完整 Markdown 源码）而不是块下标做键：文档在折叠块
// 之前增删块会导致下标整体错位，source 则不受影响。只有当折叠块自身的源码被
// 修改时（例如点开它编辑再离开）才会随保存更新到新 source。两个内容完全相同的
// 代码块会共享同一键，展开/折叠会同步，属可接受的边缘情况。
