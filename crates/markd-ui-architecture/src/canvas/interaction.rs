use super::*;

impl ArchitectureCanvas {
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
        // 图形拖拽浮层的缓动动画：即使指针静止也要继续推进抬起/涟漪，保证有动画感。
        let now = ui.input(|i| i.time);
        {
            let (dt, ptr) = ui.input(|i| (i.stable_dt, i.pointer.hover_pos()));
            self.update_ghost_anim(ptr, dt, now);
            if self.ghost.is_some() || !self.drop_ripples.is_empty() {
                ui.ctx().request_repaint();
            }
        }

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

        // 编辑态下不处理画布拖动：中文 IME 组合时事件可能穿透到画布，
        // 提前提交会把尚未 commit 的 preedit 状态写回节点导致文字消失。
        if self.editing.is_none() && response.drag_started() && !response.double_clicked() {
            self.commit_editing(graph);
            // 关键：按下点的命中必须用 press_origin()（按键真正落下的位置），不能用当前指针。
            // drag_started() 要等指针移出 6px 才触发，那一帧指针早已离开连接点/锚点，
            // 用当前指针去 hit 会全部落空——这就是「点连接点拖不出箭头」的根因。
            let pointer = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| response.interact_pointer_pos())
                .or_else(|| ui.input(|i| i.pointer.hover_pos()));
            if let Some(p) = pointer {
                let world = self.screen_to_world(rect.min, p);
                if self.lasso_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                {
                    // 套索选择：自由圈选，不命中节点/锚点，逐点记录轨迹。
                    self.drag = Some(DragState::Lasso {
                        points: vec![world],
                    });
                } else if self.freehand_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                {
                    // 自由连接线：不命中任何节点/锚点，直接从按下点开始记录手绘轨迹。
                    self.clear_node_selection();
                    self.selected_edge = None;
                    self.drag = Some(DragState::Sketch {
                        points: vec![world],
                    });
                } else if self.curve_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                    && graph.hit_curve(world, 8.0 / self.zoom).is_none()
                {
                    // 曲线连接线：画布空白处按下即定起点，拖动到终点松手生成 S 形曲线。
                    // 若命中已有曲线则跳过新建，交给下方 hit_curve 分支选中（可选中/删除）。
                    self.clear_node_selection();
                    self.selected_edge = None;
                    self.drag = Some(DragState::CurveNew {
                        start: world,
                        current: world,
                    });
                } else if self.line_draw_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                    && graph.hit_line(world, 8.0 / self.zoom).is_none()
                    && graph.hit_node(world).is_none()
                {
                    // 线条工具：空白处按下定起点，拖动到终点松手生成无箭头直线。
                    self.clear_node_selection();
                    self.selected_edge = None;
                    self.drag = Some(DragState::LineNew {
                        start: world,
                        current: world,
                    });
                } else if self.bezier_draw_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                    && graph.hit_bezier(world, 8.0 / self.zoom).is_none()
                    && graph.hit_node(world).is_none()
                {
                    // 贝塞尔工具：空白处按下定起点，拖动到终点松手生成拱形曲线。
                    self.clear_node_selection();
                    self.selected_edge = None;
                    self.drag = Some(DragState::BezierNew {
                        start: world,
                        current: world,
                    });
                } else if self.shape_draw_mode
                    && !space_down
                    && !response.drag_started_by(PointerButton::Middle)
                    && graph.hit_node(world).is_none()
                    && graph.hit_free_arrow(world, 10.0 / self.zoom).is_none()
                    && self
                        .hit_connector(graph, rect.min, p, CONNECTOR_HIT_RADIUS)
                        .is_none()
                    && self.hit_rotate_handle(graph, p).is_none()
                    && self
                        .hit_resize_handle(graph, rect.min, p, RESIZE_HANDLE_HIT_RADIUS)
                        .is_none()
                    && hit_edge(graph, p, rect.min, &transform, 8.0).is_none()
                {
                    // 选择工具：仅在空白处按下才画矩形；命中节点/手柄/箭头时仍走下方正常交互。
                    self.clear_node_selection();
                    self.selected_edge = None;
                    self.drag = Some(DragState::ShapeDraw {
                        start: world,
                        current: world,
                    });
                } else if self.minimap_open && minimap_rect.contains(p) {
                    self.jump_to_minimap(graph, rect, minimap_rect, p);
                } else if let Some(id) = self.hit_rotate_handle(graph, p) {
                    // 顶部旋转手柄：记录按下角度与已有旋转角，拖动增量累加实现 360° 无限旋转。
                    if let Some(node) = graph.node(id) {
                        let center = node.center();
                        let center_screen = self.world_to_screen(rect.min, center);
                        let start_angle = (p - center_screen).angle();
                        let base = node.style.rotation.unwrap_or(0.0);
                        self.drag = Some(DragState::Rotate {
                            id,
                            center,
                            start_angle,
                            base_rotation: base,
                        });
                    }
                } else if let Some((id, side)) = self
                    .hit_connector(graph, rect.min, p, CONNECTOR_HIT_RADIUS)
                    .filter(|(id, _)| {
                        graph
                            .node(*id)
                            .map(|n| n.style.lock_flags.unwrap_or(0) & crate::LOCK_START == 0)
                            .unwrap_or(true)
                    })
                {
                    // 外侧圆形连接点：拖动即可拉出一条带箭头的连线（锁定起点时不响应）。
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
                } else if let Some((id, handle)) =
                    self.hit_resize_handle(graph, rect.min, p, RESIZE_HANDLE_HIT_RADIUS)
                {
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
                } else if let Some((from, to)) = self.selected_edge.as_ref().and_then(|sel| {
                    let edge = graph
                        .edges()
                        .iter()
                        .find(|e| e.from == sel.from && e.to == sel.to)?;
                    let handle = edge_fold_handle(graph, edge)?;
                    let screen = rect.min + transform.mul_pos(handle).to_vec2();
                    (screen.distance(p) <= 9.0).then_some((sel.from, sel.to))
                }) {
                    // 选中边的中部折叠手柄：命中则进入折叠拖动。
                    self.push_history(graph);
                    self.drag = Some(DragState::EdgeFold { from, to });
                } else if let Some((id, side)) = hit_anchor(graph, p, rect.min, &transform, 9.0)
                    .filter(|(id, _)| {
                        graph
                            .node(*id)
                            .map(|n| n.style.lock_flags.unwrap_or(0) & crate::LOCK_START == 0)
                            .unwrap_or(true)
                    })
                {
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
                } else if let Some((index, part)) =
                    self.hit_free_arrow_part(graph, world, 10.0 / self.zoom)
                {
                    if let Some(arrow) = graph.free_arrows().get(index).cloned() {
                        self.select_only_free(crate::canvas::FreeTextTarget::Arrow, index);
                        self.clear_node_selection();
                        self.selected_edge = None;
                        self.push_history(graph);
                        self.drag = Some(DragState::FreeArrowEdit {
                            index,
                            part,
                            start_pointer: world,
                            original: arrow,
                        });
                    }
                } else if let Some((index, point)) = self.hit_line_control(graph, rect.min, p) {
                    // 选中直线的端点：拖动调整。
                    self.push_history(graph);
                    self.drag = Some(DragState::LineControl { line: index, point });
                } else if let Some((index, point)) = self.hit_bezier_control(graph, rect.min, p) {
                    // 选中贝塞尔的控制点：拖动调整。
                    self.push_history(graph);
                    self.drag = Some(DragState::BezierControl {
                        bezier: index,
                        point,
                    });
                } else if let Some((index, point)) = self.hit_curve_control(graph, rect.min, p) {
                    // 选中曲线的贝塞尔控制点：拖动调整曲线形状。
                    self.push_history(graph);
                    self.drag = Some(DragState::CurveControl {
                        curve: index,
                        point,
                    });
                } else if let Some((index, point)) = self.hit_sketch_control(graph, rect.min, p) {
                    // 选中草图的控制点：拖动调整轨迹。
                    self.push_history(graph);
                    self.drag = Some(DragState::SketchControl {
                        sketch: index,
                        point,
                    });
                } else if let Some(index) = graph.hit_curve(world, 8.0 / self.zoom) {
                    // 平滑曲线：点击选中，可按 Delete 删除。
                    self.select_only_free(crate::canvas::FreeTextTarget::Curve, index);
                    self.selected_edge = None;
                    self.clear_node_selection();
                } else if let Some(index) = graph.hit_sketch(world, 8.0 / self.zoom) {
                    // 手绘草图：点击选中，可按 Delete 删除（不做拖动以避免误改轨迹）。
                    self.select_only_free(crate::canvas::FreeTextTarget::Sketch, index);
                    self.selected_edge = None;
                    self.clear_node_selection();
                } else if let Some(index) = graph.hit_line(world, 8.0 / self.zoom) {
                    // 无箭头直线：点击选中。
                    self.select_only_free(crate::canvas::FreeTextTarget::Line, index);
                    self.selected_edge = None;
                    self.clear_node_selection();
                } else if let Some(index) = graph.hit_bezier(world, 8.0 / self.zoom) {
                    // 拱形贝塞尔：点击选中。
                    self.select_only_free(crate::canvas::FreeTextTarget::Bezier, index);
                    self.selected_edge = None;
                    self.clear_node_selection();
                } else {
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
                        let starts: Vec<(NodeId, Vec2)> = self
                            .selected_nodes
                            .iter()
                            .filter_map(|id| graph.node(*id).map(|n| (*id, n.pos)))
                            .collect();
                        let dragged_ids: Vec<NodeId> = starts.iter().map(|(id, _)| *id).collect();
                        // 快照附着在拖动节点上的自由箭头与边的拐点，拖动时用「快照+shift」整条平移。
                        let attached_tol = 8.0 / self.zoom;
                        let linked_arrows: Vec<(usize, crate::ArchFreeArrow)> = graph
                            .free_arrows()
                            .iter()
                            .enumerate()
                            .filter(|(_, a)| {
                                crate::point_attached_to_nodes(
                                    graph,
                                    &dragged_ids,
                                    a.start,
                                    attached_tol,
                                )
                            })
                            .map(|(i, a)| (i, a.clone()))
                            .collect();
                        let linked_edges: Vec<(NodeId, NodeId, Vec<Vec2>)> = graph
                            .edges()
                            .iter()
                            .filter(|e| {
                                dragged_ids.contains(&e.from) || dragged_ids.contains(&e.to)
                            })
                            .filter(|e| !e.waypoints.is_empty())
                            .map(|e| (e.from, e.to, e.waypoints.clone()))
                            .collect();
                        self.push_history(graph);
                        self.drag = Some(DragState::Node {
                            primary: id,
                            starts,
                            linked_arrows,
                            linked_edges,
                        });
                    } else if self.free_arrow_mode && !space_down && !middle {
                        self.clear_selection();
                        self.selected_free_arrow = None;
                        self.push_history(graph);
                        self.drag = Some(DragState::FreeArrowNew {
                            start: world,
                            current: world,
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
                Some(DragState::CurveNew {
                    ref mut current, ..
                })
                | Some(DragState::LineNew {
                    ref mut current, ..
                })
                | Some(DragState::BezierNew {
                    ref mut current, ..
                }) => {
                    if let Some(world) = dragged_world {
                        *current = world;
                    }
                }
                Some(DragState::ShapeDraw {
                    ref mut current, ..
                }) => {
                    if let Some(world) = dragged_world {
                        *current = world;
                    }
                }
                Some(DragState::Lasso { ref mut points }) => {
                    if let Some(world) = dragged_world {
                        let min_step = 3.0 / self.zoom;
                        if points
                            .last()
                            .is_none_or(|last| (*last - world).length() >= min_step)
                        {
                            points.push(world);
                        }
                    }
                }
                Some(DragState::Sketch { ref mut points }) => {
                    if let Some(world) = dragged_world {
                        // 最小间距过滤：避免指针微动产生过密的点，同时保留手绘细节。
                        let min_step = 2.0 / self.zoom;
                        if points
                            .last()
                            .is_none_or(|last| (*last - world).length() >= min_step)
                        {
                            points.push(world);
                        }
                    }
                }
                Some(DragState::Node {
                    primary,
                    ref starts,
                    ref linked_arrows,
                    ref linked_edges,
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
                    // 锁定水平/垂直位置：主选中节点锁住某个轴时，整体拖拽（含附着箭头）也不动该轴。
                    let primary_flags = graph
                        .node(primary)
                        .and_then(|n| n.style.lock_flags)
                        .unwrap_or(0);
                    if primary_flags & crate::LOCK_X != 0 {
                        shift.x = 0.0;
                    }
                    if primary_flags & crate::LOCK_Y != 0 {
                        shift.y = 0.0;
                    }
                    for (id, start) in starts.iter() {
                        if let Some(node) = graph.node_mut(*id) {
                            let flags = node.style.lock_flags.unwrap_or(0);
                            let mut pos = *start + shift;
                            if flags & crate::LOCK_X != 0 {
                                pos.x = start.x;
                            }
                            if flags & crate::LOCK_Y != 0 {
                                pos.y = start.y;
                            }
                            if (node.pos - pos).length() > 0.01 {
                                node.pos = pos;
                                changed = true;
                            }
                        }
                    }
                    // 附着在拖动节点上的连线整条跟随：用「快照 + shift」重算，
                    // 与节点自身的 pos=start+shift 同口径，绝不逐帧累加。
                    for (index, original) in linked_arrows.iter() {
                        if let Some(arrow) = graph.free_arrow_mut(*index) {
                            let moved = crate::ArchFreeArrow {
                                start: original.start + shift,
                                end: original.end + shift,
                                bend_y: original.bend_y.map(|y| y + shift.y),
                                bend_x: original.bend_x.map(|x| x + shift.x),
                                ..original.clone()
                            };
                            if moved != *arrow {
                                *arrow = moved;
                                changed = true;
                            }
                        }
                    }
                    for (from, to, original_waypoints) in linked_edges.iter() {
                        if let Some(edge) = graph.edge_mut(*from, *to) {
                            let moved: Vec<Vec2> =
                                original_waypoints.iter().map(|w| *w + shift).collect();
                            if moved != edge.waypoints {
                                edge.waypoints = moved;
                                changed = true;
                            }
                        }
                    }
                    self.guides = guides;
                }
                Some(DragState::Rotate {
                    id,
                    center,
                    start_angle,
                    base_rotation,
                }) => {
                    if let (Some(world), Some(node)) = (dragged_world, graph.node_mut(id)) {
                        // 指针相对节点中心的世界角度（y 向下，顺时针为正）。
                        let delta_angle = (world - center).angle() - start_angle;
                        // 归一化到 (-PI, PI]，避免跨 ±180 时角度跳变；累加基数实现无限旋转。
                        let delta_angle = wrap_angle(delta_angle);
                        node.style.rotation = Some(wrap_angle(base_rotation + delta_angle));
                        changed = true;
                    }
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
                Some(DragState::CurveControl { curve, point }) => {
                    if let Some(world) = dragged_world
                        && let Some(c) = graph.curve_mut(curve)
                    {
                        match point {
                            0 => c.p0 = world,
                            1 => c.p1 = world,
                            2 => c.p2 = world,
                            3 => c.p3 = world,
                            _ => {}
                        }
                        changed = true;
                    }
                }
                Some(DragState::LineControl { line, point }) => {
                    if let Some(world) = dragged_world
                        && let Some(l) = graph.line_mut(line)
                    {
                        match point {
                            0 => l.start = world,
                            1 => l.end = world,
                            _ => {}
                        }
                        changed = true;
                    }
                }
                Some(DragState::BezierControl { bezier, point }) => {
                    if let Some(world) = dragged_world
                        && let Some(b) = graph.bezier_mut(bezier)
                    {
                        match point {
                            0 => b.p0 = world,
                            1 => b.p1 = world,
                            2 => b.p2 = world,
                            3 => b.p3 = world,
                            _ => {}
                        }
                        changed = true;
                    }
                }
                Some(DragState::SketchControl { sketch, point }) => {
                    if let Some(world) = dragged_world
                        && let Some(s) = graph.sketch_mut(sketch)
                        && let Some(p) = s.points.get_mut(point)
                    {
                        *p = world;
                        changed = true;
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
                Some(DragState::EdgeFold { from, to }) => {
                    if let Some(world) = dragged_world {
                        // 用当前路由的首尾点作折线基准；折叠后路线的锚点不变。
                        let endpoints = graph
                            .edges()
                            .iter()
                            .find(|e| e.from == from && e.to == to)
                            .and_then(|e| edge_route(graph, e))
                            .map(|r| match r {
                                EdgeRoute::Bezier(p) => (p[0], p[2]),
                                EdgeRoute::Polyline(p) => (
                                    p.first().copied().unwrap_or_default(),
                                    p.last().copied().unwrap_or_default(),
                                ),
                            });
                        if let (Some((start, end)), Some(edge)) =
                            (endpoints, graph.edge_mut(from, to))
                        {
                            edge.waypoints = fold_waypoints(start, end, world);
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
                    if let (Some(world), Some(node)) = (dragged_world, graph.node_mut(id)) {
                        let flags = node.style.lock_flags.unwrap_or(0);
                        let lock_w = flags & crate::LOCK_WIDTH != 0;
                        let lock_h = flags & crate::LOCK_HEIGHT != 0;
                        let lock_aspect = flags & crate::LOCK_ASPECT != 0;
                        if !(lock_w && lock_h) {
                            let delta = world - start_pointer;
                            let mut min = start_rect.min;
                            let mut max = start_rect.max;
                            use ResizeHandle::*;
                            let west = matches!(handle, NorthWest | West | SouthWest);
                            let east = matches!(handle, NorthEast | East | SouthEast);
                            let north = matches!(handle, NorthWest | North | NorthEast);
                            let south = matches!(handle, SouthWest | South | SouthEast);
                            if west && !lock_w {
                                min.x = (min.x + delta.x).min(max.x - CODE_MIN_W);
                            }
                            if east && !lock_w {
                                max.x = (max.x + delta.x).max(min.x + CODE_MIN_W);
                            }
                            if north && !lock_h {
                                min.y = (min.y + delta.y).min(max.y - CODE_MIN_H);
                            }
                            if south && !lock_h {
                                max.y = (max.y + delta.y).max(min.y + CODE_MIN_H);
                            }
                            let old_w = start_rect.width().max(1.0);
                            let old_h = start_rect.height().max(1.0);
                            let mut new_w = (max.x - min.x).max(CODE_MIN_W);
                            let mut new_h = (max.y - min.y).max(CODE_MIN_H);
                            if lock_aspect {
                                // 锁定纵横比：按变化更明显的一轴等比缩放；若宽或高单独锁定，
                                // 等比约束下另一维也保持原状。
                                if lock_w || lock_h {
                                    new_w = old_w;
                                    new_h = old_h;
                                } else {
                                    let sx = new_w / old_w;
                                    let sy = new_h / old_h;
                                    let scale = if (sx - 1.0).abs() >= (sy - 1.0).abs() {
                                        sx
                                    } else {
                                        sy
                                    };
                                    new_w = (old_w * scale).max(CODE_MIN_W);
                                    new_h = (old_h * scale).max(CODE_MIN_H);
                                }
                                // 以拖动的反方向为锚点重新摆正 min/max。
                                if west {
                                    max.x = start_rect.max.x;
                                    min.x = max.x - new_w;
                                } else if east {
                                    min.x = start_rect.min.x;
                                    max.x = min.x + new_w;
                                } else {
                                    let cx = start_rect.center().x;
                                    min.x = cx - new_w * 0.5;
                                    max.x = cx + new_w * 0.5;
                                }
                                if north {
                                    max.y = start_rect.max.y;
                                    min.y = max.y - new_h;
                                } else if south {
                                    min.y = start_rect.min.y;
                                    max.y = min.y + new_h;
                                } else {
                                    let cy = start_rect.center().y;
                                    min.y = cy - new_h * 0.5;
                                    max.y = cy + new_h * 0.5;
                                }
                            } else {
                                if lock_w {
                                    min.x = start_rect.min.x;
                                    max.x = start_rect.max.x;
                                }
                                if lock_h {
                                    min.y = start_rect.min.y;
                                    max.y = start_rect.max.y;
                                }
                            }
                            let new_pos = vec2(min.x, min.y);
                            let new_size = vec2(max.x - min.x, max.y - min.y);
                            if (node.pos - new_pos).length() > 0.01
                                || (node.size - new_size).length() > 0.01
                            {
                                node.pos = new_pos;
                                node.size = new_size;
                                changed = true;
                            }
                        }
                    }
                }
                Some(DragState::FreeArrowNew {
                    start: _,
                    ref mut current,
                }) => {
                    if let Some(world) = dragged_world {
                        *current = world;
                    }
                }
                Some(DragState::FreeArrowEdit {
                    index,
                    part,
                    start_pointer,
                    ref original,
                }) => {
                    if let Some(world) = dragged_world {
                        let delta = world - start_pointer;
                        let next = match part {
                            FreeArrowPart::Start => {
                                // 起点拖动：按箭头走向吸附，命中时写一条对齐参考线（松手自动清空）。
                                let moved = original.start + delta;
                                let snap_world = HORIZONTAL_SNAP_PX / self.zoom;
                                let (snapped, guide) =
                                    crate::ArchFreeArrow::snap_endpoint_with_guide(
                                        moved,
                                        original.end,
                                        original.is_horizontal(),
                                        snap_world,
                                        GUIDE_PAD / self.zoom,
                                    );
                                self.guides = guide.into_iter().collect();
                                crate::ArchFreeArrow {
                                    start: snapped,
                                    ..original.clone()
                                }
                            }
                            FreeArrowPart::End => {
                                // 终点拖动：按箭头走向吸附，命中时写一条对齐参考线。
                                let moved = original.end + delta;
                                let snap_world = HORIZONTAL_SNAP_PX / self.zoom;
                                let (snapped, guide) =
                                    crate::ArchFreeArrow::snap_endpoint_with_guide(
                                        moved,
                                        original.start,
                                        original.is_horizontal(),
                                        snap_world,
                                        GUIDE_PAD / self.zoom,
                                    );
                                self.guides = guide.into_iter().collect();
                                crate::ArchFreeArrow {
                                    end: snapped,
                                    ..original.clone()
                                }
                            }
                            FreeArrowPart::Bend => {
                                let snap_world = BEND_SNAP_PX / self.zoom;
                                if original.is_horizontal() {
                                    // 横向箭头：以当前折线高度（直线时取直线参照）为基准累加，
                                    // 再按阈值吸附成真直线。
                                    let base = original
                                        .bend_y
                                        .unwrap_or_else(|| original.straight_y_at_bend());
                                    crate::ArchFreeArrow {
                                        bend_y: original
                                            .bent_y_from_drag(base + delta.y, snap_world),
                                        ..original.clone()
                                    }
                                } else {
                                    // 竖向箭头：对称地拖 bend_x。
                                    let base = original
                                        .bend_x
                                        .unwrap_or_else(|| original.straight_x_at_bend());
                                    crate::ArchFreeArrow {
                                        bend_x: original
                                            .bent_x_from_drag(base + delta.x, snap_world),
                                        ..original.clone()
                                    }
                                }
                            }
                            FreeArrowPart::Move => crate::ArchFreeArrow {
                                start: original.start + delta,
                                end: original.end + delta,
                                bend_y: original.bend_y.map(|y| y + delta.y),
                                bend_x: original.bend_x.map(|x| x + delta.x),
                                ..original.clone()
                            },
                        };
                        if let Some(arrow) = graph.free_arrow_mut(index) {
                            *arrow = next;
                            changed = true;
                        }
                    }
                }
                Some(DragState::Pan) => self.pan += delta,
                // 拖连接点拉线时 self.drag 是 None（连线状态在 self.link），
                // 这里绝不能把它当 pan——否则画布跟着指针平移，视觉上整张图在晃。
                None => {
                    if self.link.is_none() {
                        self.pan += delta;
                    }
                }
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
            // 套索收尾：选中轨迹多边形内的所有节点，Shift 累加。
            if let Some(DragState::Lasso { points }) = self.drag.clone() {
                if points.len() >= 3 {
                    let additive = ui.input(|i| i.modifiers.shift);
                    if !additive {
                        self.clear_selection();
                    }
                    let poly: Vec<Pos2> = points.iter().map(|p| pos2(p.x, p.y)).collect();
                    for (id, node) in graph.nodes() {
                        let center = node.center();
                        if crate::point_in_polygon(pos2(center.x, center.y), &poly) {
                            self.selected_nodes.insert(id);
                            changed = true;
                        }
                    }
                    // 套索也要覆盖自由图元。
                    changed |= self.select_free_shapes_in_poly(graph, &poly);
                    self.selected = self.selected_nodes.iter().next().copied();
                    if self.selected.is_none() {
                        self.selected_curve = self.selected_curves.iter().next().copied();
                        self.selected_sketch = self.selected_sketches.iter().next().copied();
                        self.selected_free_arrow = self.selected_free_arrows.iter().next().copied();
                        self.selected_line = self.selected_lines.iter().next().copied();
                        self.selected_bezier = self.selected_beziers.iter().next().copied();
                    }
                }
            }
            // 曲线连接线收尾：起终点距离足够才生成 S 形曲线。
            if let Some(DragState::CurveNew { start, current }) = self.drag.clone() {
                if (current - start).length() > 8.0 / self.zoom {
                    self.push_history(graph);
                    graph.add_curve(ArchCurve::from_drag(start, current));
                    changed = true;
                }
            }
            // 线条工具收尾：生成无箭头直线并选中。
            if let Some(DragState::LineNew { start, current }) = self.drag.clone() {
                if (current - start).length() > 8.0 / self.zoom {
                    self.push_history(graph);
                    let index = graph.add_line(ArchLine::new(start, current));
                    self.select_only_free(crate::canvas::FreeTextTarget::Line, index);
                    changed = true;
                }
            }
            // 贝塞尔工具收尾：生成拱形曲线并选中。
            if let Some(DragState::BezierNew { start, current }) = self.drag.clone() {
                if (current - start).length() > 8.0 / self.zoom {
                    self.push_history(graph);
                    let index = graph.add_bezier(ArchBezier::from_drag(start, current));
                    self.select_only_free(crate::canvas::FreeTextTarget::Bezier, index);
                    changed = true;
                }
            }
            // 形状工具拖拽收尾：按拖拽范围生成对应形状的节点。
            if let Some(DragState::ShapeDraw { start, current }) = self.drag.clone() {
                let min = egui::vec2(start.x.min(current.x), start.y.min(current.y));
                let size = egui::vec2((start.x - current.x).abs(), (start.y - current.y).abs());
                if size.x > 6.0 / self.zoom && size.y > 6.0 / self.zoom {
                    self.push_history(graph);
                    let id = graph.add_node_with_size(min, size, "", self.shape_draw_kind);
                    self.select_single(id);
                    changed = true;
                    // 重复当前工具关闭时，画完退出形状绘制模式。
                    if !self.repeat_shape {
                        self.shape_draw_mode = false;
                    }
                }
            }
            // 手绘轨迹收尾：至少两个点才成线，忽略误触单击。
            if let Some(DragState::Sketch { points }) = self.drag.clone() {
                if points.len() >= 2 {
                    self.push_history(graph);
                    graph.add_sketch(crate::ArchSketch {
                        points,
                        text: String::new(),
                    });
                    changed = true;
                }
            }
            // 本次松手是否完成了一条连接线；用于「重复当前工具」关闭时退回选择。
            let mut drew_connector = false;
            if let Some(link) = self.link.take() {
                if let Some(to) = graph.hit_node(link.current) {
                    // 锁定终点的节点拒绝作为连线目标。
                    let end_locked = graph
                        .node(to)
                        .map(|n| n.style.lock_flags.unwrap_or(0) & crate::LOCK_END != 0)
                        .unwrap_or(false);
                    if !end_locked {
                        // 落到目标节点上：建一条带箭头的边。
                        self.push_history(graph);
                        changed |= graph.connect(link.from, to);
                        // 样式由连接线工具决定；自动避障独立控制「是否绕过中间节点」，
                        // 不再借「强制正交折线」来间接表达（Bezier 路由本身也支持绕行）。
                        let edge_style = self.default_edge_style;
                        if edge_style != crate::EdgeStyle::Bezier {
                            changed |= graph.set_edge_style(link.from, to, edge_style);
                        }
                        changed |= graph.set_edge_avoid_obstacles(link.from, to, self.auto_avoid);
                        drew_connector = true;
                    }
                } else {
                    // 落在空白处：留下一条从连接点出发、末端悬空的自由箭头。
                    // 原先这里什么都不做，「拖动时有箭头、松手就消失」就是这个缺口。
                    let start = graph
                        .node(link.from)
                        .map(|n| crate::anchor_pos(n, link.side));
                    if let Some(start) = start
                        && (link.current - start).length() > 8.0 / self.zoom
                    {
                        self.push_history(graph);
                        graph.add_free_arrow(crate::ArchFreeArrow::new(start, link.current));
                        changed = true;
                        drew_connector = true;
                    }
                }
            }
            if let Some(DragState::FreeArrowNew { start, current }) = self.drag.clone()
                && (current - start).length() > 8.0 / self.zoom
            {
                let index = graph.add_free_arrow(crate::ArchFreeArrow::new(start, current));
                self.select_only_free(crate::canvas::FreeTextTarget::Arrow, index);
                changed = true;
                drew_connector = true;
            }
            // 重复当前工具关闭时，画完一条线就退回选择模式（取消自由箭头工具）。
            if drew_connector && !self.repeat_connector {
                self.free_arrow_mode = false;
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
                // 框选也要覆盖曲线/草图/自由箭头。
                changed |= self.select_free_shapes_in_rect(graph, box_rect);
                self.selected = self.selected_nodes.iter().next().copied();
                // 主选中项：没有节点时让自由图元也显示手柄。
                if self.selected.is_none() {
                    self.selected_curve = self.selected_curves.iter().next().copied();
                    self.selected_sketch = self.selected_sketches.iter().next().copied();
                    self.selected_free_arrow = self.selected_free_arrows.iter().next().copied();
                    self.selected_line = self.selected_lines.iter().next().copied();
                    self.selected_bezier = self.selected_beziers.iter().next().copied();
                }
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
        // 文字编辑中：快捷键交给 TextEdit 处理（Ctrl+A/C/V 等），画布不拦截。
        if response.hovered()
            && (ctrl || meta)
            && self.editing.is_none()
            && self.editing_free_text.is_none()
        {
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
            && self.editing.is_none()
            && self.editing_label.is_none()
            && self.editing_free_text.is_none()
            && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            // 顺序关键：delete_selected_nodes 成功后会 clear_selection()，
            // 它会清掉自由图元/组/框的选中集合。所以先删这些，最后删节点。
            let had_free = !self.selected_free_arrows.is_empty()
                || !self.selected_sketches.is_empty()
                || !self.selected_curves.is_empty()
                || !self.selected_lines.is_empty()
                || !self.selected_beziers.is_empty()
                || self.selected_free_arrow.is_some()
                || self.selected_sketch.is_some()
                || self.selected_curve.is_some()
                || self.selected_line.is_some()
                || self.selected_bezier.is_some();
            if had_free {
                self.push_history(graph);
                changed |= self.delete_selected_free_shapes(graph);
            }
            let group = self.selected_group;
            if let Some(id) = group {
                self.push_history(graph);
                changed |= graph.remove_group(id);
            }
            let frame = self.selected_frame;
            if let Some(id) = frame {
                self.push_history(graph);
                changed |= graph.remove_frame(id);
            }
            changed |= self.delete_selected_edge(graph);
            // 节点最后删：它内部的 clear_selection 会清掉所有选中状态，正好收尾。
            changed |= self.delete_selected_nodes(graph);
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
                if let Some((index, FreeArrowPart::Bend)) =
                    self.hit_free_arrow_part(graph, world, 12.0 / self.zoom)
                {
                    self.push_history(graph);
                    if let Some(arrow) = graph.free_arrow_mut(index) {
                        arrow.bend_y = None;
                        arrow.bend_x = None;
                    }
                    self.select_only_free(crate::canvas::FreeTextTarget::Arrow, index);
                } else if let Some(id) = graph.group_at(world) {
                    self.push_history(graph);
                    graph.toggle_group(id);
                } else if let Some(id) = graph.hit_node(world) {
                    if let Some(node) = graph.node(id) {
                        if node.chart.is_some() {
                            // 图表节点：双击打开图表编辑弹窗，不进入行内文本编辑。
                            self.chart_edit_request = Some(id);
                        } else if node.map.is_some() {
                            // 地图节点：双击打开地图选择弹窗（更换地图），不进入行内文本编辑。
                            self.map_edit_request = Some(id);
                        } else if node.is_formula() {
                            // 公式节点：双击打开公式编辑弹窗，实时预览并更新节点。
                            self.formula_edit_request = Some(id);
                        } else if let Some(table) = &node.table {
                            // 表格：按点击点在节点内的比例算出单元格，浮层贴在该格左上角。
                            let rel = world - node.pos;
                            let cw = node.size.x / table.cols as f32;
                            let ch = node.size.y / table.rows as f32;
                            let col =
                                (rel.x / cw).floor().clamp(0.0, table.cols as f32 - 1.0) as usize;
                            let row =
                                (rel.y / ch).floor().clamp(0.0, table.rows as f32 - 1.0) as usize;
                            let cell_world = node.pos + vec2(cw * col as f32, ch * row as f32);
                            let cell_pos = self.world_to_screen(rect.min, cell_world);
                            let buffer = table.cell(row, col).to_string();
                            self.editing = Some(TextEditState {
                                id,
                                buffer,
                                pos: cell_pos,
                                cell: Some((row, col)),
                            });
                        } else {
                            // 图片节点：文字在底部，编辑浮层贴到底部区域。
                            let edit_pos = if node.image.is_some() {
                                vec2(node.pos.x, node.pos.y + node.size.y - 26.0)
                            } else {
                                node.pos
                            };
                            self.editing = Some(TextEditState {
                                id,
                                buffer: node.text.clone(),
                                pos: self.world_to_screen(rect.min, edit_pos),
                                cell: None,
                            });
                        }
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
                } else if let Some(index) = graph.hit_curve(world, 10.0 / self.zoom) {
                    // 双击曲线：编辑曲线上的文字。
                    let text = graph.curves()[index].text.clone();
                    let mid = self.world_to_screen(rect.min, graph.curves()[index].at(0.5));
                    self.select_only_free(crate::canvas::FreeTextTarget::Curve, index);
                    self.editing_free_text = Some(FreeTextEditState {
                        target: FreeTextTarget::Curve,
                        index,
                        buffer: text,
                        pos: mid,
                    });
                } else if let Some(index) = graph.hit_sketch(world, 10.0 / self.zoom) {
                    // 双击手绘线：编辑文字。
                    let text = graph.sketches()[index].text.clone();
                    let mid = self.world_to_screen(rect.min, graph.sketches()[index].midpoint());
                    self.select_only_free(crate::canvas::FreeTextTarget::Sketch, index);
                    self.editing_free_text = Some(FreeTextEditState {
                        target: FreeTextTarget::Sketch,
                        index,
                        buffer: text,
                        pos: mid,
                    });
                } else if let Some(index) = graph.hit_free_arrow(world, 10.0 / self.zoom) {
                    // 双击自由箭头：编辑文字。
                    let text = graph.free_arrows()[index].text.clone();
                    let mid = self.world_to_screen(rect.min, graph.free_arrows()[index].start);
                    self.select_only_free(crate::canvas::FreeTextTarget::Arrow, index);
                    self.editing_free_text = Some(FreeTextEditState {
                        target: FreeTextTarget::Arrow,
                        index,
                        buffer: text,
                        pos: mid,
                    });
                } else if let Some(index) = graph.hit_line(world, 10.0 / self.zoom) {
                    // 双击无箭头直线：编辑文字。
                    let text = graph.lines()[index].text.clone();
                    let mid = self.world_to_screen(rect.min, graph.lines()[index].midpoint());
                    self.select_only_free(crate::canvas::FreeTextTarget::Line, index);
                    self.editing_free_text = Some(FreeTextEditState {
                        target: FreeTextTarget::Line,
                        index,
                        buffer: text,
                        pos: mid,
                    });
                } else if let Some(index) = graph.hit_bezier(world, 10.0 / self.zoom) {
                    // 双击拱形贝塞尔：编辑文字。
                    let text = graph.beziers()[index].text.clone();
                    let mid = self.world_to_screen(rect.min, graph.beziers()[index].at(0.5));
                    self.select_only_free(crate::canvas::FreeTextTarget::Bezier, index);
                    self.editing_free_text = Some(FreeTextEditState {
                        target: FreeTextTarget::Bezier,
                        index,
                        buffer: text,
                        pos: mid,
                    });
                }
            }
        }

        if response.clicked() {
            self.context_menu = None;
            // 点击画布别处提交编辑（IME 已完成组合；Space 选词不会走这里，
            // 因为 TextEdit 会消费该按键）。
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
                        // 单击超链接节点：直接请求应用层用系统浏览器打开。
                        // 拖动节点仍然走 drag_started（不会触发 clicked），所以移动不受影响；
                        // 绘制类工具激活时不抢工具，避免选形状时误开网页。
                        let tool_mode = self.lasso_mode
                            || self.freehand_mode
                            || self.curve_mode
                            || self.line_draw_mode
                            || self.bezier_draw_mode
                            || self.shape_draw_mode;
                        if !shift && !tool_mode {
                            if let Some(url) = graph.node(id).and_then(|n| n.link.clone()) {
                                let url = crate::normalize_link_url(&url);
                                if !url.is_empty() {
                                    self.open_url_request = Some(url);
                                }
                            }
                        }
                    } else if let Some(edge) = hit_edge(graph, p, rect.min, &transform, 8.0) {
                        self.clear_selection();
                        self.selected_edge = Some(edge);
                    } else if let Some((index, _)) =
                        self.hit_free_arrow_part(graph, world, 10.0 / self.zoom)
                    {
                        self.clear_selection();
                        self.select_only_free(crate::canvas::FreeTextTarget::Arrow, index);
                    } else if let Some(index) = graph.hit_curve(world, 8.0 / self.zoom) {
                        // 单击平滑曲线：选中（drag_started 分支不处理单击，必须在这里命中）。
                        self.clear_selection();
                        self.select_only_free(crate::canvas::FreeTextTarget::Curve, index);
                    } else if let Some(index) = graph.hit_sketch(world, 8.0 / self.zoom) {
                        // 单击手绘草图：选中。
                        self.clear_selection();
                        self.select_only_free(crate::canvas::FreeTextTarget::Sketch, index);
                    } else if let Some(index) = graph.hit_line(world, 8.0 / self.zoom) {
                        // 单击无箭头直线：选中。
                        self.clear_selection();
                        self.select_only_free(crate::canvas::FreeTextTarget::Line, index);
                    } else if let Some(index) = graph.hit_bezier(world, 8.0 / self.zoom) {
                        // 单击拱形贝塞尔：选中。
                        self.clear_selection();
                        self.select_only_free(crate::canvas::FreeTextTarget::Bezier, index);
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
                let rotate_hit = self.hit_rotate_handle(graph, p);
                let connector_hit = self.hit_connector(graph, rect.min, p, CONNECTOR_HIT_RADIUS);
                let resize_hit =
                    self.hit_resize_handle(graph, rect.min, p, RESIZE_HANDLE_HIT_RADIUS);
                let free_hit = self.hit_free_arrow_part(graph, world, 10.0 / self.zoom);
                let on_code = graph.hit_node(world).is_some_and(|id| {
                    graph.node(id).is_some_and(|node| node.is_code_block) && editing_id != Some(id)
                });
                let on_link = graph
                    .hit_node(world)
                    .is_some_and(|id| graph.node(id).is_some_and(|node| node.link.is_some()));
                if rotate_hit.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                } else if connector_hit.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                } else if let Some((_, handle)) = resize_hit {
                    ui.ctx().set_cursor_icon(resize_cursor(handle));
                } else if let Some((_, part)) = free_hit {
                    let icon = match part {
                        FreeArrowPart::Start | FreeArrowPart::End => CursorIcon::ResizeHorizontal,
                        FreeArrowPart::Bend => CursorIcon::ResizeVertical,
                        FreeArrowPart::Move => CursorIcon::Move,
                    };
                    ui.ctx().set_cursor_icon(icon);
                } else if self.freehand_mode || self.curve_mode {
                    // 手绘 / 曲线连接线：画笔光标，提示可在画布任意处拖动。
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                } else if self.free_arrow_mode {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                } else if on_link {
                    // 超链接节点：手型光标提示可点击跳转。
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                } else if on_code {
                    ui.ctx().set_cursor_icon(CursorIcon::Move);
                } else if self.editing.is_some() {
                    // 代码框外不再保留文本输入光标。
                    ui.ctx().set_cursor_icon(CursorIcon::Default);
                }
            }
        }
        if self.link.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        match self.drag {
            Some(DragState::Rotate { .. }) => {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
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
        // 正在手绘中的轨迹：从 DragState::Sketch 取实时点，松手前就能看到线。
        let active = match &self.drag {
            Some(DragState::Sketch { points }) => Some(points.as_slice()),
            _ => None,
        };
        // 曲线连接线拖拽中的实时预览。
        let active_curve = match &self.drag {
            Some(DragState::CurveNew { start, current }) => {
                Some(ArchCurve::from_drag(*start, *current))
            }
            _ => None,
        };
        Self::draw_curves(&painter, graph, style, self, active_curve);
        // 线条/贝塞尔工具拖拽中的实时预览。
        let active_line = match &self.drag {
            Some(DragState::LineNew { start, current }) => Some((*start, *current)),
            _ => None,
        };
        let active_bezier = match &self.drag {
            Some(DragState::BezierNew { start, current }) => {
                Some(ArchBezier::from_drag(*start, *current))
            }
            _ => None,
        };
        Self::draw_lines(&painter, graph, style, self, active_line);
        Self::draw_beziers(&painter, graph, style, self, active_bezier);
        Self::draw_sketches(&painter, graph, style, self, active);
        // 套索轨迹预览：虚线路径 + 半透明填充。
        if let Some(DragState::Lasso { points }) = &self.drag {
            let screen: Vec<Pos2> = points
                .iter()
                .map(|p| self.world_to_screen(rect.min, *p))
                .collect();
            for pair in screen.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(1.5, style.selection));
            }
            if screen.len() >= 3 {
                painter.add(Shape::convex_polygon(
                    screen.clone(),
                    style.selection.gamma_multiply(0.08),
                    Stroke::NONE,
                ));
            }
        }
        Self::draw_free_arrows(&painter, graph, style, self);
        Self::draw_edges(&painter, graph, style, self, self.selected_edge.as_ref());
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let hovered_id = hover_pos.and_then(|p| graph.hit_node(self.screen_to_world(rect.min, p)));
        Self::draw_nodes(
            &painter,
            graph,
            style,
            self,
            self.editing.as_ref().map(|edit| edit.id),
            hovered_id,
            hover_pos,
            true,
            Some(&mut icon_cache.bpmn),
            Some(&mut icon_cache.dataviz),
        );
        Self::draw_link(&painter, graph, style, self);
        // 形状工具拖拽时的实时预览：按当前形状画对应的轮廓。
        if let Some(DragState::ShapeDraw { start, current }) = &self.drag {
            let a = self.world_to_screen(rect.min, *start);
            let b = self.world_to_screen(rect.min, *current);
            let preview = egui::Rect::from_two_pos(a, b);
            let stroke = egui::Stroke::new(1.5, style.selection);
            let radius = 4.0 * self.zoom.clamp(0.7, 1.3);
            if self.shape_draw_kind == crate::NodeShape::Ellipse {
                painter.add(Shape::ellipse_stroke(
                    preview.center(),
                    preview.size() * 0.5,
                    stroke,
                ));
            } else {
                painter.rect_stroke(preview, radius, stroke, egui::StrokeKind::Inside);
            }
        }
        // 拖拽预览由弹窗层的浮层统一绘制（跨侧栏/画布），画布内不再重复画 ghost。
        Self::draw_drop_ripples(&painter, now, self);
        Self::draw_marquee(&painter, style, self);
        if self.minimap_open {
            Self::draw_minimap(&painter, graph, style, self, rect, minimap_rect);
        }
        self.show_code_toolbar(ui, graph, icon_cache);
        self.show_copy_toast(ui, rect);
        self.show_text_editor(ui, graph, style);
        self.show_label_editor(ui, graph);
        self.show_free_text_editor(ui, graph);
        changed |= self.show_context_menu(ui, graph);
        let open_style_panel = self.open_style_panel_request;
        self.open_style_panel_request = false;
        let open_url = self.open_url_request.take();

        CanvasResponse {
            rect,
            response,
            changed,
            open_style_panel,
            open_url,
        }
    }
}
