use super::*;

impl ArchitectureCanvas {
    /// 当前对齐参考线（只读）。拖动端点命中吸附时非空，松手即清空。
    /// 主要供 UI 层拖拽回归测试断言「参考线出现→消失」用。
    pub fn alignment_guides(&self) -> &[crate::AlignGuide] {
        &self.guides
    }

    /// 当前选中的平滑曲线下标（只读，供测试/上层判断）。
    pub fn selected_curve_index(&self) -> Option<usize> {
        self.selected_curve
    }

    /// 当前主选中的无箭头直线下标（只读）。
    pub fn selected_line_index(&self) -> Option<usize> {
        self.selected_line
    }

    /// 当前主选中的拱形贝塞尔下标（只读）。
    pub fn selected_bezier_index(&self) -> Option<usize> {
        self.selected_bezier
    }

    /// 取消自由图元文字编辑（不提交）。
    pub fn cancel_free_text_edit(&mut self) {
        self.editing_free_text = None;
    }

    /// 当前自由图元文字编辑态的目标/下标/缓冲（只读，供测试断言双击进入编辑）。
    pub fn editing_free_text_info(&self) -> Option<(crate::canvas::FreeTextTarget, usize, &str)> {
        self.editing_free_text
            .as_ref()
            .map(|e| (e.target, e.index, e.buffer.as_str()))
    }

    /// 当前普通/图片文字编辑态：(节点 id, 缓冲)。供测试断言双击进入编辑。
    pub fn editing_text_info(&self) -> Option<(crate::NodeId, &str)> {
        self.editing
            .as_ref()
            .filter(|e| e.cell.is_none())
            .map(|e| (e.id, e.buffer.as_str()))
    }

    /// 当前表格单元格编辑态：(节点 id, 行, 列, 缓冲)。供测试断言双击命中了正确单元格。
    pub fn editing_cell_info(&self) -> Option<(crate::NodeId, usize, usize, &str)> {
        self.editing
            .as_ref()
            .and_then(|e| e.cell.map(|(row, col)| (e.id, row, col, e.buffer.as_str())))
    }

    /// 命中选中直线的端点，返回 (直线下标, 点下标 0=start/1=end)。
    pub(crate) fn hit_line_control(
        &self,
        graph: &ArchitectureGraph,
        min: egui::Pos2,
        pointer: egui::Pos2,
    ) -> Option<(usize, usize)> {
        let index = self.selected_line?;
        let line = graph.lines().get(index)?;
        let radius = 11.0;
        for (j, p) in [line.start, line.end].iter().enumerate() {
            if (self.world_to_screen(min, *p) - pointer).length() <= radius {
                return Some((index, j));
            }
        }
        None
    }

    /// 命中选中贝塞尔的控制点，返回 (曲线下标, 点下标 0..4)。
    pub(crate) fn hit_bezier_control(
        &self,
        graph: &ArchitectureGraph,
        min: egui::Pos2,
        pointer: egui::Pos2,
    ) -> Option<(usize, usize)> {
        let index = self.selected_bezier?;
        let b = graph.beziers().get(index)?;
        let radius = 11.0;
        for (j, p) in [b.p0, b.p1, b.p2, b.p3].iter().enumerate() {
            if (self.world_to_screen(min, *p) - pointer).length() <= radius {
                return Some((index, j));
            }
        }
        None
    }

    /// 命中选中曲线的贝塞尔控制点，返回 (曲线下标, 点下标 0..4)。
    pub(crate) fn hit_curve_control(
        &self,
        graph: &ArchitectureGraph,
        min: egui::Pos2,
        pointer: egui::Pos2,
    ) -> Option<(usize, usize)> {
        let index = self.selected_curve?;
        let curve = graph.curves().get(index)?;
        let radius = 11.0;
        for (j, p) in [curve.p0, curve.p1, curve.p2, curve.p3].iter().enumerate() {
            let screen = self.world_to_screen(min, *p);
            if (screen - pointer).length() <= radius {
                return Some((index, j));
            }
        }
        None
    }

