use super::*;

impl ArchitectureCanvas {
    pub(crate) fn free_arrow_bend_handle(arrow: &crate::ArchFreeArrow) -> Vec2 {
        if arrow.bend_y.is_some() || arrow.bend_x.is_some() {
            let points = arrow.points();
            if points.len() >= 4 {
                return (points[2] + points[3]) * 0.5;
            }
        }
        (arrow.start + arrow.end) * 0.5
    }

    pub(crate) fn hit_free_arrow_part(
        &self,
        graph: &ArchitectureGraph,
        world: Vec2,
        tolerance: f32,
    ) -> Option<(usize, FreeArrowPart)> {
        for (index, arrow) in graph.free_arrows().iter().enumerate().rev() {
            if (arrow.start - world).length() <= tolerance {
                return Some((index, FreeArrowPart::Start));
            }
            if (arrow.end - world).length() <= tolerance {
                return Some((index, FreeArrowPart::End));
            }
            if (Self::free_arrow_bend_handle(arrow) - world).length() <= tolerance {
                return Some((index, FreeArrowPart::Bend));
            }
            if graph.hit_free_arrow(world, tolerance) == Some(index) {
                return Some((index, FreeArrowPart::Move));
            }
        }
        None
    }

    /// 平滑 S 形曲线：一拉即成，末端带箭头；选中时加粗。
    pub(crate) fn draw_curves(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        active: Option<crate::ArchCurve>,
    ) {
        let min = rect_min(canvas);
        let map = |p: Vec2| canvas.world_to_screen(min, p);
        let width = (2.4 * canvas.zoom).clamp(2.0, 3.6);
        let selected_width = (3.2 * canvas.zoom).clamp(2.6, 4.6);
        let draw = |curve: &crate::ArchCurve, w: f32| {
            let pts: Vec<Pos2> = curve.sample(32).iter().map(|p| map(*p)).collect();
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(w + 3.0, style.edge_halo));
                painter.line_segment([pair[0], pair[1]], Stroke::new(w, style.line));
            }
            // 末端箭头：方向取最后一段的切线。
            if pts.len() >= 2 {
                let tip = *pts.last().unwrap();
                let prev = pts[pts.len() - 2];
                let dir = (tip - prev).normalized();
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(tip, tip - dir * 30.0, 9.0 * canvas.zoom.clamp(0.8, 1.2))
                        .to_vec(),
                    style.line,
                    Stroke::NONE,
                ));
            }
        };
        for (i, curve) in graph.curves().iter().enumerate() {
            let selected = canvas.selected_curve == Some(i) || canvas.selected_curves.contains(&i);
            let w = if selected { selected_width } else { width };
            draw(curve, w);
            // 只有主选中项画控制点手柄；多选集合里的曲线只加粗高亮。
            if canvas.selected_curve == Some(i) {
                let blue = egui::Color32::from_rgb(0x2F, 0x8B, 0xF6);
                for (j, p) in [curve.p0, curve.p1, curve.p2, curve.p3].iter().enumerate() {
                    let pos = map(*p);
                    let r = 5.0 * canvas.zoom.clamp(0.8, 1.3);
                    if j == 0 || j == 3 {
                        // 端点：实心 + 白边
                        painter.circle_filled(pos, r, blue);
                        painter.circle_stroke(pos, r, Stroke::new(1.5, egui::Color32::WHITE));
                    } else {
                        // 控制点：白心 + 蓝边
                        painter.circle_filled(pos, r, egui::Color32::WHITE);
                        painter.circle_stroke(pos, r, Stroke::new(2.0, blue));
                    }
                }
                // 控制点连线（p0→p1, p2→p3）虚线提示。
                painter.line_segment(
                    [map(curve.p0), map(curve.p1)],
                    Stroke::new(1.0, blue.gamma_multiply(0.5)),
                );
                painter.line_segment(
                    [map(curve.p2), map(curve.p3)],
                    Stroke::new(1.0, blue.gamma_multiply(0.5)),
                );
            }
            // 曲线文字：绘制在曲线中点上方。
            if !curve.text.is_empty() {
                let mid = map(curve.at(0.5)) + vec2(0.0, -14.0 * canvas.zoom);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &curve.text,
                    egui::FontId::proportional(13.0 * canvas.zoom.clamp(0.7, 2.0)),
                    style.text,
                );
            }
        }
        if let Some(curve) = active {
            draw(&curve, width);
        }
    }

    /// 形状工具"线条工具"：无箭头直线，选中时两端显示蓝色圆点。
    pub(crate) fn draw_lines(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        active: Option<(Vec2, Vec2)>,
    ) {
        let min = rect_min(canvas);
        let map = |p: Vec2| canvas.world_to_screen(min, p);
        let width = (2.4 * canvas.zoom).clamp(2.0, 3.6);
        let selected_width = (3.2 * canvas.zoom).clamp(2.6, 4.6);
        let blue = egui::Color32::from_rgb(0x2F, 0x8B, 0xF6);
        let draw = |a: Vec2, b: Vec2, w: f32| {
            let (sa, sb) = (map(a), map(b));
            painter.line_segment([sa, sb], Stroke::new(w + 3.0, style.edge_halo));
            painter.line_segment([sa, sb], Stroke::new(w, style.line));
        };
        for (i, line) in graph.lines().iter().enumerate() {
            let primary = canvas.selected_line == Some(i);
            let multi = canvas.selected_lines.contains(&i);
            draw(
                line.start,
                line.end,
                if primary || multi {
                    selected_width
                } else {
                    width
                },
            );
            if primary {
                // 两端蓝色圆点（外白边 + 蓝心）。
                for p in [line.start, line.end] {
                    let sp = map(p);
                    let r = 5.5 * canvas.zoom.clamp(0.8, 1.3);
                    painter.circle_filled(sp, r, blue);
                    painter.circle_stroke(sp, r, Stroke::new(1.5, egui::Color32::WHITE));
                }
            }
            if !line.text.is_empty() {
                let mid = map(line.midpoint()) + vec2(0.0, -14.0 * canvas.zoom);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &line.text,
                    egui::FontId::proportional(13.0 * canvas.zoom.clamp(0.7, 2.0)),
                    style.text,
                );
            }
        }
        if let Some((a, b)) = active {
            draw(a, b, width);
        }
    }

    /// 形状工具"贝塞尔曲线工具"：单峰拱形曲线，末端带箭头；
    /// 选中显示两个菱形控制点（p1/p2）与两个圆形端点（p0/p3）。
    pub(crate) fn draw_beziers(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        active: Option<crate::ArchBezier>,
    ) {
        let min = rect_min(canvas);
        let map = |p: Vec2| canvas.world_to_screen(min, p);
        let width = (2.4 * canvas.zoom).clamp(2.0, 3.6);
        let selected_width = (3.2 * canvas.zoom).clamp(2.6, 4.6);
        let blue = egui::Color32::from_rgb(0x2F, 0x8B, 0xF6);
        let draw = |b: &crate::ArchBezier, w: f32| {
            let pts: Vec<Pos2> = b.sample(32).iter().map(|p| map(*p)).collect();
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(w + 3.0, style.edge_halo));
                painter.line_segment([pair[0], pair[1]], Stroke::new(w, style.line));
            }
            if pts.len() >= 2 {
                let tip = *pts.last().unwrap();
                let prev = pts[pts.len() - 2];
                let dir = (tip - prev).normalized();
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(tip, tip - dir * 30.0, 9.0 * canvas.zoom.clamp(0.8, 1.2))
                        .to_vec(),
                    style.line,
                    Stroke::NONE,
                ));
            }
        };
        for (i, b) in graph.beziers().iter().enumerate() {
            let primary = canvas.selected_bezier == Some(i);
            let multi = canvas.selected_beziers.contains(&i);
            draw(
                b,
                if primary || multi {
                    selected_width
                } else {
                    width
                },
            );
            if primary {
                // 控制点连线（虚线提示）。
                painter.line_segment(
                    [map(b.p0), map(b.p1)],
                    Stroke::new(1.0, blue.gamma_multiply(0.5)),
                );
                painter.line_segment(
                    [map(b.p2), map(b.p3)],
                    Stroke::new(1.0, blue.gamma_multiply(0.5)),
                );
                // p1/p2 菱形控制点。
                for p in [b.p1, b.p2] {
                    let c = map(p);
                    let d = 5.5 * canvas.zoom.clamp(0.8, 1.3);
                    painter.add(Shape::convex_polygon(
                        vec![
                            pos2(c.x, c.y - d),
                            pos2(c.x + d, c.y),
                            pos2(c.x, c.y + d),
                            pos2(c.x - d, c.y),
                        ],
                        blue,
                        Stroke::NONE,
                    ));
                }
                // p0/p3 圆形端点。
                for p in [b.p0, b.p3] {
                    let sp = map(p);
                    let r = 5.5 * canvas.zoom.clamp(0.8, 1.3);
                    painter.circle_filled(sp, r, blue);
                    painter.circle_stroke(sp, r, Stroke::new(1.5, egui::Color32::WHITE));
                }
            }
            if !b.text.is_empty() {
                let mid = map(b.at(0.5)) + vec2(0.0, -14.0 * canvas.zoom);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &b.text,
                    egui::FontId::proportional(13.0 * canvas.zoom.clamp(0.7, 2.0)),
                    style.text,
                );
            }
        }
        if let Some(b) = active {
            draw(&b, width);
        }
    }

    /// 手绘自由连接线：按记录的轨迹逐段绘制，不做任何吸附或方向纠正。
    pub(crate) fn draw_sketches(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
        active: Option<&[Vec2]>,
    ) {
        let min = rect_min(canvas);
        let map = |p: Vec2| canvas.world_to_screen(min, p);
        let width = (2.4 * canvas.zoom).clamp(2.0, 3.6);
        let selected_width = (3.2 * canvas.zoom).clamp(2.6, 4.6);
        let draw = |points: &[Vec2], w: f32| {
            let mapped: Vec<Pos2> = points.iter().map(|p| map(*p)).collect();
            for pair in mapped.windows(2) {
                painter.line_segment([pair[0], pair[1]], Stroke::new(w + 3.0, style.edge_halo));
                painter.line_segment([pair[0], pair[1]], Stroke::new(w, style.line));
            }
        };
        for (i, sketch) in graph.sketches().iter().enumerate() {
            let selected =
                canvas.selected_sketch == Some(i) || canvas.selected_sketches.contains(&i);
            let w = if selected { selected_width } else { width };
            draw(&sketch.points, w);
            if canvas.selected_sketch == Some(i) {
                // 只有主选中项画控制点；多选只加粗。
                let blue = egui::Color32::from_rgb(0x2F, 0x8B, 0xF6);
                let picks = [
                    0usize,
                    sketch.points.len() / 2,
                    sketch.points.len().saturating_sub(1),
                ];
                for pi in picks {
                    if let Some(p) = sketch.points.get(pi) {
                        let pos = map(*p);
                        painter.circle_filled(pos, 5.0 * canvas.zoom.clamp(0.8, 1.3), blue);
                        painter.circle_stroke(
                            pos,
                            5.0 * canvas.zoom.clamp(0.8, 1.3),
                            Stroke::new(1.5, egui::Color32::WHITE),
                        );
                    }
                }
            }
            if !sketch.text.is_empty() {
                let mid = map(sketch.midpoint()) + vec2(0.0, -14.0 * canvas.zoom);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &sketch.text,
                    egui::FontId::proportional(13.0 * canvas.zoom.clamp(0.7, 2.0)),
                    style.text,
                );
            }
        }
        if let Some(points) = active {
            draw(points, width);
        }
    }

    pub(crate) fn draw_free_arrows(
        painter: &egui::Painter,
        graph: &ArchitectureGraph,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        let min = rect_min(canvas);
        let map = |p: Vec2| canvas.world_to_screen(min, p);
        for (index, arrow) in graph.free_arrows().iter().enumerate() {
            let points: Vec<Pos2> = arrow.points().iter().map(|p| map(*p)).collect();
            let selected = canvas.selected_free_arrow == Some(index)
                || canvas.selected_free_arrows.contains(&index);
            // 线体始终用深色（style.line），选中也只是略粗；蓝色只留给控制点本身。
            let width = if selected {
                3.0
            } else {
                (2.4 * canvas.zoom).clamp(2.0, 3.6)
            };
            let halo = Stroke::new(width + 3.0, style.edge_halo);
            let main = Stroke::new(width, style.line);
            for pair in points.windows(2) {
                painter.line_segment([pair[0], pair[1]], halo);
                painter.line_segment([pair[0], pair[1]], main);
            }
            if points.len() >= 2 {
                let tip = *points.last().unwrap();
                let prev = points[points.len() - 2];
                let dir = (tip - prev).normalized();
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(tip, tip - dir * 30.0, 9.0 * canvas.zoom.clamp(0.8, 1.2))
                        .to_vec(),
                    style.line,
                    Stroke::NONE,
                ));
            }
            // 箭头文字：绘制在箭头中点上方。
            if !arrow.text.is_empty() {
                let mid_world = arrow.points();
                let mid = if mid_world.len() >= 2 {
                    map((mid_world[0] + mid_world[mid_world.len() - 1]) * 0.5)
                } else {
                    map(arrow.start)
                } + vec2(0.0, -14.0 * canvas.zoom);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &arrow.text,
                    egui::FontId::proportional(13.0 * canvas.zoom.clamp(0.7, 2.0)),
                    style.text,
                );
            }
            if canvas.selected_free_arrow != Some(index) {
                // 多选只加粗，不画手柄；只有主选中项显示手柄。
                continue;
            }
            // 选中态手柄：起点=红圈+红实心方块，终点=蓝色双圈(外圈+空心内圈)。
            if let Some(&start) = points.first() {
                let red = Color32::from_rgb(239, 68, 68);
                painter.circle_stroke(start, 5.0, Stroke::new(1.5, red));
                let sq = Rect::from_center_size(start, vec2(5.0, 5.0));
                painter.rect_filled(sq, 0.0, red);
            }
            if let Some(&end) = points.last() {
                let blue = style.selection;
                painter.circle_stroke(end, 6.0, Stroke::new(1.5, blue));
                painter.circle_stroke(end, 3.0, Stroke::new(1.5, blue));
            }
            // 中间控制点：空心菱形（白底 + 蓝描边）。
            let bend = map(Self::free_arrow_bend_handle(arrow));
            let d = 5.0;
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(bend.x, bend.y - d),
                    pos2(bend.x + d, bend.y),
                    pos2(bend.x, bend.y + d),
                    pos2(bend.x - d, bend.y),
                ],
                Color32::WHITE,
                Stroke::new(1.5, style.selection),
            ));
            if (arrow.bend_y.is_some() || arrow.bend_x.is_some()) && points.len() >= 5 {
                for pos in [points[1], points[2], points[3], points[4]] {
                    let rect = Rect::from_center_size(pos, vec2(6.0, 6.0));
                    painter.rect_filled(rect, 0.0, Color32::WHITE);
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(1.5, style.selection),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        if let Some(DragState::FreeArrowNew { start, current }) = &canvas.drag {
            let a = map(*start);
            let b = map(*current);
            let stroke = Stroke::new(2.6, style.selection);
            painter.line_segment([a, b], stroke);
            let dir = (b - a).normalized();
            painter.add(Shape::convex_polygon(
                crate::arrow_points(b, b - dir * 30.0, 9.0).to_vec(),
                style.selection,
                Stroke::NONE,
            ));
        }
    }

    pub(crate) fn draw_edges(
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
            // 选中边的中部折叠手柄：拖动可把边折成直角折线。
            // 有拐点时手柄就是第一个拐点（上方圆点已画），这里只处理无拐点情形。
            if is_selected
                && edge.waypoints.is_empty()
                && let Some(handle) = crate::edge_fold_handle(graph, edge)
            {
                let p = canvas.world_to_screen(min, handle.to_vec2());
                let r = 6.0 * canvas.zoom.clamp(0.7, 1.3);
                let diamond = [
                    pos2(p.x, p.y - r),
                    pos2(p.x + r, p.y),
                    pos2(p.x, p.y + r),
                    pos2(p.x - r, p.y),
                ];
                painter.add(Shape::convex_polygon(
                    diamond.to_vec(),
                    style.anchor_fill,
                    Stroke::new(1.5, style.selection),
                ));
            }
        }
    }
}
