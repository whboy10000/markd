//! 自绘画布：状态、交互、绘制与浮层按模块拆分。
//!
//! `canvas` 目录只承载交互层；纯数据模型仍在 `model`，几何计算在 `geometry`。

#[allow(unused_imports)]
pub(crate) use super::*;

mod font;
mod interaction;
mod overlays;
mod paint_arrows;
mod paint_nodes;
mod paint_scene;
mod state;
pub(crate) mod vector_text;

pub use font::ARCH_FONT_NAMES;
pub(crate) use font::arch_font_family;

use crate::{
    AlignGuide, AnchorSide, ArchEdge, ArchNode, ArchitectureGraph, ArchitectureStyle, ArrowEnd,
    EdgeRoute, FrameId, FrameKind, GroupId, LayoutMode, NodeId, NodeStyleOverride, bezier_points,
    edge_fold_handle, edge_route, fold_waypoints, hit_anchor, hit_edge, hit_waypoint,
    route_midpoint, route_tangents, snap_node_position,
};
use egui::{
    Align2, Color32, CursorIcon, FontId, Key, PointerButton, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Vec2,
    emath::TSTransform,
    pos2,
    text::{Galley, LayoutJob, TextFormat},
    vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// 代码节点八向控制点的视觉尺寸与命中半径；命中区刻意放大，保证拖拽可靠。
const RESIZE_HANDLE_SIZE: f32 = 8.0;
const RESIZE_HANDLE_HIT_RADIUS: f32 = 14.0;
/// 选中框四边中点外侧的圆形连接点：从方形手柄中心向外的距离、半径与命中半径。
/// 与方形手柄错开，避免「缩放」和「拉连线」两个手势抢同一位置。
const CONNECTOR_OFFSET: f32 = 14.0;
const CONNECTOR_RADIUS: f32 = 4.0;
const CONNECTOR_HIT_RADIUS: f32 = 11.0;
/// 自由箭头菱形控制点拖动时，距直线小于这个屏幕距离(px)就吸附成直线。
const BEND_SNAP_PX: f32 = 10.0;
/// 自由箭头起/终点拖动时，y 与另一端小于这个屏幕距离(px)就自动水平对齐。
const HORIZONTAL_SNAP_PX: f32 = 8.0;
/// 端点命中对齐时，虚拟参考线沿主轴两端各延伸的屏幕距离(px)。
const GUIDE_PAD: f32 = 24.0;

/// 把角度归一化到 (-PI, PI]，跨 ±180° 不跳变（旋转拖动的增量口径）。
pub(crate) fn wrap_angle(a: f32) -> f32 {
    use std::f32::consts::TAU;
    if !a.is_finite() {
        return 0.0;
    }
    let mut r = a % TAU;
    if r <= -std::f32::consts::PI {
        r += TAU;
    } else if r > std::f32::consts::PI {
        r -= TAU;
    }
    r
}
/// 代码节点最小尺寸：宽 5cm（25px/cm），高按一行代码 + 上下留白。
const CODE_MIN_W: f32 = 125.0;
const CODE_MIN_H: f32 = 36.0;
/// 复制代码到系统剪贴板；测试环境不碰 NSPasteboard，只发 egui CopyText 命令。
pub fn copy_text_to_system(ctx: &egui::Context, text: &str) -> bool {
    #[cfg(test)]
    {
        ctx.copy_text(text.to_string());
        true
    }
    #[cfg(not(test))]
    {
        let ok = arboard::Clipboard::new()
            .and_then(|mut clip| clip.set_text(text.to_string()))
            .is_ok();
        // 同时发给 egui，保证集成层也能同步剪贴板状态。
        ctx.copy_text(text.to_string());
        ok
    }
}

fn decorated_text(node: &ArchNode) -> String {
    match node.style.list_style {
        Some(style) if style != crate::ListStyle::None => node
            .text
            .lines()
            .enumerate()
            .map(|(i, line)| format!("{}{}", style.marker(i + 1), line))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => node.text.clone(),
    }
}

fn layout_text(
    painter: &egui::Painter,
    text: String,
    font: FontId,
    color: Color32,
    wrap: f32,
    letter_spacing: f32,
) -> Arc<Galley> {
    if letter_spacing.abs() < 0.01 {
        return painter.layout(text, font, color, wrap);
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.append(
        &text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: letter_spacing,
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResizeHandle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

#[derive(Clone, Debug)]
enum DragState {
    /// 一起拖动所有已选节点；starts 记录各节点拖拽起点，primary 用于吸附判断。
    /// linked_arrows / linked_edges 保存附着在拖动节点上的连线几何快照，
    /// 每帧按「快照 + shift」重算，让连线整条跟随节点平移（不逐帧累加）。
    Node {
        primary: NodeId,
        starts: Vec<(NodeId, Vec2)>,
        linked_arrows: Vec<(usize, crate::ArchFreeArrow)>,
        linked_edges: Vec<(NodeId, NodeId, Vec<Vec2>)>,
    },
    /// 橡皮筋框选：起点与当前点都是画布世界坐标。
    Marquee {
        start: Vec2,
        current: Vec2,
        additive: bool,
    },
    /// 拖动边上的拐点手柄。
    Waypoint {
        from: NodeId,
        to: NodeId,
        index: usize,
    },
    /// 拖动选中边的中部折叠手柄：把边折成直角折线（生成两个 waypoint）。
    EdgeFold {
        from: NodeId,
        to: NodeId,
    },
    /// 自由连接线手绘中：逐点记录世界坐标轨迹。
    Sketch {
        points: Vec<Vec2>,
    },
    /// 曲线连接线拖拽中：起点固定，终点随指针，实时预览 S 形曲线。
    CurveNew {
        start: Vec2,
        current: Vec2,
    },
    /// 形状工具"线条工具"拖拽中：无箭头直线，两端随指针。
    LineNew {
        start: Vec2,
        current: Vec2,
    },
    /// 形状工具"贝塞尔曲线工具"拖拽中：拱形曲线，两端随指针。
    BezierNew {
        start: Vec2,
        current: Vec2,
    },
    /// 拖动无箭头直线的端点（0=start,1=end）。
    LineControl {
        line: usize,
        point: usize,
    },
    /// 拖动拱形贝塞尔的控制点（0=p0,1=p1,2=p2,3=p3）。
    BezierControl {
        bezier: usize,
        point: usize,
    },
    /// 拖动贝塞尔曲线的控制点（0=p0 起点,1=p1,2=p2,3=p3 终点）。
    CurveControl {
        curve: usize,
        point: usize,
    },
    /// 拖动自由草图轨迹上的某个控制点。
    SketchControl {
        sketch: usize,
        point: usize,
    },
    /// 选择工具下拖拽画圆角矩形：起点固定，终点随指针，实时预览。
    ShapeDraw {
        start: Vec2,
        current: Vec2,
    },
    /// 套索选择中：逐点记录自由轨迹，松手后按多边形选中节点。
    Lasso {
        points: Vec<Vec2>,
    },
    /// 拖动折叠组卡片，整组节点一起移动。
    Group {
        id: GroupId,
        start: Vec2,
        applied: Vec2,
    },
    /// 拖动背景框/便签的标题条。
    Frame {
        id: FrameId,
        start: Vec2,
        applied: Vec2,
    },
    /// 拖动节点顶部的旋转手柄。start_angle 是按下时指针相对节点中心的角度，
    /// base_rotation 是节点已有的旋转角；拖动增量 = 当前角 - start_angle，累加到 base。
    Rotate {
        id: NodeId,
        center: Vec2,
        start_angle: f32,
        base_rotation: f32,
    },
    /// 拖动代码节点的八向缩放手柄。
    Resize {
        id: NodeId,
        handle: ResizeHandle,
        start_rect: Rect,
        start_pointer: Vec2,
    },
    FreeArrowNew {
        start: Vec2,
        current: Vec2,
    },
    FreeArrowEdit {
        index: usize,
        part: FreeArrowPart,
        start_pointer: Vec2,
        original: crate::ArchFreeArrow,
    },
    Pan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FreeArrowPart {
    Start,
    End,
    Bend,
    Move,
}

#[derive(Clone, Copy, Debug)]
struct LinkState {
    from: NodeId,
    side: AnchorSide,
    /// 当前指针的画布世界坐标，跨帧保存，drag_stopped 那一帧也能拿到。
    current: Vec2,
}

#[derive(Clone, Debug)]
struct ClipboardNode {
    node: ArchNode,
    /// 相对复制区域中心的偏移，粘贴时以指针为中心重建。
    offset: Vec2,
}

#[derive(Clone, Debug)]
struct GraphClipboard {
    nodes: Vec<ClipboardNode>,
    /// 边以剪贴板节点下标表示。
    edges: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
struct TextEditState {
    id: NodeId,
    buffer: String,
    /// 节点左上角屏幕坐标，用来把编辑浮层贴在节点旁。
    pos: Pos2,
    /// 表格单元格编辑目标：Some((row, col)) 时提交写回对应单元格而非 node.text。
    cell: Option<(usize, usize)>,
}

/// 自由图元（曲线/草图/箭头）的文字编辑目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeTextTarget {
    Curve,
    Sketch,
    Arrow,
    Line,
    Bezier,
}

#[derive(Clone, Debug)]
struct FreeTextEditState {
    target: FreeTextTarget,
    index: usize,
    buffer: String,
    /// 编辑框屏幕坐标（图元中点上方）。
    pos: Pos2,
}

#[derive(Clone, Debug)]
struct LabelEditState {
    from: NodeId,
    to: NodeId,
    buffer: String,
    pos: Pos2,
}

/// 右键菜单的命中对象。
#[derive(Clone, Debug, PartialEq)]
pub enum ContextTarget {
    Node(NodeId),
    Edge(ArchEdge),
    Group(GroupId),
    Frame(FrameId),
    Blank,
}

#[derive(Clone, Debug)]
struct ContextMenuState {
    pos: Pos2,
    target: ContextTarget,
}

/// 画布水印设置：斜向平铺的半透明文字。
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasWatermark {
    /// 是否显示水印。
    pub enabled: bool,
    /// 水印文字。
    pub text: String,
    /// 字号（屏幕基准像素，随缩放变化）。
    pub size: f32,
    /// 水印颜色（不透明，绘制时叠加 opacity）。
    pub color: Color32,
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 旋转角度（度）。
    pub angle: f32,
}

impl Default for CanvasWatermark {
    fn default() -> Self {
        Self {
            enabled: false,
            text: String::new(),
            size: 36.0,
            color: Color32::from_rgb(100, 116, 139),
            opacity: 0.18,
            angle: -30.0,
        }
    }
}

/// 架构图画布的全部交互状态。与数据模型分离，方便撤销/重开时只重置视图。
#[derive(Clone, Debug)]
pub struct ArchitectureCanvas {
    /// 屏幕像素平移量（缩放之后施加）。
    pub pan: Vec2,
    /// 画布缩放倍率。
    pub zoom: f32,
    /// 当前选中的节点，右侧抽屉用它做重命名/删除。
    pub selected: Option<NodeId>,
    /// 当前选中的连线；点击贝塞尔曲线即可选中，Delete 或抽屉按钮删除。
    pub selected_edge: Option<ArchEdge>,
    /// 当前选中的分组 / 背景框。
    pub selected_group: Option<GroupId>,
    pub selected_frame: Option<FrameId>,
    /// 多选集合：框选 / Shift 加选 / Ctrl+A 都写这里。
    pub selected_nodes: HashSet<NodeId>,
    /// 新建连线默认样式。
    pub default_edge_style: crate::EdgeStyle,
    /// 连接线工具激活后，可在画布空白处拖拽绘制自由箭头。
    pub free_arrow_mode: bool,
    /// 自由连接线工具：按住鼠标按指针轨迹手绘，不吸附节点、不纠正方向。
    pub freehand_mode: bool,
    /// 曲线连接线工具：在画布空白处一拉即成平滑 S 形曲线。
    pub curve_mode: bool,
    /// 形状工具：在画布空白处拖拽绘制形状。
    pub shape_draw_mode: bool,
    /// 线条工具：在画布空白处拖拽画无箭头直线。
    pub line_draw_mode: bool,
    /// 贝塞尔曲线工具：在画布空白处拖拽画拱形曲线。
    pub bezier_draw_mode: bool,
    /// 当前绘制的形状类型（矩形工具=圆角矩形，椭圆/线条/曲线各有对应形态）。
    pub shape_draw_kind: crate::NodeShape,
    /// 形状工具画完一个后是否保持激活（"重复当前工具"）。
    pub repeat_shape: bool,
    /// 套索选择：自由圈选节点，松手后选中多边形内的所有节点。
    pub lasso_mode: bool,
    selected_free_arrow: Option<usize>,
    /// 当前选中的手绘草图下标。
    selected_sketch: Option<usize>,
    /// 当前选中的平滑曲线下标。
    selected_curve: Option<usize>,
    /// 当前选中的无箭头直线下标。
    selected_line: Option<usize>,
    /// 当前选中的拱形贝塞尔曲线下标。
    selected_bezier: Option<usize>,
    /// 多选的自由图元下标（全选/框选/套索批量选中，用于批量删除与高亮）。
    pub selected_free_arrows: HashSet<usize>,
    pub selected_sketches: HashSet<usize>,
    pub selected_curves: HashSet<usize>,
    pub selected_lines: HashSet<usize>,
    pub selected_beziers: HashSet<usize>,
    /// 新建连线是否启用自动避障：连线不得穿过中间节点，必须绕行。
    pub auto_avoid: bool,
    /// 重复当前工具：画完一条线后保持工具激活可连续画；关闭则退回选择模式。
    pub repeat_connector: bool,
    /// 拖动时是否吸附其它节点的边/中心。
    pub snap_enabled: bool,
    /// 没有智能对齐命中时，是否把节点吸附到网格。
    pub grid_snap_enabled: bool,
    /// 是否显示右下角小地图。
    pub minimap_open: bool,
    /// 画布底纹。
    pub background: CanvasBackground,
    /// 是否显示网格/底纹；关闭后只保留纯底色。
    pub show_grid: bool,
    /// 网格间距（世界坐标像素），画布底纹与网格吸附共用。
    pub grid_step: f32,
    /// 自定义画布底色；None=跟随当前主题背景色。
    pub background_color: Option<Color32>,
    /// 页面尺寸（世界坐标像素），用于画布大小边框与打印分隔线。
    pub page_size: Vec2,
    /// 是否显示页面边框（设置画布大小后显示）。
    pub show_page_border: bool,
    /// 是否显示打印分隔线（按页面尺寸循环的虚线）。
    pub show_print_breaks: bool,
    /// 画布水印。
    pub watermark: CanvasWatermark,
    drag: Option<DragState>,
    link: Option<LinkState>,
    editing: Option<TextEditState>,
    editing_label: Option<LabelEditState>,
    editing_free_text: Option<FreeTextEditState>,
    clipboard: Option<GraphClipboard>,
    /// 格式刷暂存样式。
    style_brush: Option<NodeStyleOverride>,
    /// 新插入预设后，请求右侧抽屉把改名输入框聚焦一次。
    rename_request: Option<NodeId>,
    /// 当前打开的右键菜单。
    context_menu: Option<ContextMenuState>,
    /// 代码节点设置浮层是否展开。
    code_settings_open: Option<NodeId>,
    /// 复制成功轻提示的结束时间（egui 全局秒）。
    copy_toast_until: Option<f64>,
    /// 右键菜单请求切换到样式页。
    open_style_panel_request: bool,
    /// 单击超链接节点 / 右键「在浏览器中打开链接」请求打开的地址。
    open_url_request: Option<String>,
    /// 双击图表节点 / 右键「编辑图表」请求打开图表编辑弹窗。
    chart_edit_request: Option<NodeId>,
    /// 双击地图节点 / 右键「更换地图」请求打开地图选择弹窗。
    map_edit_request: Option<NodeId>,
    /// 双击公式节点 / 右键「编辑公式」请求打开公式编辑弹窗。
    formula_edit_request: Option<NodeId>,
    /// 侧栏拖入时的落点预览。
    pub ghost: Option<NodeGhost>,
    /// 拖拽浮层缓动后的屏幕位置（跟随指针，带阻尼）。
    pub ghost_eased_pos: Option<Pos2>,
    /// 抬起动画进度 0..1：刚按下时从 0 平滑升到 1，用于缩放与阴影。
    pub ghost_lift: f32,
    /// 落点涟漪：(屏幕位置, 起始时间)。
    pub drop_ripples: Vec<(Pos2, f64)>,
    /// 撤销/重做快照，存的是文档的 @node/@edge 源码。
    history: Vec<String>,
    future: Vec<String>,
    /// 当前对齐参考线，拖动结束后清空。
    guides: Vec<AlignGuide>,
    /// 最近一次画布矩形；右侧抽屉新增节点时用它算视野中心。
    pub last_rect: Option<Rect>,
}

impl Default for ArchitectureCanvas {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
            selected: None,
            selected_edge: None,
            selected_group: None,
            selected_frame: None,
            selected_nodes: HashSet::new(),
            default_edge_style: crate::EdgeStyle::Bezier,
            free_arrow_mode: false,
            freehand_mode: false,
            curve_mode: false,
            // 默认关闭：选择工具下空白处拖拽用于框选多个节点（经典编辑器行为）。
            shape_draw_mode: false,
            line_draw_mode: false,
            bezier_draw_mode: false,
            shape_draw_kind: crate::NodeShape::Rounded,
            repeat_shape: true,
            lasso_mode: false,
            selected_free_arrow: None,
            selected_sketch: None,
            selected_curve: None,
            selected_line: None,
            selected_bezier: None,
            selected_free_arrows: HashSet::new(),
            selected_sketches: HashSet::new(),
            selected_curves: HashSet::new(),
            selected_lines: HashSet::new(),
            selected_beziers: HashSet::new(),
            auto_avoid: true,
            repeat_connector: true,
            snap_enabled: true,
            grid_snap_enabled: false,
            minimap_open: false,
            background: CanvasBackground::Grid,
            show_grid: true,
            grid_step: 20.0,
            background_color: None,
            page_size: vec2(1123.0, 794.0),
            show_page_border: false,
            show_print_breaks: false,
            watermark: CanvasWatermark::default(),
            drag: None,
            link: None,
            editing: None,
            editing_label: None,
            editing_free_text: None,
            clipboard: None,
            style_brush: None,
            rename_request: None,
            context_menu: None,
            code_settings_open: None,
            copy_toast_until: None,
            open_style_panel_request: false,
            open_url_request: None,
            chart_edit_request: None,
            map_edit_request: None,
            formula_edit_request: None,
            ghost: None,
            ghost_eased_pos: None,
            ghost_lift: 0.0,
            drop_ripples: Vec::new(),
            history: Vec::new(),
            future: Vec::new(),
            guides: Vec::new(),
            last_rect: None,
        }
    }
}

/// 画布底纹。空白与条纹是用户明确要求的两种；其余作为补充预设。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasBackground {
    /// 点阵底纹。
    Dots,
    /// 完全空白，只有主题底色。
    Blank,
    /// 细密条纹网格（参考截图的网格纸）。
    Stripes,
    /// 田字格：20px 细格 + 每 4 格一条粗线。
    #[default]
    Grid,
    /// 交替明暗的棋盘格。
    Checker,
}

impl CanvasBackground {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dots => "点阵背景",
            Self::Blank => "空白背景",
            Self::Stripes => "条纹背景",
            Self::Grid => "田字格背景",
            Self::Checker => "棋盘背景",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Dots,
            Self::Blank,
            Self::Stripes,
            Self::Grid,
            Self::Checker,
        ]
    }

    pub fn next(self) -> Self {
        let all = Self::all();
        let i = all.iter().position(|v| *v == self).unwrap_or(0);
        all[(i + 1) % all.len()]
    }
}

