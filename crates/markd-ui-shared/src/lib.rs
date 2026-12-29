//! Author: aurelianus <aurelianus@126.com>

//! 渲染层与编辑器共享的公共类型：
//! - [`Action`]：渲染态块交互产生的事件；
//! - [`TableOp`]：表格结构操作；
//! - [`TableSel`]：表格单元格选区与对应的 egui Id。
//!
//! 这些类型同时被 render 与 editor 两个 crate 使用，单独下沉到本 crate
//! 以打破两者之间的循环依赖。

mod quote;
mod text;
pub use quote::quote_surface_shapes;
pub use text::{
    cross_sel_chars, cursor_index_at_pos, grapheme_end_at, grapheme_span_around, grapheme_span_at,
    layout_label, pointer_on_ui_layer, press_cells, selection_shapes, underline_shapes,
    word_bounds_graphemes,
};

/// 表格选中的单元格矩形：`(块下标, 起点(行, 列), 终点(行, 列))`。
/// 行列下标含表头，与编辑态草稿一致：0 = 表头行。
pub type TableSel = (usize, (usize, usize), (usize, usize));

/// 单元格矩形归一化成「左上 — 右下」。
pub fn table_sel_rect(sel: TableSel) -> ((usize, usize), (usize, usize)) {
    let (_, (r0, c0), (r1, c1)) = sel;
    ((r0.min(r1), c0.min(c1)), (r0.max(r1), c1.max(c1)))
}

/// 本帧的表格单元格选区：编辑器在块循环之前挂进来，渲染层拿它给选中的格子叠底色
/// （只有它知道每格的矩形）。一个键装整份选区，按下标自己比对，避免逐块留键。
/// 空行（`Block::Blank`）的固定行高：渲染态与活动编辑态共用，
/// 保证点击空行只出现光标，不会因编辑态变高把下方文字整体顶下去。
pub const BLANK_ROW_HEIGHT: f32 = 9.0;

pub const TABLE_SEL_KEY: &str = "markd_table_sel_frame";

/// 当前帧表格快捷工具条的矩形。点击工具条时不能把刚拖好的单元格选区清掉，
/// 否则「全选整表 → 点居中」会在按下帧丢掉整表选区，只剩活动单元格所在列生效。
pub const TABLE_BAR_RECT_KEY: &str = "markd_table_bar_rect_frame";

/// 抑制本帧编辑区通用右键菜单的标记键（由代码组语言按钮等自带右键菜单的控件写入）。
pub const EDITOR_CTX_MENU_SUPPRESS_KEY: &str = "markd_editor_ctx_menu_suppress";

/// 告诉同帧稍后执行的 `detect_blank_hit`：这个位置的右键已被专属控件消费。
pub fn suppress_editor_context_menu(ctx: &egui::Context, pos: egui::Pos2) {
    #[allow(deprecated)]
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(EDITOR_CTX_MENU_SUPPRESS_KEY), pos));
}

/// 取走本帧的右键抑制位置；没有写入时返回 `None`。
pub fn take_editor_context_menu_suppress(ctx: &egui::Context) -> Option<egui::Pos2> {
    #[allow(deprecated)]
    ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(egui::Id::unique(EDITOR_CTX_MENU_SUPPRESS_KEY)))
}

/// 上面那个键对应的 `Id`（编辑器与渲染层必须用同一个）。
pub fn table_sel_id() -> egui::Id {
    #[allow(deprecated)]
    {
        egui::Id::unique(TABLE_SEL_KEY)
    }
}

/// 表格工具条矩形对应的 egui Id（工具条与编辑器必须用同一个）。
pub fn table_bar_rect_id() -> egui::Id {
    #[allow(deprecated)]
    {
        egui::Id::unique(TABLE_BAR_RECT_KEY)
    }
}

/// 表格工具栏的操作。行/列下标按「含表头」计：0 = 表头行，数据行从 1 起。
#[derive(Clone, Copy, Debug)]
pub enum TableOp {
    /// 在指定行下方插入空行（指定表头行 0 时插到数据区最前）
    InsertRow(usize),
    /// 删除指定数据行（表头行 0 不可删）
    DeleteRow(usize),
    /// 在指定列右侧插入空列
    InsertCol(usize),
    /// 删除指定列（至少保留一列）
    DeleteCol(usize),
    /// 整表所有列设置为同一种对齐
    SetAlign(markd_core_ast::ast::Align),
    /// 只设置某一列（含表头）的对齐
    SetAlignCol(usize, markd_core_ast::ast::Align),
    /// 清空指定单元格内容（行/列下标含表头）
    ClearCell(usize, usize),
    /// 删除整张表格（变成空段落）
    Delete,
}