    /// 命中选中草图的控制点（首/中/尾），返回 (草图下标, 点下标)。
    pub(crate) fn hit_sketch_control(
        &self,
        graph: &ArchitectureGraph,
        min: egui::Pos2,
        pointer: egui::Pos2,
    ) -> Option<(usize, usize)> {
        let index = self.selected_sketch?;
        let sketch = graph.sketches().get(index)?;
        let radius = 11.0;
        for pi in [
            0usize,
            sketch.points.len() / 2,
            sketch.points.len().saturating_sub(1),
        ] {
            if let Some(p) = sketch.points.get(pi) {
                let screen = self.world_to_screen(min, *p);
                if (screen - pointer).length() <= radius {
                    return Some((index, pi));
                }
            }
        }
        None
    }

    /// 每帧推进图形拖拽浮层动画：位置阻尼跟随指针，抬起进度平滑到 1，并清理过期涟漪。
    /// `dt` 是帧间隔秒数，`now` 是 egui 全局时间。
    pub fn update_ghost_anim(&mut self, pointer: Option<Pos2>, dt: f32, now: f64) {
        if self.ghost.is_some() {
            if let Some(p) = pointer {
                match self.ghost_eased_pos {
                    Some(cur) => {
                        // 指数阻尼：帧率无关，约 0.08s 追上大半距离，产生柔和拖拽拖尾。
                        let k = 1.0 - (-dt / 0.08).exp();
                        self.ghost_eased_pos = Some(cur.lerp(p, k));
                    }
                    None => self.ghost_eased_pos = Some(p),
                }
            }
            self.ghost_lift = (self.ghost_lift + dt / 0.14).min(1.0);
        } else {
            self.ghost_eased_pos = None;
            self.ghost_lift = 0.0;
        }
        self.drop_ripples.retain(|(_, start)| now - *start < 0.55);
    }

    /// 记录一次落点涟漪；由弹窗在松手落点调用。
    pub fn note_drop(&mut self, pos: Pos2, now: f64) {
        self.drop_ripples.push((pos, now));
        // 最多保留几个，避免快速连续拖入时无限增长。
        if self.drop_ripples.len() > 8 {
            self.drop_ripples.remove(0);
        }
    }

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

    pub fn take_chart_edit_request(&mut self) -> Option<NodeId> {
        self.chart_edit_request.take()
    }

    pub fn take_map_edit_request(&mut self) -> Option<NodeId> {
        self.map_edit_request.take()
    }

    pub fn take_formula_edit_request(&mut self) -> Option<NodeId> {
        self.formula_edit_request.take()
    }