/// 从侧栏拖入画布时显示的节点预览。
#[derive(Clone, Debug, PartialEq)]
pub struct NodeGhost {
    pub shape: crate::NodeShape,
    pub size: Vec2,
    pub style: NodeStyleOverride,
    /// 基本图形形状：拖拽预览与插入后轮廓一致。
    pub glyph: Option<crate::ShapeGlyph>,
}

/// 一帧画布的结果。`changed` 表示节点位置或边发生了真实修改。
pub struct CanvasResponse {
    pub rect: Rect,
    pub response: Response,
    pub changed: bool,
    /// 右键菜单请求跳到样式页。
    pub open_style_panel: bool,
    /// 本帧用户单击了超链接节点（或右键菜单选了打开链接），应用层负责用系统浏览器打开。
    pub open_url: Option<String>,
}

/// 占满剩余可用区域的大 Response；egui 0.37 兼容封装。
pub fn allocate_large_response(ui: &mut egui::Ui, sense: Sense) -> (Rect, Response) {
    let size = ui.available_size_before_wrap();
    ui.allocate_exact_size(size, sense)
}

/// 滚动量 → 画布平移量。macOS 的自然滚动已经把系统方向带进 delta，
/// 直接同向平移才符合“手指向上滑，内容向上走”；其它平台沿用反向平移。
pub fn pan_delta_for_scroll(scroll: Vec2, natural_scroll: bool) -> Vec2 {
    if natural_scroll { scroll } else { -scroll }
}

/// draw_* 只拿到 &Self，没有 rect；从缓存里取。首帧 show 已经写了缓存。
fn rect_min(canvas: &ArchitectureCanvas) -> Pos2 {
    canvas
        .last_rect
        .map(|r| r.min)
        .unwrap_or_else(|| Pos2::ZERO)
}