/// 渲染态块交互产生的事件，由 app 层消费。
#[derive(Clone, Debug)]
pub enum Action {
    ToggleTask(usize),
    /// 切换列表块里第 `item` 个任务项的勾选状态：`(block, item)`。
    ToggleListItem(usize, usize),
    OpenLink(String),
    Jump(usize),
    Notify(String),
    /// 修改代码块的语言（info string）。
    SetLang(usize, String),
    /// 切换代码组里显示的标签：(块下标, 标签下标)。
    CodeGroupTab(usize, usize),
    /// 修改代码组当前标签的语言（下拉选择）。
    CodeGroupLang(usize, String),
    /// 给代码组新增一个语言标签。
    CodeGroupAddTab(usize),
    /// 删除代码组当前的语言标签（至少保留一个）。
    CodeGroupRemoveTab(usize),
    /// 点击了某个块：块下标 + 点击位置（相对块左上角），用于把光标放到点击处。
    Caret(usize, egui::Vec2),
    /// 点击了表格单元格：(块下标, 行, 列, 光标是否在文字末尾)。
    /// 进入编辑态时聚焦该单元格，光标落在点击位置附近而不是固定跳到第一格。
    TableCellClick(usize, usize, usize, bool),
    /// 表格内按住拖动：`Some((起格, 止格))` = 只选中经过的单元格；
    /// `None` = 指针已拖出表格，交回「整张表」的跨块选区。
    TableDrag(usize, Option<((usize, usize), (usize, usize))>),
    /// 表格工具栏的结构操作：(块下标, 操作)。
    TableOp(usize, TableOp),
    /// 拖拽表格列分隔线后的列宽：(块下标, 各列像素宽度)。
    /// app 层把它编码进分隔行连字符数量写回表格源码。
    TableColumnWidths(usize, Vec<f32>),
    /// 表格悬浮加号 / 行内快捷操作：(块下标, 基准行, 基准列, 操作)。
    TableOpAt(usize, usize, usize, TableOp),
    /// 在表格单元格内右键：块下标、行、列、屏幕坐标；交给 app 画表格专用菜单。
    TableContextMenu(usize, usize, usize, egui::Pos2),
    /// 请求删除某个代码块：app 层弹确认窗，确定后整块删除。
    AskDeleteBlock(usize),
    /// 活表内嵌块被编辑：块下标 + 新的 Markdown 源码（GFM 表格 + `^ live-table` 行）。
    LiveTableSource(usize, String),
    /// 打开「编辑文档元数据」弹窗（卡片按钮或工具栏元数据按钮）。
    OpenYfmModal,
    /// 移除文档开头的 YAML Front Matter 块。
    RemoveFrontMatter(usize),
    /// 打开思维导图画布编辑器，编辑这个渲染块。
    EditMindMap(usize),
    /// 打开 Git 图编辑器，编辑这个原生 gitGraph 块。
    EditGitGraph(usize),
    /// 打开架构图编辑器，编辑这个原生 architecture 块。
    EditArchitecture(usize),
    /// 打开 Mermaid 工作室编辑态，编辑这个 mermaid 块。
    EditMermaid(usize),
    /// 打开公式工作室编辑态，编辑这个块级数学 / 化学公式块。
    EditFormula(usize),
    /// 设置公式块编号：`None` 隐藏编号；`Some(text)` 在块最右侧显示 `(text)`。
    FormulaSetNumber(usize, Option<String>),
    /// 请求删除整张表格：app 层弹确认窗，确定后才删除。
    AskDeleteTable(usize),
    /// 打开表格标题弹窗：块下标（添加 / 编辑 / 移除可选表格标题）。
    OpenTableCaption(usize),
    /// 表格快捷工具条显示开关（齿轮浮层 / 设置页）。
    SetTableQuickBar(bool),
    /// 代码块 / 代码组自动换行开关（全局偏好，写入配置）。
    ToggleCodeWrap,
    /// 代码块功能栏显示开关（全局偏好，写入配置）。
    SetCodeToolbar(bool),
    /// 代码块行号显示开关（全局偏好，写入配置）。
    SetCodeLineNumbers(bool),
    /// 折叠时保留预览开关（全局偏好，写入配置）。
    SetCodeFoldPreview(bool),
    /// 折叠时保留的预览行数（全局偏好，写入配置）。
    SetCodeFoldPreviewLines(usize),
    /// 切换某代码块第 line 行的断点 / 书签标记。
    ToggleCodeMark(usize, usize),
    /// 一键折叠 / 展开全部代码块。
    FoldAllCodes(bool),
    /// 一键折叠 / 展开全部表格。
    FoldAllTables(bool),
    /// 列数超过 5 列时是否启用横向滚动条。
    SetTableHScroll(bool),
    /// 切换表格折叠时是否保留前 N 行预览。
    SetTableFoldPreview(bool),
    /// 修改表格折叠时保留的预览行数（1–50）。
    SetTableFoldRows(usize),
    /// 把某个代码块导出为带主题样式的 PNG 图片：(块下标, 语言, 当前代码)。
    ExportCodeImage(usize, String, String),
    /// 从表格齿轮浮层跳到主设置「编辑」页的表格分组。
    OpenTableSettings,
    /// 一键把当前表格导出为 CSV 文件（弹出保存对话框）。
    TableExportCsv(usize),
    /// 把当前表格导出为带主题样式的 PNG 图片（弹出保存对话框）。
    TableExportImage(usize),
    /// 从本地 CSV 文件导入并替换当前表格内容。
    TableImportCsv(usize),
    /// 折叠/展开某个代码块（渲染态右上角的折叠按钮）。
    FoldToggle(usize),
    /// 跨块拖选进展：(块下标, 字符下标, 是否拖动开始)。
    /// 拖动开始时锚定选区起点，之后每次移动更新选区终点。
    CrossDrag(usize, usize, bool),
    /// 按下点落到的字符格：(块下标, 格左界, 最近插入点)，与 `CrossDrag(.., true)`
    /// 同帧上报。两者不同说明按在字符右半边——锚点要按拖动方向取格左界/格右界，
    /// 否则按下那个字会漏在选区外。
    PressCell(usize, usize, usize),
    /// 双击选词：块下标 + 词的字符区间 [起, 止)。
    WordSel(usize, usize, usize),
    /// 三击选中整块（一行/一段）。
    BlockSel(usize),
    /// Shift+点击：从光标/选区锚点到点击位置全部选中。
    ShiftClick(usize, usize),
    /// 拖动图片右下角缩放：(块下标, 图片序号, 新宽度像素)。
    ResizeImage(usize, usize, u32),
    /// 右键点在某张图片上：块下标 + 图片序号 + 地址 + 屏幕坐标，交给 app 画图片专用菜单。
    ImageContextMenu(usize, usize, String, egui::Pos2),
    /// 点开附件卡片：本地文件直接交给系统程序，远程文件先下到本机再打开。
    PreviewFile(String),
    /// 点击正文里的书签标记：打开「我的书签」弹窗并选中该书签。
    BookmarkClick(String),
    /// 右键点在某枚书签标记上：书签 id + 屏幕坐标，交给 app 画删除菜单。
    BookmarkContextMenu(String, egui::Pos2),
    /// 右键点在目录卡片上：目录块下标 + 屏幕坐标，交给 app 画折叠/删除菜单。
    TocContextMenu(usize, egui::Pos2),
    /// 点击正文里的批注文字/标记：打开批注管理弹窗；带 id 时聚焦对应批注。
    CommentClick(String),
    /// 点击渲染态正文里的行内标签：块下标、本块第几枚标签、当前配色后缀、
    /// 标签在屏幕上的矩形（弹窗锚点）。同时会先上报一条 `Caret` 进入编辑并露出源码。
    /// 点击行尾标签右侧留白：补一个尾随空格提交标签，让光标落到胶囊外。
    CommitTagSpace(usize),
    OpenTagPop {
        block: usize,
        ordinal: usize,
        spec: Option<String>,
        rect: egui::Rect,
    },
    /// 块引用卡片右上角「删除」：移除整块（app 层直接删，不留空块）。
    EmbedRemove(usize),
    /// 块引用卡片「查看来源」：按语法在索引中定位源文档与块并跳转。
    EmbedOpen(String),
    /// 点击了块左侧的「+」按钮：块下标 + 加号矩形（轻弹窗锚点）。
    OpenBlockPlusMenu {
        block: usize,
        anchor: egui::Rect,
    },
}