    /// 在视图中心插入公式节点（按排版尺寸定大小）并选中。
    pub fn add_formula_at_center(&mut self, graph: &mut ArchitectureGraph, source: &str) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let source = crate::clean_latex_source(source);
        let (w, h) = crate::formula_node_size(&source, crate::FORMULA_FONT_SIZE);
        self.push_history(graph);
        let id = graph.add_formula(world - vec2(w * 0.5, h * 0.5), source);
        self.select_single(id);
        id
    }

    /// 让节点立即进入画布内联文字编辑（插入纯文本后直接可输入）。
    pub fn start_editing(&mut self, graph: &ArchitectureGraph, id: NodeId) -> bool {
        let Some(node) = graph.node(id) else {
            return false;
        };
        // 公式节点只能通过公式弹窗编辑，不能进入普通文本内联编辑。
        if node.is_formula() {
            return false;
        }
        let min = self.last_rect.map(|r| r.min).unwrap_or(egui::Pos2::ZERO);
        self.editing = Some(super::TextEditState {
            id,
            buffer: node.text.clone(),
            pos: self.world_to_screen(min, node.pos),
            cell: None,
        });
        self.selected = Some(id);
        true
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
        glyph: Option<crate::ShapeGlyph>,
    ) -> NodeId {
        let pos = world_center - size * 0.5;
        self.push_history(graph);
        let id = graph.add_node_with_size(pos, size, text, shape);
        if let Some(node) = graph.node_mut(id) {
            node.style = style;
            node.glyph = glyph;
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
        glyph: Option<crate::ShapeGlyph>,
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
            glyph,
        )
    }

    /// BPMN 图标预设：复用 add_preset_at 的插入流程，再给节点标记图标名。
    pub fn add_bpmn_preset_at(
        &mut self,
        graph: &mut ArchitectureGraph,
        world_center: Vec2,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
        bpmn: impl Into<String>,
    ) -> NodeId {
        let id = self.add_preset_at(graph, world_center, text, shape, size, style, None);
        if let Some(node) = graph.node_mut(id) {
            node.bpmn = Some(bpmn.into());
        }
        id
    }

    /// BPMN 图标预设：放到视野中心附近。
    pub fn add_bpmn_preset_node(
        &mut self,
        graph: &mut ArchitectureGraph,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
        bpmn: impl Into<String>,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let stagger = (graph.node_count() % 5) as f32 * 22.0;
        self.add_bpmn_preset_at(
            graph,
            world + vec2(stagger, stagger),
            text,
            shape,
            size,
            style,
            bpmn,
        )
    }

    /// 数据可视化图表预设：复用 add_preset_at，再给节点标记图表名。
    #[allow(clippy::too_many_arguments)]
    pub fn add_dataviz_preset_at(
        &mut self,
        graph: &mut ArchitectureGraph,
        world_center: Vec2,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
        dataviz: impl Into<String>,
    ) -> NodeId {
        let id = self.add_preset_at(graph, world_center, text, shape, size, style, None);
        if let Some(node) = graph.node_mut(id) {
            node.dataviz = Some(dataviz.into());
        }
        id
    }

    /// 数据可视化图表预设：放到视野中心附近。
    pub fn add_dataviz_preset_node(
        &mut self,
        graph: &mut ArchitectureGraph,
        text: impl Into<String>,
        shape: crate::NodeShape,
        size: Vec2,
        style: NodeStyleOverride,
        dataviz: impl Into<String>,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let stagger = (graph.node_count() % 5) as f32 * 22.0;
        self.add_dataviz_preset_at(
            graph,
            world + vec2(stagger, stagger),
            text,
            shape,
            size,
            style,
            dataviz,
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

    /// 在视图中心插入表格节点并选中（不触发重命名）。
    pub fn add_table_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        rows: usize,
        cols: usize,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let cols_f = cols as f32;
        let rows_f = rows as f32;
        self.push_history(graph);
        let id = graph.add_table(world - vec2(cols_f * 65.0, rows_f * 22.0), rows, cols);
        self.select_single(id);
        id
    }

    /// 在视图中心插入图片节点（内嵌 data URI）。aspect 为高/宽比。
    pub fn add_image_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        data_uri: impl Into<String>,
        aspect: f32,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let h = (260.0 * aspect).clamp(60.0, 520.0) + 26.0;
        self.push_history(graph);
        let id = graph.add_image(world - vec2(130.0, h * 0.5), data_uri, aspect);
        self.select_single(id);
        id
    }

    /// 在视图中心插入图表节点并选中。
    pub fn add_chart_at_center(
        &mut self,
        graph: &mut ArchitectureGraph,
        chart: crate::ArchChart,
    ) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        self.push_history(graph);
        let id = graph.add_chart(world - vec2(190.0, 130.0), chart);
        self.select_single(id);
        self.chart_edit_request = Some(id);
        id
    }

    /// 在视图中心插入地图节点（按轮廓宽高比定尺寸）并选中。
    pub fn add_map_at_center(&mut self, graph: &mut ArchitectureGraph, map_id: &str) -> NodeId {
        let (min, center) = self
            .last_rect
            .map(|r| (r.min, r.center()))
            .unwrap_or((Pos2::ZERO, pos2(500.0, 300.0)));
        let world = self.screen_to_world(min, center);
        let (w, h) = crate::map_node_size(map_id);
        self.push_history(graph);
        let id = graph.add_map(world - vec2(w * 0.5, h * 0.5), map_id);
        self.select_single(id);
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

    pub(crate) fn prune_selection(&mut self, graph: &ArchitectureGraph) {
        self.selected_nodes.retain(|id| graph.node(*id).is_some());
        self.selected = self.selected_nodes.iter().next().copied();
        if let Some(edge) = self.selected_edge.as_ref() {
            if graph.node(edge.from).is_none() || graph.node(edge.to).is_none() {
                self.selected_edge = None;
            }
        }
    }

    pub(crate) fn select_single(&mut self, id: NodeId) {
        self.clear_selection();
        self.selected = Some(id);
        self.selected_nodes.insert(id);
    }

    pub(crate) fn toggle_selected(&mut self, id: NodeId) {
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
        // 自由图元也一并全选：曲线、手绘草图、自由箭头。
        for i in 0..graph.curves().len() {
            self.selected_curves.insert(i);
        }
        for i in 0..graph.sketches().len() {
            self.selected_sketches.insert(i);
        }
        for i in 0..graph.free_arrows().len() {
            self.selected_free_arrows.insert(i);
        }
        for i in 0..graph.lines().len() {
            self.selected_lines.insert(i);
        }
        for i in 0..graph.beziers().len() {
            self.selected_beziers.insert(i);
        }
        // 主选中项供控制点/手柄显示用；没有节点时也指向第一个自由图元。
        self.selected_curve = graph.curves().first().map(|_| 0);
        self.selected_sketch = if self.selected_curve.is_none() {
            graph.sketches().first().map(|_| 0)
        } else {
            None
        };
        self.selected_free_arrow =
            if self.selected_curve.is_none() && self.selected_sketch.is_none() {
                graph.free_arrows().first().map(|_| 0)
            } else {
                None
            };
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selected_edge = None;
        self.selected_group = None;
        self.selected_frame = None;
        self.selected_nodes.clear();
        self.selected_free_arrow = None;
        self.selected_sketch = None;
        self.selected_curve = None;
        self.selected_line = None;
        self.selected_bezier = None;
        self.selected_free_arrows.clear();
        self.selected_sketches.clear();
        self.selected_curves.clear();
        self.selected_lines.clear();
        self.selected_beziers.clear();
    }

    /// 把与矩形相交的自由图元（曲线/草图/自由箭头）加入多选集合。
    /// 采样点落入框内即视为选中，符合"框选"直觉。
    pub(crate) fn select_free_shapes_in_rect(
        &mut self,
        graph: &ArchitectureGraph,
        rect: egui::Rect,
    ) -> bool {
        let mut changed = false;
        let contains = |p: egui::Vec2| rect.contains(egui::pos2(p.x, p.y));
        for (i, curve) in graph.curves().iter().enumerate() {
            if curve.sample(24).iter().any(|p| contains(*p)) {
                changed |= self.selected_curves.insert(i);
            }
        }
        for (i, sketch) in graph.sketches().iter().enumerate() {
            if sketch.points.iter().any(|p| contains(*p)) {
                changed |= self.selected_sketches.insert(i);
            }
        }
        for (i, arrow) in graph.free_arrows().iter().enumerate() {
            if arrow.points().iter().any(|p| contains(*p)) {
                changed |= self.selected_free_arrows.insert(i);
            }
        }
        for (i, line) in graph.lines().iter().enumerate() {
            if line.sample().iter().any(|p| contains(*p)) {
                changed |= self.selected_lines.insert(i);
            }
        }
        for (i, b) in graph.beziers().iter().enumerate() {
            if b.sample(24).iter().any(|p| contains(*p)) {
                changed |= self.selected_beziers.insert(i);
            }
        }
        changed
    }

    /// 只选中一个自由图元：清空其它自由图元的单选与多选集合。
    pub(crate) fn select_only_free(&mut self, kind: crate::canvas::FreeTextTarget, index: usize) {
        self.selected_free_arrow = None;
        self.selected_sketch = None;
        self.selected_curve = None;
        self.selected_line = None;
        self.selected_bezier = None;
        self.selected_free_arrows.clear();
        self.selected_sketches.clear();
        self.selected_curves.clear();
        self.selected_lines.clear();
        self.selected_beziers.clear();
        match kind {
            crate::canvas::FreeTextTarget::Curve => self.selected_curve = Some(index),
            crate::canvas::FreeTextTarget::Sketch => self.selected_sketch = Some(index),
            crate::canvas::FreeTextTarget::Arrow => self.selected_free_arrow = Some(index),
            crate::canvas::FreeTextTarget::Line => self.selected_line = Some(index),
            crate::canvas::FreeTextTarget::Bezier => self.selected_bezier = Some(index),
        }
    }

    /// 批量删除所有选中的自由图元（曲线/草图/箭头），合并单选与多选集合。
    /// 按索引降序删除，避免删除后索引错位。
    pub(crate) fn delete_selected_free_shapes(&mut self, graph: &mut ArchitectureGraph) -> bool {
        let mut changed = false;
        let mut arrows: Vec<usize> = self.selected_free_arrows.iter().copied().collect();
        if let Some(i) = self.selected_free_arrow {
            arrows.push(i);
        }
        arrows.sort_unstable();
        arrows.dedup();
        for i in arrows.into_iter().rev() {
            changed |= graph.remove_free_arrow(i);
        }
        self.selected_free_arrows.clear();
        self.selected_free_arrow = None;

        let mut sketches: Vec<usize> = self.selected_sketches.iter().copied().collect();
        if let Some(i) = self.selected_sketch {
            sketches.push(i);
        }
        sketches.sort_unstable();
        sketches.dedup();
        for i in sketches.into_iter().rev() {
            changed |= graph.remove_sketch(i);
        }
        self.selected_sketches.clear();
        self.selected_sketch = None;

        let mut curves: Vec<usize> = self.selected_curves.iter().copied().collect();
        if let Some(i) = self.selected_curve {
            curves.push(i);
        }
        curves.sort_unstable();
        curves.dedup();
        for i in curves.into_iter().rev() {
            changed |= graph.remove_curve(i);
        }
        self.selected_curves.clear();
        self.selected_curve = None;

        let mut lines: Vec<usize> = self.selected_lines.iter().copied().collect();
        if let Some(i) = self.selected_line {
            lines.push(i);
        }
        lines.sort_unstable();
        lines.dedup();
        for i in lines.into_iter().rev() {
            changed |= graph.remove_line(i);
        }
        self.selected_lines.clear();
        self.selected_line = None;

        let mut beziers: Vec<usize> = self.selected_beziers.iter().copied().collect();
        if let Some(i) = self.selected_bezier {
            beziers.push(i);
        }
        beziers.sort_unstable();
        beziers.dedup();
        for i in beziers.into_iter().rev() {
            changed |= graph.remove_bezier(i);
        }
        self.selected_beziers.clear();
        self.selected_bezier = None;
        changed
    }

    /// 把落在套索多边形内的自由图元加入多选集合。
    pub(crate) fn select_free_shapes_in_poly(
        &mut self,
        graph: &ArchitectureGraph,
        poly: &[egui::Pos2],
    ) -> bool {
        let mut changed = false;
        let inside = |p: egui::Vec2| crate::point_in_polygon(egui::pos2(p.x, p.y), poly);
        for (i, curve) in graph.curves().iter().enumerate() {
            if curve.sample(24).iter().any(|p| inside(*p)) {
                changed |= self.selected_curves.insert(i);
            }
        }
        for (i, sketch) in graph.sketches().iter().enumerate() {
            if sketch.points.iter().any(|p| inside(*p)) {
                changed |= self.selected_sketches.insert(i);
            }
        }
        for (i, arrow) in graph.free_arrows().iter().enumerate() {
            if arrow.points().iter().any(|p| inside(*p)) {
                changed |= self.selected_free_arrows.insert(i);
            }
        }
        for (i, line) in graph.lines().iter().enumerate() {
            if line.sample().iter().any(|p| inside(*p)) {
                changed |= self.selected_lines.insert(i);
            }
        }
        for (i, b) in graph.beziers().iter().enumerate() {
            if b.sample(24).iter().any(|p| inside(*p)) {
                changed |= self.selected_beziers.insert(i);
            }
        }
        changed
    }

    /// 只清节点选择，保留当前选中的边（拖动拐点时用）。
    pub fn clear_node_selection(&mut self) {
        self.selected = None;
        self.selected_nodes.clear();
    }

    pub(crate) fn selection_center(&self, graph: &ArchitectureGraph) -> Option<Vec2> {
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
}
