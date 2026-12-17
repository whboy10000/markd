//! 自绘画布：大响应区 + egui Painter + TSTransform 平移缩放。
//!
//! egui 0.37 没有内建 `Ui::allocate_large_response`，这里用
//! `available_size_before_wrap` + `allocate_exact_size` 封装同名函数，语义一致：
//! 把剩余可用区域整块占下来，所有命中检测都由这一个 Response 负责。

use crate::{
    AlignGuide, AnchorSide, ArchEdge, ArchNode, ArchitectureGraph, ArchitectureStyle, ArrowEnd,
    EdgeRoute, FrameId, FrameKind, GroupId, LayoutMode, NodeId, NodeStyleOverride, bezier_points,
    edge_route, hit_anchor, hit_edge, hit_waypoint, route_midpoint, route_tangents,
    snap_node_position,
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

/// 代码节点设置里使用的开关按钮：左侧文字，右侧胶囊开关。
fn code_switch(ui: &mut egui::Ui, label: &str, value: &mut bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(160.0, 24.0), Sense::click());
    let pill = Rect::from_min_size(
        pos2(rect.right() - 38.0, rect.center().y - 9.0),
        vec2(34.0, 18.0),
    );
    let track = if *value {
        Color32::from_rgb(0x2F, 0x6F, 0xED)
    } else {
        Color32::from_rgb(0xE5, 0xE7, 0xEB)
    };
    let knob = Color32::WHITE;
    ui.painter().rect_filled(pill, 9.0, track);
    let knob_x = if *value {
        pill.right() - 9.0
    } else {
        pill.left() + 9.0
    };
    ui.painter()
        .circle_filled(pos2(knob_x, pill.center().y), 7.0, knob);
    ui.painter().text(
        pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    let mut response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response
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
enum ResizeHandle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DragState {
    /// 一起拖动所有已选节点；starts 记录各节点拖拽起点，primary 用于吸附判断。
    Node {
        primary: NodeId,
        starts: Vec<(NodeId, Vec2)>,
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
    /// 拖动代码节点的八向缩放手柄。
    Resize {
        id: NodeId,
        handle: ResizeHandle,
        start_rect: Rect,
        start_pointer: Vec2,
    },
    Pan,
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
    /// 新建连线是否启用自动避障（当前映射为正交折线）。
    pub auto_avoid: bool,
    /// 拖动时是否吸附其它节点的边/中心。
    pub snap_enabled: bool,
    /// 没有智能对齐命中时，是否把节点吸附到网格。
    pub grid_snap_enabled: bool,
    /// 是否显示右下角小地图。
    pub minimap_open: bool,
    /// 画布底纹。
    pub background: CanvasBackground,
    drag: Option<DragState>,
    link: Option<LinkState>,
    editing: Option<TextEditState>,
    editing_label: Option<LabelEditState>,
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
    /// 侧栏拖入时的落点预览。
    pub ghost: Option<NodeGhost>,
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
            auto_avoid: false,
            snap_enabled: true,
            grid_snap_enabled: false,
            minimap_open: false,
            background: CanvasBackground::Grid,
            drag: None,
            link: None,
            editing: None,
            editing_label: None,
            clipboard: None,
            style_brush: None,
            rename_request: None,
            context_menu: None,
            code_settings_open: None,
            copy_toast_until: None,
            open_style_panel_request: false,
            ghost: None,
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
}

/// 一帧画布的结果。`changed` 表示节点位置或边发生了真实修改。
pub struct CanvasResponse {
    pub rect: Rect,
    pub response: Response,
    pub changed: bool,
    /// 右键菜单请求跳到样式页。
    pub open_style_panel: bool,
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

impl ArchitectureCanvas {
    pub fn transform(&self) -> TSTransform {
        TSTransform::new(self.pan, self.zoom)
    }

    pub fn screen_to_world(&self, canvas_min: Pos2, screen: Pos2) -> Vec2 {
        let local = screen - canvas_min;
        self.transform()
            .inverse()
            .mul_pos(pos2(local.x, local.y))
            .to_vec2()
    }

    pub fn world_to_screen(&self, canvas_min: Pos2, world: Vec2) -> Pos2 {
        canvas_min + self.transform().mul_pos(pos2(world.x, world.y)).to_vec2()
    }

    pub fn reset_view(&mut self) {
        self.pan = Vec2::ZERO;
        self.zoom = 1.0;
    }

    /// 以指针位置为锚点缩放：捏合/触控板缩放都走这里，锚点下的世界坐标保持不动。
    pub fn zoom_at(&mut self, canvas_min: Pos2, pointer: Pos2, factor: f32) -> bool {
        let (factor, clamped) = if factor.is_finite() && factor > 0.0 {
            (factor, false)
        } else {
            (1.0, true)
        };
        let world = self.screen_to_world(canvas_min, pointer);
        let new_zoom = (self.zoom * factor).clamp(0.35, 2.5);
        let transform = TSTransform::new(self.pan, new_zoom);
        let new_screen = canvas_min + transform.mul_pos(pos2(world.x, world.y)).to_vec2();
        self.pan += pointer.to_vec2() - new_screen.to_vec2();
        self.zoom = new_zoom;
        !clamped && (factor - 1.0).abs() > 1e-4
    }

    /// 以可视区中心为锚点缩放，避免缩放后图形跑到角落。
    pub fn zoom_by(&mut self, factor: f32) {
        let center = self
            .last_rect
            .map(|r| r.center())
            .unwrap_or_else(|| pos2(0.0, 0.0));
        let min = self.last_rect.map(|r| r.min).unwrap_or_default();
        self.zoom_at(min, center, factor);
    }

    /// 格式刷：从当前选中的第一个节点取样式。
    pub fn copy_style_from_selection(&mut self, graph: &ArchitectureGraph) -> bool {
        let id = self.selected_nodes.iter().next().copied().or(self.selected);
        let Some(node) = id.and_then(|id| graph.node(id)) else {
            return false;
        };
        self.style_brush = Some(node.style.clone());
        true
    }

    /// 把暂存的样式刷到当前多选节点。
    pub fn apply_style_brush(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let Some(brush) = self.style_brush.clone() else {
            return false;
        };
        if self.selected_nodes.is_empty() {
            return false;
        }
        self.push_history(graph);
        let mut changed = false;
        for id in &self.selected_nodes {
            if let Some(node) = graph.node_mut(*id) {
                if node.style != brush {
                    node.style = brush.clone();
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn clear_node_style(&mut self, graph: &mut ArchitectureGraph) -> bool {
        if self.selected_nodes.is_empty() {
            return false;
        }
        self.push_history(graph);
        let mut changed = false;
        for id in &self.selected_nodes {
            if let Some(node) = graph.node_mut(*id) {
                if !node.style.is_empty() {
                    node.style = NodeStyleOverride::default();
                    changed = true;
                }
            }
        }
        changed
    }

    /// 右键命中判定：按“框标题 → 分组 → 节点 → 连线 → 空白”的层级。
    pub fn context_target_at(
        &self,
        graph: &ArchitectureGraph,
        screen: Pos2,
        rect: Rect,
    ) -> ContextTarget {
        let transform = self.transform();
        let world = self.screen_to_world(rect.min, screen);
        if let Some(id) = graph.frame_at_header(world) {
            return ContextTarget::Frame(id);
        }
        if let Some(id) = graph.group_at(world) {
            return ContextTarget::Group(id);
        }
        if let Some(id) = graph.hit_node(world) {
            return ContextTarget::Node(id);
        }
        if let Some((idx, _)) = hit_waypoint(graph, screen, rect.min, &transform, 9.0) {
            return ContextTarget::Edge(graph.edges()[idx].clone());
        }
        if let Some(edge) = hit_edge(graph, screen, rect.min, &transform, 8.0) {
            return ContextTarget::Edge(edge);
        }
        ContextTarget::Blank
    }

    /// 应用整图模板：当前图会被替换，但可以先撤销回退。
    pub fn apply_template(&mut self, graph: &mut ArchitectureGraph, template: crate::TemplateKind) {
        self.push_history(graph);
        *graph = ArchitectureGraph::from_source(template.source());
        self.clear_selection();
    }

    pub fn take_rename_request(&mut self) -> Option<NodeId> {
        self.rename_request.take()
    }

    /// 图形库预设：放到指定世界坐标，带尺寸和样式覆盖。
    pub fn add_preset_at(
        &mut self,
        graph: &mut ArchitectureGraph,
        world_center: Vec2,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
    ) -> NodeId {
        let pos = world_center - size * 0.5;
        self.push_history(graph);
        let id = graph.add_node_with_size(pos, size, text, shape);
        if let Some(node) = graph.node_mut(id) {
            node.style = style;
        }
        self.select_single(id);
        self.rename_request = Some(id);
        id
    }

    /// 图形库预设：放到视野中心附近，带尺寸和样式覆盖。
    pub fn add_preset_node(
        &mut self,
        graph: &mut ArchitectureGraph,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        // 连续插入时轻微错开，避免新预设完全盖住上一个。
        let stagger = (graph.node_count() % 5) as f32 * 22.0;
        self.add_preset_at(
            graph,
            world + vec2(stagger, stagger),
            text,
            shape,
            size,
            style,
        )
    }

    /// 右侧抽屉新增节点时放到当前视野中央。
    pub fn add_node_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        text: impl Into<String>,
        shape: crate::NodeShape,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        self.push_history(graph);
        let id = graph.add_node(world - vec2(84.0, 32.0), text, shape);
        self.select_single(id);
        self.rename_request = Some(id);
        id
    }

    /// 插入代码块并立即进入原位编辑。
    pub fn add_code_node_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        style: &ArchitectureStyle,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let size = vec2(320.0, 180.0);
        self.push_history(graph);
        let id = graph.add_node_with_size(world - size * 0.5, size, "", crate::NodeShape::Rect);
        if let Some(node) = graph.node_mut(id) {
            node.is_code_block = true;
            node.code_language = "Plain Text".to_string();
            node.code_show_line_numbers = false;
            node.code_word_wrap = false;
            node.style.font_family = Some("等宽字体".to_string());
            node.style.font_size = Some(13.0);
            node.style.fill = Some(Color32::from_rgb(0xF3, 0xF5, 0xF9));
            node.style.text_color = Some(style.text);
            node.style.h_align = Some(crate::TextAlignH::Left);
            node.style.v_align = Some(crate::TextAlignV::Top);
        }
        self.select_single(id);
        self.editing = None;
        id
    }

    /// 记录一次快照；后续 undo 会回到这里。连续相同快照不重复入栈。
    pub fn push_history(&mut self, graph: &ArchitectureGraph) {
        let src = graph.to_source();
        if self.history.last() == Some(&src) {
            return;
        }
        self.history.push(src);
        if self.history.len() > 100 {
            self.history.remove(0);
        }
        self.future.clear();
    }

    pub fn undo(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let Some(prev) = self.history.pop() else {
            return false;
        };
        self.future.push(graph.to_source());
        *graph = ArchitectureGraph::from_source(&prev);
        self.prune_selection(graph);
        true
    }

    pub fn redo(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.history.push(graph.to_source());
        *graph = ArchitectureGraph::from_source(&next);
        self.prune_selection(graph);
        true
    }

    fn prune_selection(&mut self, graph: &ArchitectureGraph) {
        self.selected_nodes.retain(|id| graph.node(*id).is_some());
        self.selected = self.selected_nodes.iter().next().copied();
        if let Some(edge) = self.selected_edge.as_ref() {
            if graph.node(edge.from).is_none() || graph.node(edge.to).is_none() {
                self.selected_edge = None;
            }
        }
    }

    fn select_single(&mut self, id: NodeId) {
        self.clear_selection();
        self.selected = Some(id);
        self.selected_nodes.insert(id);
    }

    fn toggle_selected(&mut self, id: NodeId) {
        if !self.selected_nodes.remove(&id) {
            self.selected_nodes.insert(id);
        }
        self.selected = self.selected_nodes.iter().next().copied();
    }

    /// 删除当前选中的连线，返回是否真的删掉了一条。
    pub fn delete_selected_edge(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let Some(edge) = self.selected_edge.clone() else {
            return false;
        };
        self.push_history(graph);
        let removed = graph.remove_edge(edge.from, edge.to);
        if removed {
            self.selected_edge = None;
        }
        removed
    }

    /// 删除当前选中的节点（包含多选）；相关连线会被数据层一并清掉。
    pub fn delete_selected_nodes(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let mut ids: Vec<NodeId> = self.selected_nodes.iter().copied().collect();
        if ids.is_empty() {
            ids.extend(self.selected);
        }
        if ids.is_empty() {
            return false;
        }
        self.push_history(graph);
        let mut removed = false;
        for id in ids {
            removed |= graph.remove_node(id);
        }
        if removed {
            self.clear_selection();
        }
        removed
    }

    /// 单节点删除保留旧入口，内部走统一的多选删除。
    pub fn delete_selected_node(&mut self, graph: &mut ArchitectureGraph) -> bool {
        self.delete_selected_nodes(graph)
    }

    pub fn select_all(&mut self, graph: &ArchitectureGraph) {
        self.clear_selection();
        for (id, _) in graph.nodes() {
            self.selected_nodes.insert(id);
        }
        self.selected = self.selected_nodes.iter().next().copied();
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selected_edge = None;
        self.selected_group = None;
        self.selected_frame = None;
        self.selected_nodes.clear();
    }

    /// 只清节点选择，保留当前选中的边（拖动拐点时用）。
    pub fn clear_node_selection(&mut self) {
        self.selected = None;
        self.selected_nodes.clear();
    }

    fn selection_center(&self, graph: &ArchitectureGraph) -> Option<Vec2> {
        let mut sum = Vec2::ZERO;
        let mut count = 0.0;
        for id in &self.selected_nodes {
            if let Some(node) = graph.node(*id) {
                sum += node.center();
                count += 1.0;
            }
        }
        if count > 0.0 {
            Some(sum / count)
        } else {
            self.selected
                .and_then(|id| graph.node(id))
                .map(|n| n.center())
        }
    }

    /// Ctrl+C：把选中节点（含它们之间的边）复制到内部剪贴板。
    pub fn copy_selection(&mut self, graph: &ArchitectureGraph) -> bool {
        let center = self.selection_center(graph).unwrap_or_default();
        let selected: Vec<(NodeId, &ArchNode)> = graph
            .nodes()
            .filter(|(id, _)| self.selected_nodes.contains(id))
            .collect();
        if selected.is_empty() {
            return false;
        }
        let mut index = HashMap::new();
        let mut nodes = Vec::new();
        for (i, (id, node)) in selected.into_iter().enumerate() {
            index.insert(id, i);
            nodes.push(ClipboardNode {
                node: node.clone(),
                offset: node.center() - center,
            });
        }
        let mut edges = Vec::new();
        for edge in graph.edges() {
            if let (Some(a), Some(b)) = (index.get(&edge.from), index.get(&edge.to)) {
                edges.push((*a, *b));
            }
        }
        self.clipboard = Some(GraphClipboard { nodes, edges });
        true
    }

    /// 选中节点的可复制文本；代码节点取代码正文，其余节点取节点文字。
    pub fn selected_text(&self, graph: &ArchitectureGraph) -> String {
        let ids: Vec<NodeId> = if self.selected_nodes.is_empty() {
            self.selected.into_iter().collect()
        } else {
            self.selected_nodes.iter().copied().collect()
        };
        ids.iter()
            .filter_map(|id| graph.node(*id))
            .map(|node| node.text.clone())
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Ctrl+V：以指针所在世界坐标为粘贴中心。
    pub fn paste_at(&mut self, graph: &mut ArchitectureGraph, at: Vec2) -> bool {
        let Some(clip) = self.clipboard.clone() else {
            return false;
        };
        self.push_history(graph);
        self.clear_selection();
        let mut ids = vec![None; clip.nodes.len()];
        for (i, item) in clip.nodes.iter().enumerate() {
            let pos = at + item.offset - item.node.size * 0.5;
            let id = graph.add_node(pos, item.node.text.clone(), item.node.shape);
            if let Some(node) = graph.node_mut(id) {
                node.size = item.node.size;
            }
            ids[i] = Some(id);
            self.selected_nodes.insert(id);
        }
        for (a, b) in clip.edges {
            if let (Some(a), Some(b)) = (ids[a], ids[b]) {
                graph.connect(a, b);
            }
        }
        self.selected = self.selected_nodes.iter().next().copied();
        true
    }

    /// 抽屉里的粘贴按钮：以当前视野中心为落点。
    pub fn paste_at_view_center(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let at = self.screen_to_world(min, center);
        self.paste_at(graph, at)
    }

    /// Ctrl+D：在原位置右下角快速复制一份。
    pub fn duplicate_selection(&mut self, graph: &mut ArchitectureGraph) -> bool {
        if !self.copy_selection(graph) {
            return false;
        }
        let center = self.selection_center(graph).unwrap_or_default() + vec2(28.0, 28.0);
        self.paste_at(graph, center)
    }

    /// Ctrl+G：把当前多选节点打包成一个分组。
    pub fn group_selection(&mut self, graph: &mut ArchitectureGraph) -> bool {
        if self.selected_nodes.len() < 2 {
            return false;
        }
        self.push_history(graph);
        let ids: Vec<NodeId> = self.selected_nodes.iter().copied().collect();
        let label = format!("分组 {}", graph.groups().count() + 1);
        let id = graph.add_group(label, &ids);
        self.selected_group = Some(id);
        true
    }

    pub fn ungroup_selected(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let Some(id) = self.selected_group else {
            return false;
        };
        self.push_history(graph);
        let removed = graph.remove_group(id);
        if removed {
            self.selected_group = None;
        }
        removed
    }

    /// 在视野中央加一个背景框或便签。
    pub fn add_frame_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        kind: FrameKind,
        label: &str,
    ) -> FrameId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let size = if kind == FrameKind::Region {
            vec2(360.0, 240.0)
        } else {
            vec2(210.0, 130.0)
        };
        self.push_history(graph);
        let min = world - size * 0.5;
        let rect = Rect::from_min_size(pos2(min.x, min.y), size);
        let id = graph.add_frame(kind, rect, label);
        self.selected_frame = Some(id);
        self.clear_node_selection();
        id
    }

    pub fn apply_layout(&mut self, graph: &mut ArchitectureGraph, mode: LayoutMode) -> bool {
        let ids: Vec<NodeId> = if self.selected_nodes.is_empty() {
            Vec::new()
        } else {
            self.selected_nodes.iter().copied().collect()
        };
        self.push_history(graph);
        graph.auto_layout(&ids, mode)
    }

    /// 文档块里的只读渲染：按节点外接矩形自动缩放居中，不显示锚点，也不处理拖拽。
    pub fn draw_readonly(
        ui: &mut egui::Ui,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        size: Vec2,
    ) -> Response {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let bounds = graph.bounds_or_default();
        let pad = 18.0_f32;
        let avail_w = (rect.width() - pad * 2.0).max(1.0);
        let avail_h = (rect.height() - pad * 2.0).max(1.0);
        let zoom = (avail_w / bounds.width().max(1.0))
            .min(avail_h / bounds.height().max(1.0))
            .clamp(0.2, 1.0);
        let used_w = bounds.width() * zoom;
        let used_h = bounds.height() * zoom;
        // pan 是相对画布左上角的局部偏移；world_to_screen 会再加 rect.min，
        // 这里不能再把 rect.left()/top() 算进去，否则预览图会整体右下偏移并被裁切。
        let pan = vec2(
            pad + (avail_w - used_w) * 0.5 - bounds.min.x * zoom,
            pad + (avail_h - used_h) * 0.5 - bounds.min.y * zoom,
        );
        let canvas = Self {
            pan,
            zoom,
            last_rect: Some(rect),
            ..Default::default()
        };
        let painter = ui.painter().with_clip_rect(rect);
        Self::draw_background(
            &painter,
            rect,
            style,
            canvas.pan,
            canvas.zoom,
            canvas.background,
        );
        Self::draw_frames(&painter, graph, style, &canvas);
        Self::draw_groups(&painter, graph, style, &canvas);
        Self::draw_edges(&painter, graph, style, &canvas, None);
        Self::draw_nodes(&painter, graph, style, &canvas, None, false);
        if graph.node_count() == 0 {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "空架构图",
                FontId::proportional(style.font_size),
                style.text,
            );
        }
        response
    }

    /// 绘制整块画布并处理交互。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
        style: &ArchitectureStyle,
        icon_cache: &mut markd_ui_icons::icons::IconCache,
    ) -> CanvasResponse {
        let (rect, response) = allocate_large_response(ui, Sense::click_and_drag());
        self.last_rect = Some(rect);
        let painter = ui.painter().with_clip_rect(rect);
        let mut changed = false;

        // Ctrl/Cmd + 滚轮、触控板双指捏合都能缩放；普通滚轮/双指滑动平移画布。
        if response.hovered() {
            let (zoom_delta, scroll, ctrl) = ui.input(|i| {
                (
                    i.zoom_delta(),
                    i.smooth_scroll_delta,
                    i.modifiers.ctrl || i.modifiers.mac_cmd,
                )
            });
            let pinching = (zoom_delta - 1.0).abs() > 1e-4;
            if pinching {
                let pointer = ui
                    .input(|i| i.pointer.hover_pos())
                    .unwrap_or_else(|| rect.center());
                self.zoom_at(rect.min, pointer, zoom_delta);
            } else if !ctrl && scroll != Vec2::ZERO {
                // macOS 的自然滚动 delta 已经带系统方向，同向平移才是“所指即所动”。
                self.pan += pan_delta_for_scroll(scroll, cfg!(target_os = "macos"));
            }
        }

        let transform = self.transform();
        let minimap_rect = Self::minimap_rect(rect);
        let space_down = ui.input(|i| i.key_down(Key::Space));

        if response.drag_started() && !response.double_clicked() {
            // 任何画布拖动都先保存并退出文本编辑，避免 TextEdit 浮层停在旧位置。
            self.commit_editing(graph);
            let pointer = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()));
            if let Some(p) = pointer {
                if self.minimap_open && minimap_rect.contains(p) {
                    self.jump_to_minimap(graph, rect, minimap_rect, p);
                } else if let Some((id, handle)) = self.hit_resize_handle(graph, rect.min, p, RESIZE_HANDLE_HIT_RADIUS) {
                    if let Some(node) = graph.node(id) {
                        self.push_history(graph);
                        self.drag = Some(DragState::Resize {
                            id,
                            handle,
                            start_rect: node.rect(),
                            start_pointer: self.screen_to_world(rect.min, p),
                        });
                    }
                } else if let Some((edge_idx, waypoint_idx)) =
                    hit_waypoint(graph, p, rect.min, &transform, 9.0)
                {
                    let edge = graph.edges()[edge_idx].clone();
                    self.selected_edge = Some(edge.clone());
                    self.clear_node_selection();
                    self.push_history(graph);
                    self.drag = Some(DragState::Waypoint {
                        from: edge.from,
                        to: edge.to,
                        index: waypoint_idx,
                    });
                } else if let Some((id, side)) = hit_anchor(graph, p, rect.min, &transform, 9.0) {
                    let anchor = graph
                        .node(id)
                        .map(|n| crate::anchor_pos(n, side))
                        .unwrap_or_default();
                    self.selected_edge = None;
                    self.link = Some(LinkState {
                        from: id,
                        side,
                        current: anchor,
                    });
                } else {
                    let world = self.screen_to_world(rect.min, p);
                    let middle = response.drag_started_by(PointerButton::Middle);
                    if let Some(id) = graph.frame_at_header(world) {
                        let start = world;
                        self.clear_selection();
                        self.selected_frame = Some(id);
                        self.push_history(graph);
                        self.drag = Some(DragState::Frame {
                            id,
                            start,
                            applied: Vec2::ZERO,
                        });
                    } else if let Some(id) = graph.group_at(world) {
                        let start = world;
                        self.clear_selection();
                        self.selected_group = Some(id);
                        self.push_history(graph);
                        self.drag = Some(DragState::Group {
                            id,
                            start,
                            applied: Vec2::ZERO,
                        });
                    } else if let Some(id) = graph.hit_node(world) {
                        let shift = ui.input(|i| i.modifiers.shift);
                        if shift {
                            self.toggle_selected(id);
                        } else if !self.selected_nodes.contains(&id) {
                            self.select_single(id);
                        }
                        self.selected_edge = None;
                        let starts = self
                            .selected_nodes
                            .iter()
                            .filter_map(|id| graph.node(*id).map(|n| (*id, n.pos)))
                            .collect();
                        self.push_history(graph);
                        self.drag = Some(DragState::Node {
                            primary: id,
                            starts,
                        });
                    } else if space_down || middle {
                        self.clear_selection();
                        self.drag = Some(DragState::Pan);
                    } else {
                        let additive = ui.input(|i| i.modifiers.shift);
                        if !additive {
                            self.clear_selection();
                        }
                        self.drag = Some(DragState::Marquee {
                            start: world,
                            current: world,
                            additive,
                        });
                    }
                }
            }
        }

        if response.dragged() {
            let delta = response.drag_delta();
            // 先算好指针世界坐标，match 里就不能再借 self。
            let dragged_world = response
                .interact_pointer_pos()
                .map(|p| self.screen_to_world(rect.min, p));
            match self.drag {
                Some(DragState::Node {
                    primary,
                    ref starts,
                }) => {
                    // 用总拖拽量而不是逐帧 delta，吸附才不会被上一帧偏移污染。
                    let total = response.total_drag_delta().unwrap_or(delta);
                    let start_primary = starts
                        .iter()
                        .find(|(id, _)| *id == primary)
                        .map(|(_, p)| *p)
                        .unwrap_or_default();
                    let desired = start_primary + total / self.zoom;
                    let (snapped, guides) = if self.snap_enabled {
                        snap_node_position(graph, primary, desired, 8.0 / self.zoom)
                    } else {
                        (desired, Vec::new())
                    };
                    let mut shift = snapped - start_primary;
                    if shift.length() < 0.01 && self.grid_snap_enabled {
                        let grid = style.grid_step;
                        shift = vec2(
                            (desired.x / grid).round() * grid - start_primary.x,
                            (desired.y / grid).round() * grid - start_primary.y,
                        );
                    }
                    for (id, start) in starts.iter() {
                        if let Some(node) = graph.node_mut(*id) {
                            let pos = *start + shift;
                            if (node.pos - pos).length() > 0.01 {
                                node.pos = pos;
                                changed = true;
                            }
                        }
                    }
                    self.guides = guides;
                }
                Some(DragState::Marquee {
                    start: _,
                    additive: _,
                    ref mut current,
                }) => {
                    if let Some(world) = dragged_world {
                        *current = world;
                    }
                }
                Some(DragState::Waypoint { from, to, index }) => {
                    if let Some(world) = dragged_world {
                        if let Some(point) = graph
                            .edge_mut(from, to)
                            .and_then(|e| e.waypoints.get_mut(index))
                        {
                            *point = world;
                            changed = true;
                        }
                    }
                }
                Some(DragState::Group {
                    id,
                    start,
                    ref mut applied,
                }) => {
                    if let Some(world) = dragged_world {
                        let target = world - start;
                        let delta = target - *applied;
                        changed |= graph.move_group(id, delta);
                        *applied = target;
                    }
                }
                Some(DragState::Frame {
                    id,
                    start,
                    ref mut applied,
                }) => {
                    if let Some(world) = dragged_world {
                        let target = world - start;
                        let delta = target - *applied;
                        if let Some(frame) = graph.frame_mut(id) {
                            frame.rect = frame.rect.translate(delta);
                            changed = true;
                        }
                        *applied = target;
                    }
                }
                Some(DragState::Resize {
                    id,
                    handle,
                    start_rect,
                    start_pointer,
                }) => {
                    if let (Some(world), Some(node)) =
                        (dragged_world, graph.node_mut(id))
                    {
                        let delta = world - start_pointer;
                        let mut min = start_rect.min;
                        let mut max = start_rect.max;
                        use ResizeHandle::*;
                        match handle {
                            NorthWest | West | SouthWest => {
                                min.x = (min.x + delta.x).min(max.x - CODE_MIN_W);
                            }
                            _ => {}
                        }
                        match handle {
                            NorthWest | North | NorthEast => {
                                min.y = (min.y + delta.y).min(max.y - CODE_MIN_H);
                            }
                            _ => {}
                        }
                        match handle {
                            NorthEast | East | SouthEast => {
                                max.x = (max.x + delta.x).max(min.x + CODE_MIN_W);
                            }
                            _ => {}
                        }
                        match handle {
                            SouthWest | South | SouthEast => {
                                max.y = (max.y + delta.y).max(min.y + CODE_MIN_H);
                            }
                            _ => {}
                        }
                        if max.x - min.x < CODE_MIN_W {
                            max.x = min.x + CODE_MIN_W;
                        }
                        if max.y - min.y < CODE_MIN_H {
                            max.y = min.y + CODE_MIN_H;
                        }
                        let new_pos = vec2(min.x, min.y);
                        let new_size = vec2(max.x - min.x, max.y - min.y);
                        if (node.pos - new_pos).length() > 0.01 || (node.size - new_size).length() > 0.01 {
                            node.pos = new_pos;
                            node.size = new_size;
                            changed = true;
                        }
                    }
                }
                Some(DragState::Pan) | None => self.pan += delta,
            }
            // 拖动过程中若仍处于编辑态，浮层必须跟着节点走。
            if let Some(edit_id) = self.editing.as_ref().map(|edit| edit.id) {
                let new_pos = graph
                    .node(edit_id)
                    .map(|node| self.world_to_screen(rect.min, node.pos));
                if let (Some(edit), Some(pos)) = (self.editing.as_mut(), new_pos) {
                    edit.pos = pos;
                }
            }
            if self.link.is_some() {
                let pointer = response
                    .interact_pointer_pos()
                    .or_else(|| ui.input(|i| i.pointer.hover_pos()));
                if let Some(p) = pointer {
                    // 先算完世界坐标再拿 &mut link，避免同时借用 self。
                    let current = self.screen_to_world(rect.min, p);
                    if let Some(link) = self.link.as_mut() {
                        link.current = current;
                    }
                }
            }
        }

        if response.drag_stopped() {
            if let Some(link) = self.link.take() {
                if let Some(to) = graph.hit_node(link.current) {
                    self.push_history(graph);
                    changed |= graph.connect(link.from, to);
                    let edge_style = if self.auto_avoid {
                        crate::EdgeStyle::Orthogonal
                    } else {
                        self.default_edge_style
                    };
                    if edge_style != crate::EdgeStyle::Bezier {
                        changed |= graph.set_edge_style(link.from, to, edge_style);
                    }
                }
            }
            if let Some(DragState::Marquee {
                start,
                current,
                additive,
            }) = self.drag.take()
            {
                if !additive {
                    self.clear_selection();
                }
                let box_rect =
                    Rect::from_two_pos(pos2(start.x, start.y), pos2(current.x, current.y));
                for (id, node) in graph.nodes() {
                    if box_rect.contains(pos2(node.center().x, node.center().y)) {
                        self.selected_nodes.insert(id);
                        changed = true;
                    }
                }
                self.selected = self.selected_nodes.iter().next().copied();
            }
            self.drag = None;
            self.guides.clear();
        }

        let pointer_world = ui
            .input(|i| i.pointer.hover_pos())
            .map(|p| self.screen_to_world(rect.min, p))
            .unwrap_or_default();
        let (ctrl, shift, meta) =
            ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift, i.modifiers.mac_cmd));
        if response.hovered() && (ctrl || meta) {
            if ui.input(|i| i.key_pressed(Key::G)) {
                changed |= self.group_selection(graph);
            } else if ui.input(|i| i.key_pressed(Key::A)) {
                self.select_all(graph);
            } else if ui.input(|i| i.key_pressed(Key::C)) {
                self.copy_selection(graph);
            } else if ui.input(|i| i.key_pressed(Key::V)) {
                changed |= self.paste_at(graph, pointer_world);
            } else if ui.input(|i| i.key_pressed(Key::D)) {
                changed |= self.duplicate_selection(graph);
            } else if ui.input(|i| i.key_pressed(Key::Z)) {
                if shift {
                    changed |= self.redo(graph);
                } else {
                    changed |= self.undo(graph);
                }
            } else if ui.input(|i| i.key_pressed(Key::Y)) {
                changed |= self.redo(graph);
            }
        }
        if response.hovered()
            && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            changed |= self.delete_selected_edge(graph);
            changed |= self.delete_selected_nodes(graph);
            if let Some(id) = self.selected_group {
                self.push_history(graph);
                changed |= graph.remove_group(id);
                self.selected_group = None;
            }
            if let Some(id) = self.selected_frame {
                self.push_history(graph);
                changed |= graph.remove_frame(id);
                self.selected_frame = None;
            }
        }

        if response.hovered() && ui.input(|i| i.pointer.secondary_clicked()) {
            if let Some(p) = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()))
            {
                let target = self.context_target_at(graph, p, rect);
                self.context_menu = Some(ContextMenuState { pos: p, target });
            }
        }

        if response.double_clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let world = self.screen_to_world(rect.min, p);
                if let Some(id) = graph.group_at(world) {
                    self.push_history(graph);
                    graph.toggle_group(id);
                } else if let Some(id) = graph.hit_node(world) {
                    if let Some(node) = graph.node(id) {
                        self.editing = Some(TextEditState {
                            id,
                            buffer: node.text.clone(),
                            pos: self.world_to_screen(rect.min, node.pos),
                        });
                    }
                } else if let Some(edge) = hit_edge(graph, p, rect.min, &transform, 8.0) {
                    self.selected_edge = Some(edge.clone());
                    self.clear_node_selection();
                    self.editing_label = Some(LabelEditState {
                        from: edge.from,
                        to: edge.to,
                        buffer: edge.label.clone(),
                        pos: p,
                    });
                }
            }
        }

        if response.clicked() {
            self.context_menu = None;
            if !response.double_clicked() {
                self.commit_editing(graph);
            }
            let p = response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.hover_pos()));
            if let Some(p) = p {
                if !(self.minimap_open && minimap_rect.contains(p)) {
                    let world = self.screen_to_world(rect.min, p);
                    let shift = ui.input(|i| i.modifiers.shift);
                    if let Some(id) = graph.hit_node(world) {
                        if shift {
                            self.toggle_selected(id);
                        } else {
                            self.select_single(id);
                        }
                        self.selected_edge = None;
                    } else if let Some(edge) = hit_edge(graph, p, rect.min, &transform, 8.0) {
                        self.clear_selection();
                        self.selected_edge = Some(edge);
                    } else if !shift {
                        self.clear_selection();
                    }
                }
            }
        }

        // 代码节点：单击/拖动是选择状态（四向移动）；八向控制点显示对应缩放光标；双击后由 TextEdit 接管。
        let editing_id = self.editing.as_ref().map(|edit| edit.id);
        let resize_cursor = |handle: ResizeHandle| match handle {
            ResizeHandle::NorthWest | ResizeHandle::SouthEast => CursorIcon::ResizeNwSe,
            ResizeHandle::NorthEast | ResizeHandle::SouthWest => CursorIcon::ResizeNeSw,
            ResizeHandle::North | ResizeHandle::South => CursorIcon::ResizeVertical,
            ResizeHandle::East | ResizeHandle::West => CursorIcon::ResizeHorizontal,
        };
        if response.hovered() && !space_down {
            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                let world = self.screen_to_world(rect.min, p);
                let resize_hit = self.hit_resize_handle(graph, rect.min, p, RESIZE_HANDLE_HIT_RADIUS);
                let on_code = graph.hit_node(world).is_some_and(|id| {
                    graph.node(id).is_some_and(|node| node.is_code_block)
                        && editing_id != Some(id)
                });
                if let Some((_, handle)) = resize_hit {
                    ui.ctx().set_cursor_icon(resize_cursor(handle));
                } else if on_code {
                    ui.ctx().set_cursor_icon(CursorIcon::Move);
                } else if self.editing.is_some() {
                    // 代码框外不再保留文本输入光标。
                    ui.ctx().set_cursor_icon(CursorIcon::Default);
                }
            }
        }
        match self.drag {
            Some(DragState::Resize { handle, .. }) => {
                ui.ctx().set_cursor_icon(resize_cursor(handle));
            }
            Some(DragState::Node { .. }) => {
                ui.ctx().set_cursor_icon(CursorIcon::Move);
            }
            _ => {}
        }

        Self::draw_background(&painter, rect, style, self.pan, self.zoom, self.background);
        Self::draw_frames(&painter, graph, style, self);
        Self::draw_groups(&painter, graph, style, self);
        Self::draw_guides(&painter, style, self);
        Self::draw_edges(&painter, graph, style, self, self.selected_edge.as_ref());
        Self::draw_nodes(
            &painter,
            graph,
            style,
            self,
            self.editing.as_ref().map(|edit| edit.id),
            true,
        );
        Self::draw_link(&painter, graph, style, self);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        Self::draw_ghost(&painter, rect, pointer, self);
        Self::draw_marquee(&painter, style, self);
        if self.minimap_open {
            Self::draw_minimap(&painter, graph, style, self, rect, minimap_rect);
        }
        self.show_code_toolbar(ui, graph, icon_cache);
        self.show_copy_toast(ui, rect);
        self.show_text_editor(ui, graph, style);
        self.show_label_editor(ui, graph);
        changed |= self.show_context_menu(ui, graph);
        let open_style_panel = self.open_style_panel_request;
        self.open_style_panel_request = false;

        CanvasResponse {
            rect,
            response,
            changed,
            open_style_panel,
        }
    }

    fn minimap_rect(rect: Rect) -> Rect {
        let size = vec2(184.0, 124.0);
        Rect::from_min_size(
            pos2(rect.right() - size.x - 12.0, rect.bottom() - size.y - 12.0),
            size,
        )
    }

    fn jump_to_minimap(&mut self, graph: &ArchitectureGraph, rect: Rect, minimap: Rect, p: Pos2) {
        let bounds = graph.bounds_or_default().expand(40.0);
        let local = vec2(
            (p.x - minimap.left()) / minimap.width().max(1.0),
            (p.y - minimap.top()) / minimap.height().max(1.0),
        );
        let world = vec2(
            bounds.min.x + local.x * bounds.width(),
            bounds.min.y + local.y * bounds.height(),
        );
        self.pan = rect.center().to_vec2() - world * self.zoom;
    }

    fn draw_marquee(painter: &egui::Painter, style: &ArchitectureStyle, canvas: &Self) {
        let Some(DragState::Marquee { start, current, .. }) = canvas.drag else {
            return;
        };
        let min = rect_min(canvas);
        let a = canvas.world_to_screen(min, start);
        let b = canvas.world_to_screen(min, current);
        let r = Rect::from_two_pos(a, b);
        // 框选用淡透明色；edge_halo 是不透明底衬，直接填充会把节点整块遮成白色。
        let selection = style.selection;
        let fill = Color32::from_rgba_premultiplied(
            selection.r(),
            selection.g(),
            selection.b(),
            (selection.a() as f32 * 0.18).round().max(16.0) as u8,
        );
        painter.rect_filled(r, 0.0, fill);
        painter.rect_stroke(
            r,
            0.0,
            Stroke::new(1.5, style.selection),
            StrokeKind::Inside,
        );
    }

    fn draw_minimap(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        rect: Rect,
        minimap: Rect,
    ) {
        painter.rect_filled(minimap, 6.0, style.edge_halo);
        painter.rect_stroke(
            minimap,
            6.0,
            Stroke::new(1.0, style.grid),
            StrokeKind::Inside,
        );
        let bounds = graph.bounds_or_default().expand(40.0);
        let scale_x = minimap.width() / bounds.width().max(1.0);
        let scale_y = minimap.height() / bounds.height().max(1.0);
        let map = |world: Vec2| {
            pos2(
                minimap.left() + (world.x - bounds.min.x) * scale_x,
                minimap.top() + (world.y - bounds.min.y) * scale_y,
            )
        };
        for (_, node) in graph.nodes() {
            let a = map(node.pos);
            let b = map(node.pos + node.size);
            let r = Rect::from_two_pos(a, b);
            painter.rect_filled(r, 2.0, style.fill(node.shape));
        }
        let world_min = canvas.screen_to_world(rect.min, rect.min);
        let world_max = canvas.screen_to_world(rect.min, rect.max);
        let view = Rect::from_two_pos(map(world_min), map(world_max));
        painter.rect_stroke(
            view,
            2.0,
            Stroke::new(1.5, style.selection),
            StrokeKind::Inside,
        );
    }

    fn commit_editing(&mut self, graph: &mut ArchitectureGraph) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        let changed = graph
            .node(edit.id)
            .is_some_and(|node| node.text != edit.buffer);
        if changed {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(edit.id) {
                node.text = edit.buffer;
            }
        }
    }

    /// 双击节点后直接在节点原位编辑，不再弹出独立窗口。
    fn show_text_editor(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
        style: &ArchitectureStyle,
    ) {
        let mut commit = None;
        let mut cancel = false;
        if let Some(edit) = self.editing.as_mut() {
            let info = graph.node(edit.id).map(|node| {
                (
                    node.is_code_block,
                    node.size * self.zoom,
                    node.style.font_size.unwrap_or(style.font_size) * self.zoom,
                    node.style.text_color.unwrap_or(style.text),
                    node.style.h_align.unwrap_or(crate::TextAlignH::Center),
                    node.code_show_line_numbers,
                    node.code_word_wrap,
                )
            });
            let (is_code, size, font_size, text_color, text_align, show_lines, word_wrap) = info
                .unwrap_or((
                    false,
                    vec2(96.0, 48.0),
                    style.font_size * self.zoom,
                    style.text,
                    crate::TextAlignH::Center,
                    false,
                    true,
                ));
            let rect = Rect::from_min_size(edit.pos, size);
            let confirm;
            if is_code {
                let gutter = if show_lines { 30.0 * self.zoom } else { 8.0 * self.zoom };
                let padding = 6.0 * self.zoom;
                let code_rect = Rect::from_min_max(
                    rect.min + vec2(gutter, padding),
                    rect.max - vec2(padding, padding),
                );
                if show_lines {
                    let line_h = font_size * 1.5;
                    for (i, _) in edit.buffer.lines().enumerate() {
                        ui.painter().text(
                            pos2(rect.left() + padding, code_rect.top() + i as f32 * line_h),
                            Align2::LEFT_TOP,
                            (i + 1).to_string(),
                            FontId::monospace(font_size * 0.85),
                            text_color.gamma_multiply(0.5),
                        );
                    }
                }
                let mut editor_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(code_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                editor_ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                editor_ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
                editor_ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                let mut edit_box = egui::TextEdit::multiline(&mut edit.buffer)
                    .frame(egui::Frame::new())
                    .font(FontId::monospace(font_size))
                    .text_color(text_color)
                    .hint_text("在此输入代码");
                if !word_wrap {
                    edit_box = edit_box.clip_text(true);
                }
                let response = editor_ui.add_sized(code_rect.size(), edit_box);
                response.request_focus();
                confirm = response.lost_focus();
            } else {
                let text_align = match text_align {
                    crate::TextAlignH::Left => egui::Align2::LEFT_CENTER,
                    crate::TextAlignH::Right => egui::Align2::RIGHT_CENTER,
                    crate::TextAlignH::Center => egui::Align2::CENTER_CENTER,
                };
                let mut editor_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                {
                    editor_ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    editor_ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
                    editor_ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                    let response = editor_ui.add_sized(
                        rect.size(),
                        egui::TextEdit::singleline(&mut edit.buffer)
                            .frame(egui::Frame::new())
                            .font(FontId::proportional(font_size))
                            .text_color(text_color)
                            .align(text_align),
                    );
                    response.request_focus();
                    confirm = response.lost_focus()
                        || editor_ui.input(|i| i.key_pressed(Key::Enter));
                    cancel = editor_ui.input(|i| i.key_pressed(Key::Escape));
                }
            }
            if confirm && !cancel {
                commit = Some((edit.id, edit.buffer.clone()));
            }
        }
        if cancel {
            self.editing = None;
        }
        if let Some((id, text)) = commit {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(id) {
                node.text = text;
            }
            self.editing = None;
        }
    }

    fn show_label_editor(&mut self, ui: &mut egui::Ui, graph: &mut ArchitectureGraph) {
        let mut commit = None;
        let mut cancel = false;
        if let Some(edit) = self.editing_label.as_mut() {
            let mut confirm = false;
            egui::Window::new("编辑连线标签")
                .current_pos(edit.pos + vec2(0.0, 12.0))
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    let response = ui.text_edit_singleline(&mut edit.buffer);
                    response.request_focus();
                    confirm = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                commit = Some((edit.from, edit.to, edit.buffer.clone()));
            }
        }
        if cancel {
            self.editing_label = None;
        }
        if let Some((from, to, text)) = commit {
            self.push_history(graph);
            graph.set_edge_label(from, to, text);
            self.editing_label = None;
        }
    }

    fn show_copy_toast(&mut self, ui: &mut egui::Ui, canvas_rect: Rect) {
        let Some(until) = self.copy_toast_until else {
            return;
        };
        let now = ui.ctx().input(|i| i.time);
        if now >= until {
            self.copy_toast_until = None;
            return;
        }
        let green = Color32::from_rgb(0x2E, 0xA3, 0x5C);
        let bg = Color32::from_rgb(0xEC, 0xF9, 0xF0);
        egui::Window::new("复制成功轻提示")
            .current_pos(pos2(canvas_rect.left() + 12.0, canvas_rect.top() + 12.0))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, green))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    let c = icon_rect.center();
                    ui.painter().circle_filled(c, 8.0, green);
                    ui.painter().line_segment(
                        [c + vec2(-3.5, 0.5), c + vec2(-1.0, 3.0)],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                    ui.painter().line_segment(
                        [c + vec2(-1.0, 3.0), c + vec2(4.0, -3.0)],
                        Stroke::new(1.6, Color32::WHITE),
                    );
                    ui.label(
                        egui::RichText::new("复制成功")
                            .color(green)
                            .size(14.0)
                            .strong(),
                    );
                });
            });
    }

    fn show_code_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        graph: &mut ArchitectureGraph,
        icon_cache: &mut markd_ui_icons::icons::IconCache,
    ) {
        let Some(id) = self.selected_nodes.iter().copied().chain(self.selected).find(|id| {
            graph.node(*id).is_some_and(|node| node.is_code_block)
        }) else {
            self.code_settings_open = None;
            return;
        };
        let Some(node) = graph.node(id) else {
            return;
        };
        let min = rect_min(self);
        let node_rect = Rect::from_min_size(
            self.world_to_screen(min, node.pos),
            node.size * self.zoom,
        );
        let toolbar_pos = pos2(node_rect.left(), node_rect.top() - 40.0);
        let languages = [
            "Plain Text",
            "Rust",
            "Python",
            "JavaScript",
            "TypeScript",
            "Go",
            "JSON",
            "SQL",
            "Shell",
            "Markdown",
        ];
        let mut language = node.code_language.clone();
        let mut copy = false;
        let mut settings_clicked = false;
        let mut settings_anchor: Option<Pos2> = None;
        egui::Window::new("代码节点工具")
            .current_pos(toolbar_pos)
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("architecture_code_language")
                        .selected_text(language.clone())
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            for item in languages {
                                if ui.selectable_label(language == item, item).clicked() {
                                    language = item.to_string();
                                }
                            }
                        });
                    let fg = ui.visuals().widgets.active.fg_stroke.color;
                    let (copy_rect, copy_response) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    icon_cache.paint_ui(
                        ui,
                        copy_rect,
                        "arch:file-copy-line",
                        16.0,
                        fg,
                    );
                    if copy_response.on_hover_text("复制代码").clicked() {
                        copy = true;
                    }
                    let (settings_rect, settings_response) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    icon_cache.paint_ui(
                        ui,
                        settings_rect,
                        "arch:settings-3-line",
                        16.0,
                        fg,
                    );
                    settings_anchor = Some(settings_response.rect.right_top());
                    if settings_response.on_hover_text("设置").clicked() {
                        settings_clicked = true;
                    }
                });
            });
        if language != node.code_language {
            self.push_history(graph);
            if let Some(node) = graph.node_mut(id) {
                node.code_language = language;
            }
        }
        if copy {
            let text = graph.node(id).map(|n| n.text.clone()).unwrap_or_default();
            copy_text_to_system(ui.ctx(), &text);
            self.copy_toast_until = Some(ui.ctx().input(|i| i.time) + 1.6);
        }
        if settings_clicked {
            self.code_settings_open = if self.code_settings_open == Some(id) {
                None
            } else {
                Some(id)
            };
        }
        if self.code_settings_open == Some(id) {
            let mut wrap = graph.node(id).map(|n| n.code_word_wrap).unwrap_or(false);
            let mut numbers = graph.node(id).map(|n| n.code_show_line_numbers).unwrap_or(false);
            let mut changed = false;
            let settings_pos = settings_anchor
                .map(|p| p + vec2(4.0, -2.0))
                .unwrap_or(toolbar_pos + vec2(160.0, -2.0));
            egui::Window::new("代码节点设置")
                .current_pos(settings_pos)
                .resizable(false)
                .collapsible(false)
                .title_bar(false)
                .show(ui.ctx(), |ui| {
                    changed |= code_switch(ui, "自动换行", &mut wrap).clicked();
                    changed |= code_switch(ui, "显示行号", &mut numbers).clicked();
                });
            if changed {
                self.push_history(graph);
                if let Some(node) = graph.node_mut(id) {
                    node.code_word_wrap = wrap;
                    node.code_show_line_numbers = numbers;
                }
            }
        }
    }

    fn show_context_menu(&mut self, ui: &mut egui::Ui, graph: &mut ArchitectureGraph) -> bool {
        let Some(menu) = self.context_menu.clone() else {
            return false;
        };
        let mut changed = false;
        let mut close = false;
        let title = match &menu.target {
            ContextTarget::Node(_) => "节点操作",
            ContextTarget::Edge(_) => "连线操作",
            ContextTarget::Group(_) => "分组操作",
            ContextTarget::Frame(_) => "背景框操作",
            ContextTarget::Blank => "画布操作",
        };
        egui::Window::new(title)
            .current_pos(menu.pos + vec2(4.0, 4.0))
            .resizable(false)
            .collapsible(false)
            .title_bar(false)
            .show(ui.ctx(), |ui| match &menu.target {
                ContextTarget::Node(id) => {
                    self.select_single(*id);
                    self.selected_edge = None;
                    if ui.button("重命名").clicked() {
                        self.rename_request = Some(*id);
                        close = true;
                    }
                    if ui.button("复制到剪贴板").clicked() {
                        let text = self.selected_text(graph);
                        self.copy_selection(graph);
                        copy_text_to_system(ui.ctx(), &text);
                        self.copy_toast_until = Some(ui.ctx().input(|i| i.time) + 1.6);
                        close = true;
                    }
                    if ui.button("编辑样式").clicked() {
                        self.open_style_panel_request = true;
                        close = true;
                    }
                    if ui.button("把选中节点成组").clicked() {
                        changed |= self.group_selection(graph);
                        close = true;
                    }
                    if ui.button("删除节点").clicked() {
                        changed |= self.delete_selected_node(graph);
                        close = true;
                    }
                }
                ContextTarget::Edge(edge) => {
                    self.selected_edge = Some(edge.clone());
                    self.clear_node_selection();
                    if ui.button("编辑标签").clicked() {
                        self.editing_label = Some(LabelEditState {
                            from: edge.from,
                            to: edge.to,
                            buffer: edge.label.clone(),
                            pos: menu.pos,
                        });
                        close = true;
                    }
                    if ui.button("切换走线样式").clicked() {
                        self.push_history(graph);
                        let next = match edge.style {
                            crate::EdgeStyle::Bezier => crate::EdgeStyle::Straight,
                            crate::EdgeStyle::Straight => crate::EdgeStyle::Orthogonal,
                            crate::EdgeStyle::Orthogonal => crate::EdgeStyle::Bezier,
                        };
                        changed |= graph.set_edge_style(edge.from, edge.to, next);
                        close = true;
                    }
                    if ui.button("删除连线").clicked() {
                        changed |= self.delete_selected_edge(graph);
                        close = true;
                    }
                }
                ContextTarget::Group(id) => {
                    self.clear_selection();
                    self.selected_group = Some(*id);
                    if ui.button("折叠/展开").clicked() {
                        self.push_history(graph);
                        changed |= graph.toggle_group(*id);
                        close = true;
                    }
                    if ui.button("取消分组").clicked() {
                        changed |= self.ungroup_selected(graph);
                        close = true;
                    }
                }
                ContextTarget::Frame(id) => {
                    self.clear_selection();
                    self.selected_frame = Some(*id);
                    if ui.button("删除背景框").clicked() {
                        self.push_history(graph);
                        changed |= graph.remove_frame(*id);
                        self.selected_frame = None;
                        close = true;
                    }
                }
                ContextTarget::Blank => {
                    let min = self.last_rect.map(|r| r.min).unwrap_or_default();
                    let world = self.screen_to_world(min, menu.pos);
                    if ui.button("在此添加节点").clicked() {
                        self.add_preset_node(
                            graph,
                            "新节点",
                            crate::NodeShape::Rounded,
                            vec2(168.0, 64.0),
                            NodeStyleOverride::default(),
                        );
                        changed = true;
                        close = true;
                    }
                    if ui.button("粘贴到这里").clicked() {
                        changed |= self.paste_at(graph, world);
                        close = true;
                    }
                    if ui.button("全选节点").clicked() {
                        self.select_all(graph);
                        close = true;
                    }
                    if ui.button("树形布局").clicked() {
                        changed |= self.apply_layout(graph, crate::LayoutMode::Tree);
                        close = true;
                    }
                    if ui.button("力导向布局").clicked() {
                        changed |= self.apply_layout(graph, crate::LayoutMode::Force);
                        close = true;
                    }
                }
            });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if close {
            self.context_menu = None;
        }
        changed
    }

    fn draw_ghost(
        painter: &egui::Painter,
        canvas_rect: Rect,
        pointer: Option<Pos2>,
        canvas: &Self,
    ) {
        let (Some(pointer), Some(ghost)) = (pointer, canvas.ghost.clone()) else {
            return;
        };
        if !canvas_rect.contains(pointer) {
            return;
        }
        let size = ghost.size * canvas.zoom;
        let rect = Rect::from_center_size(pointer, size);
        let fade = |c: Color32| {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * 0.65) as u8)
        };
        let fill = fade(ghost.style.fill.unwrap_or(Color32::from_gray(240)));
        let stroke = Stroke::new(
            1.5,
            fade(ghost.style.stroke.unwrap_or(Color32::from_gray(80))),
        );
        match ghost.shape {
            crate::NodeShape::Rect
            | crate::NodeShape::Rounded
            | crate::NodeShape::Text
            | crate::NodeShape::Note
            | crate::NodeShape::Cylinder
            | crate::NodeShape::Document
            | crate::NodeShape::Dashed
            | crate::NodeShape::Bracket
            | crate::NodeShape::Envelope
            | crate::NodeShape::DocumentMark
            | crate::NodeShape::DocumentGear
            | crate::NodeShape::Class
            | crate::NodeShape::Interface
            | crate::NodeShape::Enum
            | crate::NodeShape::Package
            | crate::NodeShape::Actor
            | crate::NodeShape::Lifeline
            | crate::NodeShape::Participant
            | crate::NodeShape::Message
            | crate::NodeShape::Lane
            | crate::NodeShape::Pool
            | crate::NodeShape::Phase
            | crate::NodeShape::Gate => {
                let radius = ghost.style.corner_radius.unwrap_or(8.0) * canvas.zoom;
                painter.rect_filled(rect, radius, fill);
                painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
            }
            crate::NodeShape::Ellipse => {
                painter.add(Shape::ellipse_filled(
                    rect.center(),
                    rect.size() * 0.5,
                    fill,
                ));
                painter.add(Shape::ellipse_stroke(
                    rect.center(),
                    rect.size() * 0.5,
                    stroke,
                ));
            }
            shape if shape.is_polygon() => {
                let pts = crate::shape_polygon(shape, rect);
                if shape == crate::NodeShape::Star {
                    let mut outline = pts;
                    outline.push(outline[0]);
                    painter.add(Shape::line(outline, stroke));
                } else {
                    painter.add(Shape::convex_polygon(pts, fill, stroke));
                }
            }
            _ => {}
        }
    }

    fn resize_handle_positions(rect: Rect) -> [(ResizeHandle, Pos2); 8] {
        let left = rect.left();
        let right = rect.right();
        let top = rect.top();
        let bottom = rect.bottom();
        let cx = rect.center().x;
        let cy = rect.center().y;
        [
            (ResizeHandle::NorthWest, pos2(left, top)),
            (ResizeHandle::North, pos2(cx, top)),
            (ResizeHandle::NorthEast, pos2(right, top)),
            (ResizeHandle::East, pos2(right, cy)),
            (ResizeHandle::SouthEast, pos2(right, bottom)),
            (ResizeHandle::South, pos2(cx, bottom)),
            (ResizeHandle::SouthWest, pos2(left, bottom)),
            (ResizeHandle::West, pos2(left, cy)),
        ]
    }

    fn hit_resize_handle(
        &self,
        graph: &ArchitectureGraph,
        min: Pos2,
        pointer: Pos2,
        radius: f32,
    ) -> Option<(NodeId, ResizeHandle)> {
        for id in self.selected_nodes.iter().copied().chain(self.selected) {
            let node = graph.node(id)?;
            if !node.is_code_block {
                continue;
            }
            let screen = Rect::from_min_size(
                self.world_to_screen(min, node.pos),
                node.size * self.zoom,
            )
            .expand(4.0);
            for (handle, pos) in Self::resize_handle_positions(screen) {
                if (pos - pointer).length() <= radius {
                    return Some((id, handle));
                }
            }
        }
        None
    }

    fn draw_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
        let dash = 9.0;
        let gap = 6.0;
        let edge = |a: Pos2, b: Pos2| {
            let len = (b - a).length();
            let dir = (b - a) / len.max(1e-6);
            let mut at = 0.0;
            while at < len {
                let end = (at + dash).min(len);
                painter.line_segment([a + dir * at, a + dir * end], stroke);
                at += dash + gap;
            }
        };
        edge(rect.left_top(), rect.right_top());
        edge(rect.right_top(), rect.right_bottom());
        edge(rect.right_bottom(), rect.left_bottom());
        edge(rect.left_bottom(), rect.left_top());
    }

    fn draw_lock(painter: &egui::Painter, center: Pos2, scale: f32, stroke: Stroke) {
        let w = 12.0 * scale;
        let h = 10.0 * scale;
        let body = Rect::from_center_size(center + vec2(0.0, 2.0 * scale), vec2(w, h));
        painter.rect_stroke(body, 2.0 * scale, stroke, egui::StrokeKind::Inside);
        painter.add(Shape::ellipse_stroke(
            center - vec2(0.0, 4.0 * scale),
            vec2(4.0 * scale, 4.0 * scale),
            stroke,
        ));
    }

    fn draw_frames(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        let min = rect_min(canvas);
        for (id, frame) in graph.frames() {
            let a = canvas.world_to_screen(min, vec2(frame.rect.min.x, frame.rect.min.y));
            let b = canvas.world_to_screen(min, vec2(frame.rect.max.x, frame.rect.max.y));
            let rect = Rect::from_two_pos(a, b);
            let (fill, stroke_color) = match frame.kind {
                FrameKind::Region => (style.edge_halo, style.grid),
                FrameKind::Sticky => (
                    style.fill(crate::NodeShape::Diamond),
                    style.stroke(crate::NodeShape::Diamond),
                ),
            };
            let radius = if frame.kind == FrameKind::Sticky {
                6.0
            } else {
                12.0
            };
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, stroke_color),
                StrokeKind::Inside,
            );
            if canvas.selected_frame == Some(id) {
                painter.rect_stroke(
                    rect.expand(3.0),
                    radius + 2.0,
                    Stroke::new(2.0, style.selection),
                    StrokeKind::Outside,
                );
            }
            if !frame.label.trim().is_empty() {
                let font = FontId::proportional((12.0 * canvas.zoom).clamp(10.0, 18.0));
                let galley = painter.layout(
                    frame.label.clone(),
                    font,
                    style.text,
                    (rect.width() - 16.0).max(24.0),
                );
                let pos = rect.min + vec2(8.0, 4.0);
                painter.galley(pos, galley, style.text);
            }
        }
    }

    fn draw_groups(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        let min = rect_min(canvas);
        for (id, group) in graph.groups() {
            let Some(world) = graph.group_bounds(id) else {
                continue;
            };
            let a = canvas.world_to_screen(min, vec2(world.min.x, world.min.y));
            let b = canvas.world_to_screen(min, vec2(world.max.x, world.max.y));
            let rect = Rect::from_two_pos(a, b);
            if group.collapsed {
                let card = Rect::from_center_size(
                    rect.center(),
                    vec2(180.0 * canvas.zoom, 56.0 * canvas.zoom),
                );
                painter.rect_filled(card, 10.0, style.fill(crate::NodeShape::Rounded));
                painter.rect_stroke(
                    card,
                    10.0,
                    Stroke::new(2.0, style.stroke(crate::NodeShape::Rounded)),
                    StrokeKind::Inside,
                );
                let label = format!("{}（已折叠 · 双击展开）", group.label);
                let font = FontId::proportional((13.0 * canvas.zoom).clamp(10.0, 20.0));
                let galley = painter.layout(label, font, style.text, card.width() - 12.0);
                let pos = Align2::CENTER_CENTER
                    .anchor_size(card.center(), galley.size())
                    .min;
                painter.galley(pos, galley, style.text);
            } else {
                painter.rect_stroke(
                    rect,
                    14.0,
                    Stroke::new(1.5, style.selection),
                    StrokeKind::Inside,
                );
                if !group.label.trim().is_empty() {
                    let font = FontId::proportional((12.0 * canvas.zoom).clamp(10.0, 18.0));
                    let galley = painter.layout(
                        group.label.clone(),
                        font,
                        style.selection,
                        rect.width() - 16.0,
                    );
                    painter.galley(rect.min + vec2(8.0, 4.0), galley, style.selection);
                }
            }
            if canvas.selected_group == Some(id) {
                painter.rect_stroke(
                    rect.expand(3.0),
                    16.0,
                    Stroke::new(2.0, style.selection),
                    StrokeKind::Outside,
                );
            }
        }
    }

    fn draw_background(
        painter: &egui::Painter,
        rect: Rect,
        style: &ArchitectureStyle,
        pan: Vec2,
        zoom: f32,
        background: CanvasBackground,
    ) {
        painter.rect_filled(rect, 0.0, style.background);
        match background {
            CanvasBackground::Blank => {}
            CanvasBackground::Dots => {
                let step = (style.grid_step * zoom).max(12.0);
                let mut x = rect.left() + pan.x.rem_euclid(step);
                while x <= rect.right() {
                    let mut y = rect.top() + pan.y.rem_euclid(step);
                    while y <= rect.bottom() {
                        painter.circle_filled(pos2(x, y), 1.0, style.grid);
                        y += step;
                    }
                    x += step;
                }
            }
            CanvasBackground::Stripes => {
                let step = (style.grid_step * 0.5 * zoom).max(10.0);
                let stroke = Stroke::new(1.0, style.grid);
                let major = Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        style.grid.r(),
                        style.grid.g(),
                        style.grid.b(),
                        (style.grid.a() as f32 * 1.6).min(255.0) as u8,
                    ),
                );
                let mut i = 0usize;
                let mut x = rect.left() + pan.x.rem_euclid(step);
                while x <= rect.right() {
                    painter.line_segment(
                        [pos2(x, rect.top()), pos2(x, rect.bottom())],
                        if i % 5 == 0 { major } else { stroke },
                    );
                    i += 1;
                    x += step;
                }
                let mut j = 0usize;
                let mut y = rect.top() + pan.y.rem_euclid(step);
                while y <= rect.bottom() {
                    painter.line_segment(
                        [pos2(rect.left(), y), pos2(rect.right(), y)],
                        if j % 5 == 0 { major } else { stroke },
                    );
                    j += 1;
                    y += step;
                }
            }
            CanvasBackground::Grid => {
                // 田字格：细线 F2F2F2，每 4 格一条粗线 E0E0E0。
                let step = (style.grid_step * zoom).max(8.0);
                let minor = Stroke::new(0.7, Color32::from_rgb(0xF2, 0xF2, 0xF2));
                let major = Stroke::new(1.3, Color32::from_rgb(0xE0, 0xE0, 0xE0));
                let mut i = 0usize;
                let mut x = rect.left() + pan.x.rem_euclid(step);
                while x <= rect.right() {
                    painter.line_segment(
                        [pos2(x, rect.top()), pos2(x, rect.bottom())],
                        if i % 4 == 0 { major } else { minor },
                    );
                    i += 1;
                    x += step;
                }
                let mut j = 0usize;
                let mut y = rect.top() + pan.y.rem_euclid(step);
                while y <= rect.bottom() {
                    painter.line_segment(
                        [pos2(rect.left(), y), pos2(rect.right(), y)],
                        if j % 4 == 0 { major } else { minor },
                    );
                    j += 1;
                    y += step;
                }
            }
            CanvasBackground::Checker => {
                let step = (style.grid_step * zoom).max(20.0);
                let tint = Color32::from_rgba_unmultiplied(
                    style.grid.r(),
                    style.grid.g(),
                    style.grid.b(),
                    22,
                );
                let start_x = rect.left() + pan.x.rem_euclid(step * 2.0) - step * 2.0;
                let start_y = rect.top() + pan.y.rem_euclid(step * 2.0) - step * 2.0;
                let mut row = 0isize;
                let mut y = start_y;
                while y < rect.bottom() {
                    let mut col = 0isize;
                    let mut x = start_x;
                    while x < rect.right() {
                        if (row + col) % 2 == 0 {
                            painter.rect_filled(
                                Rect::from_min_size(pos2(x, y), vec2(step, step)),
                                0.0,
                                tint,
                            );
                        }
                        col += 1;
                        x += step;
                    }
                    row += 1;
                    y += step;
                }
            }
        }
    }

    fn warp_point(kind: crate::TextWarp, rect: Rect, pad: f32, t: f32) -> Pos2 {
        let left = rect.left() + pad;
        let right = rect.right() - pad;
        let top = rect.top() + pad;
        let bottom = rect.bottom() - pad;
        let cx = rect.center().x;
        let cy = rect.center().y;
        let w = right - left;
        let h = bottom - top;
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        match kind {
            crate::TextWarp::None | crate::TextWarp::Line => pos2(lerp(left, right, t), cy),
            crate::TextWarp::ArchUp => pos2(
                lerp(left, right, t),
                cy - (std::f32::consts::PI * t).sin() * h * 0.45,
            ),
            crate::TextWarp::ArchDown => pos2(
                lerp(left, right, t),
                cy + (std::f32::consts::PI * t).sin() * h * 0.45,
            ),
            crate::TextWarp::TentUp => pos2(
                lerp(left, right, t),
                cy - (1.0 - (2.0 * t - 1.0).abs()) * h * 0.45,
            ),
            crate::TextWarp::ArcUp => pos2(
                lerp(left, right, t),
                cy - (std::f32::consts::PI * t).sin() * h * 0.22,
            ),
            crate::TextWarp::ArcDown => pos2(
                lerp(left, right, t),
                cy + (std::f32::consts::PI * t).sin() * h * 0.22,
            ),
            crate::TextWarp::Wave => pos2(
                lerp(left, right, t),
                cy + (4.0 * std::f32::consts::PI * t).sin() * h * 0.20,
            ),
            crate::TextWarp::CircleCw
            | crate::TextWarp::CircleCcw
            | crate::TextWarp::CircleTopCw
            | crate::TextWarp::CircleTopCcw => {
                let r = w.min(h) * 0.42;
                let angle = match kind {
                    crate::TextWarp::CircleCw => {
                        -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleCcw => {
                        -std::f32::consts::FRAC_PI_2 - std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleTopCw => {
                        std::f32::consts::FRAC_PI_2 - std::f32::consts::TAU * t
                    }
                    crate::TextWarp::CircleTopCcw => {
                        std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t
                    }
                    _ => unreachable!(),
                };
                pos2(cx + r * angle.cos(), cy + r * angle.sin())
            }
            crate::TextWarp::QuarterUpRight => {
                pos2(lerp(left, right, t), bottom - t.powf(0.72) * h)
            }
            crate::TextWarp::QuarterUpLeft => pos2(lerp(right, left, t), bottom - t.powf(0.72) * h),
            crate::TextWarp::QuarterDownRight => pos2(lerp(left, right, t), top + t.powf(0.72) * h),
            crate::TextWarp::QuarterDownLeft => pos2(lerp(right, left, t), top + t.powf(0.72) * h),
        }
    }

    fn draw_warped_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
        warp: crate::TextWarp,
    ) {
        let font_size = node
            .style
            .font_size
            .unwrap_or(style.font_size)
            .max(8.0)
            .min(72.0)
            * zoom.clamp(0.4, 2.4);
        let color = node.style.text_color.unwrap_or(style.text);
        let highlight = node.style.highlight;
        let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
        let font_id = if node.style.font_family.as_deref() == Some("等宽字体") {
            FontId::monospace(font_size)
        } else {
            FontId::proportional(font_size)
        };
        let pad = style.node_padding * zoom;
        let text = decorated_text(node);
        let chars: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
        if chars.is_empty() {
            return;
        }
        for (i, ch) in chars.iter().enumerate() {
            let t = (i as f32 + 0.5) / chars.len() as f32;
            let point = Self::warp_point(warp, rect, pad, t);
            let ahead = Self::warp_point(warp, rect, pad, (t + 0.01).min(1.0));
            let behind = Self::warp_point(warp, rect, pad, (t - 0.01).max(0.0));
            let angle = (ahead.y - behind.y).atan2(ahead.x - behind.x);
            let galley = layout_text(
                painter,
                ch.to_string(),
                font_id.clone(),
                color,
                f32::INFINITY,
                letter_spacing,
            );
            let half = galley.size() * 0.5;
            let cos = angle.cos();
            let sin = angle.sin();
            let offset = vec2(half.x * cos - half.y * sin, half.x * sin + half.y * cos);
            let text_pos = pos2(point.x - offset.x, point.y - offset.y);
            if let Some(highlight) = highlight {
                painter.rect_filled(
                    Rect::from_min_size(text_pos, galley.size() + vec2(2.0, 2.0)),
                    2.0,
                    highlight,
                );
            }
            let mut text_shape = egui::epaint::TextShape::new(text_pos, galley, color);
            text_shape.angle = angle;
            painter.add(Shape::Text(text_shape));
        }
    }

    fn draw_code_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        let font_size = node
            .style
            .font_size
            .unwrap_or(13.0)
            .clamp(8.0, 24.0)
            * zoom.clamp(0.5, 2.0);
        let color = node.style.text_color.unwrap_or(style.text);
        let font = FontId::monospace(font_size);
        let padding = 6.0 * zoom;
        let gutter = if node.code_show_line_numbers {
            28.0 * zoom
        } else {
            padding
        };
        let text_left = rect.left() + gutter;
        let wrap = if node.code_word_wrap {
            (rect.right() - text_left - padding).max(20.0)
        } else {
            f32::INFINITY
        };
        let mut y = rect.top() + padding;
        for (index, line) in node.text.lines().enumerate() {
            if node.code_show_line_numbers {
                painter.text(
                    pos2(rect.left() + padding, y),
                    Align2::LEFT_TOP,
                    (index + 1).to_string(),
                    FontId::monospace(font_size * 0.85),
                    color.gamma_multiply(0.5),
                );
            }
            let galley = layout_text(painter, line.to_string(), font.clone(), color, wrap, 0.0);
            painter.galley(pos2(text_left, y), galley.clone(), color);
            y += galley.size().y.max(font_size * 1.4);
            if y > rect.bottom() - padding {
                break;
            }
        }
    }

    fn draw_node_text(
        painter: &egui::Painter,
        rect: Rect,
        node: &crate::ArchNode,
        style: &ArchitectureStyle,
        zoom: f32,
    ) {
        use crate::{TextAlignH, TextAlignV, TextDirection, TextWarp};

        if node.is_code_block {
            Self::draw_code_text(painter, rect, node, style, zoom);
            return;
        }

        if let Some(warp) = node.style.text_warp
            && warp != TextWarp::None
        {
            Self::draw_warped_text(painter, rect, node, style, zoom, warp);
            return;
        }

        let font_size = node
            .style
            .font_size
            .unwrap_or(style.font_size)
            .max(8.0)
            .min(72.0)
            * zoom.clamp(0.4, 2.4);
        let color = node.style.text_color.unwrap_or(style.text);
        let highlight = node.style.highlight;
        let letter_spacing = node.style.letter_spacing.unwrap_or(0.0) * zoom;
        // egui 0.37 内置只有 proportional / monospace 两族；免费商用字体名先做语义分组，
        // 后续加载真实字体时这里直接换成 FontFamily::Name 即可。
        let font_for = |size: f32| match node.style.font_family.as_deref() {
            Some("等宽字体") | Some("思源等宽") => FontId::monospace(size),
            Some("衬线字体") | Some("思源宋体") | Some("霞鹜文楷") => {
                FontId::proportional(size)
            }
            _ => FontId::proportional(size),
        };
        let direction = node
            .style
            .text_direction
            .unwrap_or(TextDirection::Horizontal);
        let h_align = node.style.h_align.unwrap_or(TextAlignH::Center);
        let v_align = node.style.v_align.unwrap_or(TextAlignV::Center);
        let line_height = node.style.line_height.unwrap_or(1.25).clamp(0.8, 3.0);
        let strikethrough = node.style.strikethrough.unwrap_or(false);
        let superscript = node.style.superscript.unwrap_or(false);
        let subscript = node.style.subscript.unwrap_or(false);

        let text = decorated_text(node);
        let raw_lines: Vec<String> = match direction {
            TextDirection::Horizontal => text.lines().map(str::to_string).collect(),
            TextDirection::VerticalLtr => text.chars().map(|c| c.to_string()).collect(),
            TextDirection::VerticalRtl => text.chars().rev().map(|c| c.to_string()).collect(),
        };
        let wrap = if direction == TextDirection::Horizontal {
            (rect.width() - style.node_padding * 2.0 * zoom).max(24.0)
        } else {
            f32::INFINITY
        };
        let script_scale = if superscript || subscript { 0.72 } else { 1.0 };
        let mut galleys = Vec::new();
        for line in raw_lines {
            galleys.push(layout_text(
                painter,
                line,
                font_for(font_size * script_scale),
                color,
                wrap,
                letter_spacing,
            ));
        }
        if galleys.is_empty() {
            return;
        }

        let extra = font_size * (line_height - 1.0);
        let total_h: f32 = galleys.iter().map(|g| g.rect.height()).sum::<f32>()
            + extra * (galleys.len().saturating_sub(1) as f32);
        let pad = style.node_padding * zoom;
        let mut y = match v_align {
            TextAlignV::Top => rect.top() + pad,
            TextAlignV::Center => rect.center().y - total_h * 0.5,
            TextAlignV::Bottom => rect.bottom() - pad - total_h,
        };
        let bold = node.style.bold.unwrap_or(false);
        let italic = node.style.italic.unwrap_or(false);
        let underline = node.style.underline.unwrap_or(false);
        let underline_stroke = Stroke::new(1.0, color);
        for galley in galleys {
            let x = match h_align {
                TextAlignH::Left => rect.left() + pad,
                TextAlignH::Center => rect.center().x - galley.rect.width() * 0.5,
                TextAlignH::Right => rect.right() - pad - galley.rect.width(),
            };
            let draw_x = x + if italic { 1.0 } else { 0.0 };
            if let Some(highlight) = highlight {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(draw_x - 2.0, y - 1.0),
                        galley.size() + vec2(4.0, 2.0),
                    ),
                    2.0,
                    highlight,
                );
            }
            let draw_y = if superscript {
                y - font_size * 0.28
            } else if subscript {
                y + font_size * 0.20
            } else {
                y
            };
            if bold {
                painter.galley(pos2(draw_x + 0.6, draw_y), galley.clone(), color);
            }
            painter.galley(pos2(draw_x, draw_y), galley.clone(), color);
            if underline {
                let bottom = draw_y + galley.rect.height() - 1.0;
                painter.line_segment(
                    [
                        pos2(draw_x, bottom),
                        pos2(draw_x + galley.rect.width(), bottom),
                    ],
                    underline_stroke,
                );
            }
            if strikethrough {
                let middle = draw_y + galley.rect.height() * 0.52;
                painter.line_segment(
                    [
                        pos2(draw_x, middle),
                        pos2(draw_x + galley.rect.width(), middle),
                    ],
                    underline_stroke,
                );
            }
            y += galley.rect.height() + extra;
        }
    }

    fn draw_guides(painter: &egui::Painter, style: &ArchitectureStyle, canvas: &Self) {
        let min = rect_min(canvas);
        for guide in &canvas.guides {
            let (a, b) = if guide.vertical {
                (
                    canvas.world_to_screen(min, vec2(guide.value, guide.from)),
                    canvas.world_to_screen(min, vec2(guide.value, guide.to)),
                )
            } else {
                (
                    canvas.world_to_screen(min, vec2(guide.from, guide.value)),
                    canvas.world_to_screen(min, vec2(guide.to, guide.value)),
                )
            };
            painter.line_segment([a, b], Stroke::new(1.5, style.selection));
        }
    }

    fn draw_edges(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        selected: Option<&ArchEdge>,
    ) {
        let min = rect_min(canvas);
        for edge in graph.edges() {
            if graph.node(edge.from).is_none()
                || graph.node(edge.to).is_none()
                || graph.is_node_hidden(edge.from)
                || graph.is_node_hidden(edge.to)
            {
                continue;
            }
            let Some(route_world) = edge_route(graph, edge) else {
                continue;
            };
            let map = |p: Pos2| canvas.world_to_screen(min, vec2(p.x, p.y));
            let route = match &route_world {
                EdgeRoute::Bezier(pts) => {
                    EdgeRoute::Bezier([map(pts[0]), map(pts[1]), map(pts[2])])
                }
                EdgeRoute::Polyline(pts) => {
                    EdgeRoute::Polyline(pts.iter().map(|p| map(*p)).collect())
                }
            };
            let is_selected = selected == Some(edge);
            let color = if is_selected {
                style.selection
            } else {
                style.line
            };
            let width = if is_selected {
                3.0
            } else {
                style.line_width * canvas.zoom.clamp(0.6, 1.6)
            };
            let halo = Stroke::new(width + 4.0, style.edge_halo);
            let main = Stroke::new(width, color);
            match &route {
                EdgeRoute::Bezier(pts) => {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        *pts,
                        false,
                        Color32::TRANSPARENT,
                        halo,
                    ));
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        *pts,
                        false,
                        Color32::TRANSPARENT,
                        main,
                    ));
                }
                EdgeRoute::Polyline(pts) => {
                    for w in pts.windows(2) {
                        painter.line_segment([w[0], w[1]], halo);
                        painter.line_segment([w[0], w[1]], main);
                    }
                }
            }

            // 箭头：从切向反推一个虚拟前驱点，复用已有的三角形绘制。
            let (start_p, end_p) = match &route {
                EdgeRoute::Bezier(pts) => (pts[0], pts[2]),
                EdgeRoute::Polyline(pts) => (*pts.first().unwrap(), *pts.last().unwrap()),
            };
            let (start_dir, end_dir) = route_tangents(&route);
            let arrow_len = 30.0_f32;
            let size = 9.0 * canvas.zoom.clamp(0.7, 1.4);
            if matches!(edge.arrow, ArrowEnd::End | ArrowEnd::Both) {
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(end_p, end_p - end_dir * arrow_len, size).to_vec(),
                    color,
                    Stroke::NONE,
                ));
            }
            if matches!(edge.arrow, ArrowEnd::Start | ArrowEnd::Both) {
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(start_p, start_p + start_dir * arrow_len, size).to_vec(),
                    color,
                    Stroke::NONE,
                ));
            }

            // 连线标签：放在中点，带一个与画布同色的小底衬。
            if !edge.label.trim().is_empty() {
                let mid = route_midpoint(&route);
                let font = FontId::proportional((12.0 * canvas.zoom).clamp(10.0, 18.0));
                let galley = painter.layout(edge.label.clone(), font, style.text, f32::INFINITY);
                let chip = Align2::CENTER_CENTER.anchor_size(mid, galley.size() + vec2(12.0, 6.0));
                painter.rect_filled(chip, 5.0, style.edge_halo);
                painter.rect_stroke(chip, 5.0, Stroke::new(1.0, style.grid), StrokeKind::Inside);
                painter.galley(chip.min + vec2(6.0, 3.0), galley, style.text);
            }

            // 拐点手柄：始终可见，选中时用高亮色。
            for w in &edge.waypoints {
                let p = canvas.world_to_screen(min, *w);
                let r = 4.5 * canvas.zoom.clamp(0.7, 1.3);
                painter.circle_filled(p, r, style.anchor_fill);
                painter.circle_stroke(p, r, Stroke::new(1.5, color));
            }
        }
    }

    fn draw_nodes(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        editing_id: Option<crate::NodeId>,
        show_anchors: bool,
    ) {
        let min = rect_min(canvas);
        let mut nodes: Vec<_> = graph.nodes().collect();
        nodes.sort_by_key(|(_, node)| node.style.z_order.unwrap_or(0));
        for (id, node) in nodes {
            if graph.is_node_hidden(id) {
                continue;
            }
            let top_left = canvas.world_to_screen(min, node.pos);
            let rect = Rect::from_min_size(top_left, node.size * canvas.zoom);
            let code_fill = Color32::from_rgb(0xF3, 0xF5, 0xF9);
            let fill = if node.is_code_block {
                code_fill
            } else {
                node.style.fill.unwrap_or_else(|| style.fill(node.shape))
            };
            let stroke_color = node
                .style
                .stroke
                .unwrap_or_else(|| style.stroke(node.shape));
            let shadow_color = if node.is_code_block {
                Color32::TRANSPARENT
            } else {
                node.style.shadow.unwrap_or(style.shadow)
            };
            let stroke = if node.is_code_block {
                Stroke::NONE
            } else {
                Stroke::new(node.style.stroke_width.unwrap_or(2.0), stroke_color)
            };
            let scale = canvas.zoom.clamp(0.6, 1.4);
            let shadow_shift = node
                .style
                .shadow_offset
                .unwrap_or_else(|| vec2(0.0, style.shadow_offset))
                * scale;
            match node.shape {
                crate::NodeShape::Rect
                | crate::NodeShape::Rounded
                | crate::NodeShape::Text
                | crate::NodeShape::Note
                | crate::NodeShape::Cylinder
                | crate::NodeShape::Document
                | crate::NodeShape::Dashed
                | crate::NodeShape::Bracket
                | crate::NodeShape::Envelope
                | crate::NodeShape::DocumentMark
                | crate::NodeShape::DocumentGear
                | crate::NodeShape::Class
                | crate::NodeShape::Interface
                | crate::NodeShape::Enum
                | crate::NodeShape::Package
                | crate::NodeShape::Actor
                | crate::NodeShape::Lifeline
                | crate::NodeShape::Participant
                | crate::NodeShape::Message
                | crate::NodeShape::Lane
                | crate::NodeShape::Pool
                | crate::NodeShape::Phase
                | crate::NodeShape::Gate => {
                    let default_radius = match node.shape {
                        crate::NodeShape::Rounded | crate::NodeShape::Text => style.corner_radius,
                        _ => 2.0,
                    };
                    let radius = node.style.corner_radius.unwrap_or(default_radius) * scale;
                    let shadow_rect =
                        Rect::from_min_max(rect.min + shadow_shift, rect.max + shadow_shift);
                    painter.add(Shape::rect_filled(shadow_rect, radius, shadow_color));
                    painter.add(Shape::rect_filled(rect, radius, fill));
                    if node.shape == crate::NodeShape::Dashed {
                        Self::draw_dashed_rect(&painter, rect, stroke);
                    } else {
                        painter.add(Shape::rect_stroke(rect, radius, stroke, StrokeKind::Inside));
                    }
                    match node.shape {
                        crate::NodeShape::Note
                        | crate::NodeShape::Document
                        | crate::NodeShape::DocumentMark
                        | crate::NodeShape::DocumentGear => {
                            let fold = pos2(rect.right() - 14.0 * scale, rect.top());
                            painter.line_segment([fold, fold + vec2(0.0, 14.0 * scale)], stroke);
                            painter.line_segment([fold, fold + vec2(14.0 * scale, 0.0)], stroke);
                            if node.shape == crate::NodeShape::DocumentMark {
                                painter.circle_filled(
                                    rect.center() + vec2(0.0, 12.0 * scale),
                                    3.0 * scale,
                                    stroke_color,
                                );
                            } else if node.shape == crate::NodeShape::DocumentGear {
                                let c = rect.center() + vec2(0.0, 12.0 * scale);
                                painter.circle_stroke(c, 4.0 * scale, stroke);
                                for i in 0..8 {
                                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                                    let dir = vec2(a.cos(), a.sin());
                                    painter.line_segment(
                                        [c + dir * 4.0 * scale, c + dir * 7.0 * scale],
                                        stroke,
                                    );
                                }
                            }
                        }
                        crate::NodeShape::Bracket => {
                            let inset = 10.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left() + inset, rect.top()), rect.left_top()],
                                stroke,
                            );
                            painter.line_segment(
                                [rect.left_top(), pos2(rect.left() + inset, rect.bottom())],
                                stroke,
                            );
                            painter.line_segment(
                                [pos2(rect.right() - inset, rect.top()), rect.right_top()],
                                stroke,
                            );
                            painter.line_segment(
                                [rect.right_top(), pos2(rect.right() - inset, rect.bottom())],
                                stroke,
                            );
                        }
                        crate::NodeShape::Envelope => {
                            painter.line_segment([rect.left_top(), rect.center()], stroke);
                            painter.line_segment([rect.right_top(), rect.center()], stroke);
                            painter.line_segment([rect.left_bottom(), rect.center()], stroke);
                            painter.line_segment([rect.right_bottom(), rect.center()], stroke);
                        }
                        crate::NodeShape::Cylinder => {
                            let c = rect.center();
                            let r = rect.size() * 0.5;
                            let top = pos2(c.x, rect.top() + 7.0 * scale);
                            let bottom = pos2(c.x, rect.bottom() - 7.0 * scale);
                            painter.add(Shape::ellipse_stroke(top, vec2(r.x, 7.0 * scale), stroke));
                            painter.add(Shape::ellipse_stroke(
                                bottom,
                                vec2(r.x, 7.0 * scale),
                                stroke,
                            ));
                        }
                        crate::NodeShape::Class
                        | crate::NodeShape::Interface
                        | crate::NodeShape::Enum => {
                            for y in [
                                rect.top() + rect.height() / 3.0,
                                rect.top() + rect.height() * 2.0 / 3.0,
                            ] {
                                painter.line_segment(
                                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                                    stroke,
                                );
                            }
                        }
                        crate::NodeShape::Package => {
                            let tab = pos2(rect.left() + 24.0 * scale, rect.top());
                            painter.line_segment([rect.left_top(), tab], stroke);
                            painter.line_segment([tab, tab + vec2(0.0, 10.0 * scale)], stroke);
                        }
                        crate::NodeShape::Actor => {
                            let c = rect.center();
                            painter.add(Shape::circle_stroke(
                                c - vec2(0.0, 14.0 * scale),
                                7.0 * scale,
                                stroke,
                            ));
                            painter.line_segment(
                                [c - vec2(0.0, 7.0 * scale), c + vec2(0.0, 14.0 * scale)],
                                stroke,
                            );
                            painter.line_segment(
                                [c + vec2(-14.0 * scale, 0.0), c + vec2(14.0 * scale, 0.0)],
                                stroke,
                            );
                            painter.line_segment(
                                [
                                    c + vec2(0.0, 14.0 * scale),
                                    c + vec2(-10.0 * scale, 26.0 * scale),
                                ],
                                stroke,
                            );
                            painter.line_segment(
                                [
                                    c + vec2(0.0, 14.0 * scale),
                                    c + vec2(10.0 * scale, 26.0 * scale),
                                ],
                                stroke,
                            );
                        }
                        crate::NodeShape::Lifeline => {
                            let c = rect.center();
                            painter.add(Shape::circle_stroke(
                                pos2(c.x, rect.top() + 10.0 * scale),
                                6.0 * scale,
                                stroke,
                            ));
                            let mut y = rect.top() + 22.0 * scale;
                            while y < rect.bottom() - 4.0 * scale {
                                painter.line_segment(
                                    [
                                        pos2(c.x, y),
                                        pos2(c.x, (y + 7.0 * scale).min(rect.bottom())),
                                    ],
                                    stroke,
                                );
                                y += 12.0 * scale;
                            }
                        }
                        crate::NodeShape::Participant => {
                            let y = rect.top() + 16.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left(), y), pos2(rect.right(), y)],
                                stroke,
                            );
                        }
                        crate::NodeShape::Message => {
                            let y = rect.center().y;
                            painter.line_segment(
                                [
                                    pos2(rect.left() + 8.0 * scale, y),
                                    pos2(rect.right() - 8.0 * scale, y),
                                ],
                                stroke,
                            );
                            let tip = pos2(rect.right() - 8.0 * scale, y);
                            painter.line_segment(
                                [tip, tip + vec2(-7.0 * scale, -4.0 * scale)],
                                stroke,
                            );
                            painter
                                .line_segment([tip, tip + vec2(-7.0 * scale, 4.0 * scale)], stroke);
                        }
                        crate::NodeShape::Lane => {
                            let x = rect.left() + rect.width() * 0.32;
                            let mut y = rect.top() + 4.0 * scale;
                            while y < rect.bottom() - 4.0 * scale {
                                painter.line_segment(
                                    [pos2(x, y), pos2(x, (y + 8.0 * scale).min(rect.bottom()))],
                                    stroke,
                                );
                                y += 13.0 * scale;
                            }
                        }
                        crate::NodeShape::Pool => {
                            let x = rect.left() + 36.0 * scale;
                            painter.line_segment(
                                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                                stroke,
                            );
                        }
                        crate::NodeShape::Phase => {
                            let y = rect.top() + 14.0 * scale;
                            painter.line_segment(
                                [pos2(rect.left(), y), pos2(rect.right(), y)],
                                stroke,
                            );
                            let c = rect.center();
                            painter.line_segment(
                                [pos2(c.x, y), pos2(c.x - 5.0 * scale, y + 6.0 * scale)],
                                stroke,
                            );
                            painter.line_segment(
                                [pos2(c.x, y), pos2(c.x + 5.0 * scale, y + 6.0 * scale)],
                                stroke,
                            );
                        }
                        crate::NodeShape::Gate => {
                            let c = rect.center();
                            let r = 9.0 * scale;
                            let pts = vec![
                                pos2(c.x, c.y - r),
                                pos2(c.x + r, c.y),
                                pos2(c.x, c.y + r),
                                pos2(c.x - r, c.y),
                            ];
                            painter.add(Shape::convex_polygon(pts, fill, stroke));
                        }
                        _ => {}
                    }
                }
                crate::NodeShape::Ellipse => {
                    let c = rect.center();
                    let r = rect.size() * 0.5;
                    painter.add(Shape::ellipse_filled(c + shadow_shift, r, shadow_color));
                    painter.add(Shape::ellipse_filled(c, r, fill));
                    painter.add(Shape::ellipse_stroke(c, r, stroke));
                }
                shape if shape.is_polygon() => {
                    let pts = crate::shape_polygon(shape, rect);
                    let shadow_pts = pts.iter().map(|p| *p + shadow_shift).collect();
                    if shape == crate::NodeShape::Pyramid {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        let bands = crate::pyramid_bands(rect);
                        let shades = [crate::shade(fill, 0.28), fill, crate::shade(fill, -0.14)];
                        for (band, color) in bands.iter().zip(shades) {
                            painter.add(Shape::convex_polygon(band.clone(), color, Stroke::NONE));
                        }
                        let mut outline = pts;
                        outline.push(outline[0]);
                        painter.add(Shape::line(outline, stroke));
                    } else if shape == crate::NodeShape::HexagonLock {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(pts, fill, stroke));
                        Self::draw_lock(&painter, rect.center(), scale, stroke);
                    } else if shape == crate::NodeShape::Star {
                        let outer: Vec<Pos2> = pts
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| i % 2 == 0)
                            .map(|(_, p)| *p)
                            .collect();
                        painter.add(Shape::convex_polygon(
                            outer.iter().map(|p| *p + shadow_shift).collect(),
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(outer, fill, Stroke::NONE));
                        let mut outline = pts;
                        outline.push(outline[0]);
                        painter.add(Shape::line(outline, stroke));
                    } else {
                        painter.add(Shape::convex_polygon(
                            shadow_pts,
                            shadow_color,
                            Stroke::NONE,
                        ));
                        painter.add(Shape::convex_polygon(pts, fill, stroke));
                    }
                }
                _ => {}
            }

            // 编辑中的节点只显示 TextEdit，不再画静态文字，避免双层文字。
            if editing_id != Some(id) {
                Self::draw_node_text(&painter, rect, node, style, canvas.zoom);
            }

            if canvas.selected == Some(id) {
                if node.is_code_block {
                    Self::draw_dashed_rect(
                        &painter,
                        rect.expand(4.0),
                        Stroke::new(1.5, style.selection),
                    );
                } else {
                    painter.rect_stroke(
                        rect.expand(4.0),
                        style.corner_radius + 3.0,
                        Stroke::new(2.0, style.selection),
                        StrokeKind::Outside,
                    );
                }
            }

            if show_anchors && !node.is_code_block {
                for side in AnchorSide::all() {
                    let w = crate::anchor_pos(node, side);
                    let p = canvas.world_to_screen(min, w);
                    let r = 4.0 * canvas.zoom.clamp(0.7, 1.3);
                    painter.circle_filled(p, r, style.anchor_fill);
                    painter.circle_stroke(p, r, Stroke::new(1.5, style.anchor_stroke));
                }
            }
            if node.is_code_block && canvas.selected == Some(id) {
                for (_, pos) in Self::resize_handle_positions(rect.expand(4.0)) {
                    let handle = Rect::from_center_size(pos, vec2(RESIZE_HANDLE_SIZE, RESIZE_HANDLE_SIZE));
                    painter.rect_filled(handle, 0.0, Color32::WHITE);
                    painter.rect_stroke(
                        handle,
                        0.0,
                        Stroke::new(1.5, style.selection),
                        StrokeKind::Inside,
                    );
                }
            }
        }
    }

    fn draw_link(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        let Some(link) = canvas.link.as_ref() else {
            return;
        };
        let Some(node) = graph.node(link.from) else {
            return;
        };
        let min = rect_min(canvas);
        let start_w = crate::anchor_pos(node, link.side);
        let start = canvas.world_to_screen(min, start_w);
        let end = canvas.world_to_screen(min, link.current);
        let points = bezier_points(start, end, link.side);
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            points,
            false,
            Color32::TRANSPARENT,
            Stroke::new(2.0, style.selection),
        ));
    }
}

/// draw_* 只拿到 &Self，没有 rect；从缓存里取。首帧 show 已经写了缓存。
fn rect_min(canvas: &ArchitectureCanvas) -> Pos2 {
    canvas
        .last_rect
        .map(|r| r.min)
        .unwrap_or_else(|| Pos2::ZERO)
}
