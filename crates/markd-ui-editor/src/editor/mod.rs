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
pub use self::{
    commands::*, folds::*, inline_ops::*, layout::BlockLayout, selection::*,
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
    /// 按下点所在字符格的左界。
    pub cell: usize,
    /// 离按下点最近的插入点（`cell` 或 `cell + 1`）。
    pub caret: usize,
}

impl PressHit {
    /// 拖选锚点：`head` 是当前拖动端点（所见文本下标），`len` 是本块文字长度。
    ///
    /// 往右拖就把按下那个字算进来（取格左界），往左拖同样算进来（取格右界）。
    /// 端点还停在按下点（还没真正拖动）时保持零长度，单击不会莫名选中一个字。
    pub fn anchor(&self, head: usize, len: usize) -> usize {
        if head == self.caret {
            self.caret.min(len)
        } else if head > self.caret {
            self.cell.min(len)
        } else {
            (self.cell + 1).min(len)
        }
    }
}

#[derive(Default)]
pub struct EditorState {
    pub active: usize,
    pub focus_req: Option<usize>,
    pub scroll_req: Option<usize>,
    /// true = 把目标块对齐到视口顶部（大纲跳转）；false = 只做最小滚动（新建/换行）。
    pub scroll_top: bool,
    /// 一键回到文档开头：由主编辑区右下角按钮置位，下一帧滚动区直接把纵向偏移归零。
    /// 不改 `active` / 光标，只动视口；用一次就清。
    pub scroll_to_top_req: bool,
    /// 上一帧编辑区滚动区的实际偏移（y）。排版表算的是内容坐标，视口位置只有
    /// ScrollArea 知道；回归测试靠它区分「视口真的滚了」和「块高变了导致的排版位移」。
    pub scroll_offset: f32,
    pub last_cursor: usize,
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
    /// 终端持有键盘焦点时置 true：编辑区不渲染可编辑控件，避免把焦点抢回来。
    pub read_only: bool,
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
    /// 点击进入编辑时，光标应落在的位置（相对块左上角）。
    pub pending_caret: Option<egui::Vec2>,
    /// 查找/替换跳转要求选中的文字：(块下标, 起始字符, 结束字符)，用后清零。
    pub select_req: Option<(usize, usize, usize)>,
    /// 跨块选区 (锚块, 锚字符, 头块, 头字符)：在渲染态块上按住拖动产生，
    /// 覆盖首尾块之间的所有内容。Cmd+C 复制、输入/退格替换、单击清除。
    /// 字符按各块所见文本（plain）计，与渲染态 galley 光标同体系。
    pub cross_sel: Option<(usize, usize, usize, usize)>,
    /// 按下鼠标时的落点（见 `PressHit`）。
    /// 从编辑态段落往下/上拖到别的块时，跨块选区以这个按下点为锚点，
    /// 否则锚点会变成"拖出去时已经跑到行尾的光标"，起始那一段就选不上。
    pub press_hit: Option<PressHit>,
    /// 测试专用：最近一帧各块的真实矩形 (块下标, (left, top, right, bottom))。
    /// 「拖拽网格」用它当归属块判定基准，避免用文字带近似出假阳性。
    #[cfg(any(test, feature = "test-support"))]
    pub last_block_rects: Vec<(usize, (f32, f32, f32, f32))>,
    /// 格式按钮用完选区后把光标收敛成单点：(块下标, 字符下标)，用后清零。
    /// 不然文本框里存的旧选区会让刚处理过的文字一直保持选中状态。
    pub caret_req: Option<(usize, usize)>,
    /// 缩进空格数（设置里可调）。
    pub tab_size: usize,
    /// 是否自动补全括号/引号。
    pub auto_pair: bool,
    /// 编辑区空白处右键菜单的弹出位置；None 表示菜单关闭。
    pub context_menu: Option<egui::Pos2>,
    /// 已折叠的代码块下标集合（渲染态折叠，切换标签/文档时随 EditorState 一起保存）。
    pub folded: HashSet<usize>,
    /// 代码组当前显示的标签：(块下标 → 标签下标)。
    pub code_group_tab: HashMap<usize, usize>,
    /// 块高/行号排版表：主绘制循环靠它只排版视口内的块。
    pub layout: BlockLayout,
    /// 源码模式的整篇派生数据（源码串、行首表、最长行宽度），按文档修订号失效。
    pub source: SourceCache,
    /// 悬浮滚动条最近一次活动的时间（egui 时钟秒）：滚轮、指针移动、滚动偏移变化
    /// 时刷新。`None` 表示还没滚动过，滚动条保持隐藏，不占编辑区宽度。
    pub scrollbar_active_at: Option<f64>,
    /// 上一帧观察到的滚动偏移：用来发现键盘、大纲跳转、拖条等不经过滚轮的滚动。
    pub scrollbar_seen_offset: Option<egui::Vec2>,
    /// 上一帧指针位置：用于判断鼠标是否真的在移动（egui 的 `pointer.delta()`
    /// 在指针首次出现的那帧为 0，不能只靠它）。
    pub scrollbar_last_pointer: Option<egui::Pos2>,
}

impl EditorState {
    /// 代码组块当前显示的标签下标（没有记录时为 0）。
    pub fn group_tab(&self, idx: usize) -> usize {
        self.code_group_tab.get(&idx).copied().unwrap_or(0)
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
