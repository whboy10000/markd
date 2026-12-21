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
        use crate::{JumpLogic, JumpStyle};

        let min = rect_min(canvas);
        let mut drawn: Vec<EdgeDraw> = Vec::new();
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
            let points = flatten_route(&route);
            if points.len() < 2 {
                continue;
            }
            let mut cum = Vec::with_capacity(points.len());
            let mut walked = 0.0_f32;
            cum.push(0.0);
            for w in points.windows(2) {
                walked += w[0].distance(w[1]);
                cum.push(walked);
            }
            if walked < 1.0 {
                continue;
            }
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
            drawn.push(EdgeDraw {
                edge,
                route,
                points,
                cum,
                total: walked,
                color,
                width,
                selected: is_selected,
            });
        }

        let logic = graph.jump_logic();
        let jump_style = graph.jump_style();
        let zoom = canvas.zoom.clamp(0.6, 1.6);
        let mut marks: Vec<Vec<JumpMark>> = vec![Vec::new(); drawn.len()];
        if logic != JumpLogic::None || jump_style == JumpStyle::Dot {
            for i in 0..drawn.len() {
                for j in (i + 1)..drawn.len() {
                    let events = edge_crossings(&drawn[i], &drawn[j], 22.0);
                    for ev in events {
                        let hi = ev.dir_i.x.abs() >= ev.dir_i.y.abs();
                        let hj = ev.dir_j.x.abs() >= ev.dir_j.y.abs();
                        let jumper = match logic {
                            JumpLogic::None => None,
                            JumpLogic::Earlier => Some(i),
                            JumpLogic::Later => Some(j),
                            JumpLogic::Horizontal => {
                                if hi && !hj {
                                    Some(i)
                                } else if hj && !hi {
                                    Some(j)
                                } else {
                                    None
                                }
                            }
                            JumpLogic::Vertical => {
                                if !hi && hj {
                                    Some(i)
                                } else if !hj && hi {
                                    Some(j)
                                } else {
                                    None
                                }
                            }
                        };
                        let Some(jumper) = jumper else { continue };
                        let mark_i = JumpMark {
                            dist: ev.dist_i,
                            pos: ev.pos,
                            dir: ev.dir_i,
                            kind: JumpMarkKind::Gap,
                        };
                        let mark_j = JumpMark {
                            dist: ev.dist_j,
                            pos: ev.pos,
                            dir: ev.dir_j,
                            kind: JumpMarkKind::Gap,
                        };
                        match jump_style {
                            JumpStyle::Arc => {
                                let mut m = if jumper == i { mark_i } else { mark_j };
                                m.kind = JumpMarkKind::Arc;
                                marks[jumper].push(m);
                            }
                            JumpStyle::Gap => {
                                let mut m = if jumper == i { mark_i } else { mark_j };
                                m.kind = JumpMarkKind::Gap;
                                marks[jumper].push(m);
                            }
                            JumpStyle::Square => {
                                let mut m = if jumper == i { mark_i } else { mark_j };
                                m.kind = JumpMarkKind::Square;
                                marks[jumper].push(m);
                            }
                            JumpStyle::TwoSide => {
                                let mut a = mark_i;
                                a.kind = JumpMarkKind::SmallGap;
                                let mut b = mark_j;
                                b.kind = JumpMarkKind::SmallGap;
                                marks[i].push(a);
                                marks[j].push(b);
                            }
                            JumpStyle::ThreeSide => {
                                let mut a = mark_i;
                                a.kind = JumpMarkKind::SmallGap;
                                let mut b = mark_j;
                                b.kind = JumpMarkKind::SmallGap;
                                marks[i].push(a);
                                marks[j].push(b);
                                let ring_pos = ev.pos;
                                marks[jumper].push(JumpMark {
                                    dist: if jumper == i { ev.dist_i } else { ev.dist_j },
                                    pos: ring_pos,
                                    dir: if jumper == i { ev.dir_i } else { ev.dir_j },
                                    kind: JumpMarkKind::Ring,
                                });
                            }
                            JumpStyle::Dot => {
                                marks[jumper].push(JumpMark {
                                    dist: if jumper == i { ev.dist_i } else { ev.dist_j },
                                    pos: ev.pos,
                                    dir: if jumper == i { ev.dir_i } else { ev.dir_j },
                                    kind: JumpMarkKind::Dot,
                                });
                            }
                        }
                    }
                }
            }
        }
        for list in &mut marks {
            list.sort_by(|a, b| {
                a.dist
                    .partial_cmp(&b.dist)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        // 先画不被切断的线，再画带跳线的线：这样被跨过的线已经画好，
        // 跳线留下的间隙才能露出下面的线而不是被后画的线盖住。
        let mut order: Vec<usize> = (0..drawn.len()).collect();
        order.sort_by_key(|&i| marks[i].iter().any(|m| m.kind.breaks_line()));
        for i in order {
            let d = &drawn[i];
            let halo = Stroke::new(d.width + 4.0, style.edge_halo);
            let main = Stroke::new(d.width, d.color);
            draw_edge_path(
                painter,
                &d.points,
                &d.cum,
                d.total,
                &marks[i],
                zoom,
                halo,
                main,
                style.edge_halo,
            );

            // 箭头：从切向反推一个虚拟前驱点，复用已有的三角形绘制。
            let (start_p, end_p) = match &d.route {
                EdgeRoute::Bezier(pts) => (pts[0], pts[2]),
                EdgeRoute::Polyline(pts) => (*pts.first().unwrap(), *pts.last().unwrap()),
            };
            let (start_dir, end_dir) = route_tangents(&d.route);
            let arrow_len = 30.0_f32;
            let size = 9.0 * canvas.zoom.clamp(0.7, 1.4);
            if matches!(d.edge.arrow, ArrowEnd::End | ArrowEnd::Both) {
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(end_p, end_p - end_dir * arrow_len, size).to_vec(),
                    d.color,
                    Stroke::NONE,
                ));
            }
            if matches!(d.edge.arrow, ArrowEnd::Start | ArrowEnd::Both) {
                painter.add(Shape::convex_polygon(
                    crate::arrow_points(start_p, start_p + start_dir * arrow_len, size).to_vec(),
                    d.color,
                    Stroke::NONE,
                ));
            }

            // 连线标签：放在中点，带一个与画布同色的小底衬。
            if !d.edge.label.trim().is_empty() {
                let mid = route_midpoint(&d.route);
                let font = FontId::proportional((12.0 * canvas.zoom).clamp(10.0, 18.0));
                let galley = painter.layout(d.edge.label.clone(), font, style.text, f32::INFINITY);
                let chip = Align2::CENTER_CENTER.anchor_size(mid, galley.size() + vec2(12.0, 6.0));
                painter.rect_filled(chip, 5.0, style.edge_halo);
                painter.rect_stroke(chip, 5.0, Stroke::new(1.0, style.grid), StrokeKind::Inside);
                painter.galley(chip.min + vec2(6.0, 3.0), galley, style.text);
            }

            // 拐点手柄：始终可见，选中时用高亮色。
            for w in &d.edge.waypoints {
                let p = canvas.world_to_screen(min, *w);
                let r = 4.5 * canvas.zoom.clamp(0.7, 1.3);
                painter.circle_filled(p, r, style.anchor_fill);
                painter.circle_stroke(p, r, Stroke::new(1.5, d.color));
            }
            // 选中边的中部折叠手柄：拖动可把边折成直角折线。
            // 有拐点时手柄就是第一个拐点（上方圆点已画），这里只处理无拐点情形。
            if d.selected
                && d.edge.waypoints.is_empty()
                && let Some(handle) = crate::edge_fold_handle(graph, d.edge)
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

/// 一条连线在屏幕坐标下的绘制数据（跳线计算需要完整路径）。
struct EdgeDraw<'a> {
    edge: &'a ArchEdge,
    route: EdgeRoute,
    points: Vec<Pos2>,
    cum: Vec<f32>,
    total: f32,
    color: Color32,
    width: f32,
    selected: bool,
}

#[derive(Clone, Copy)]
enum JumpMarkKind {
    Arc,
    Gap,
    Square,
    SmallGap,
    Ring,
    Dot,
}

impl JumpMarkKind {
    fn breaks_line(self) -> bool {
        !matches!(self, JumpMarkKind::Ring | JumpMarkKind::Dot)
    }

    fn half_span(self, zoom: f32) -> f32 {
        match self {
            JumpMarkKind::Arc => 7.5 * zoom,
            JumpMarkKind::Gap => 6.0 * zoom,
            JumpMarkKind::Square => 8.0 * zoom,
            JumpMarkKind::SmallGap => 4.5 * zoom,
            JumpMarkKind::Ring | JumpMarkKind::Dot => 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct JumpMark {
    dist: f32,
    pos: Pos2,
    dir: Vec2,
    kind: JumpMarkKind,
}

struct EdgeCrossing {
    dist_i: f32,
    dist_j: f32,
    pos: Pos2,
    dir_i: Vec2,
    dir_j: Vec2,
}

fn flatten_route(route: &EdgeRoute) -> Vec<Pos2> {
    match route {
        EdgeRoute::Bezier(pts) => {
            let [p0, p1, p2] = *pts;
            let steps = 24;
            (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let a = (1.0 - t) * (1.0 - t);
                    let b = 2.0 * (1.0 - t) * t;
                    let c = t * t;
                    pos2(
                        a * p0.x + b * p1.x + c * p2.x,
                        a * p0.y + b * p1.y + c * p2.y,
                    )
                })
                .collect()
        }
        EdgeRoute::Polyline(pts) => pts.clone(),
    }
}

fn point_at_distance(points: &[Pos2], cum: &[f32], dist: f32) -> (Pos2, Vec2) {
    let total = cum.last().copied().unwrap_or(0.0);
    let dist = dist.clamp(0.0, total);
    let seg = cum
        .partition_point(|d| *d < dist)
        .saturating_sub(1)
        .min(points.len().saturating_sub(2));
    let a = points[seg];
    let b = points[seg + 1];
    let seg_len = (cum[seg + 1] - cum[seg]).max(1e-6);
    let t = ((dist - cum[seg]) / seg_len).clamp(0.0, 1.0);
    let dir = (b - a).normalized();
    (a.lerp(b, t), dir)
}

fn slice_points(points: &[Pos2], cum: &[f32], start: f32, end: f32) -> Vec<Pos2> {
    if end - start < 0.5 {
        return Vec::new();
    }
    let (p0, _) = point_at_distance(points, cum, start);
    let (p1, _) = point_at_distance(points, cum, end);
    let mut out = vec![p0];
    for (i, d) in cum.iter().enumerate() {
        if *d > start + 0.5 && *d < end - 0.5 {
            out.push(points[i]);
        }
    }
    out.push(p1);
    out
}

fn seg_intersection(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Option<(f32, f32)> {
    let r = b - a;
    let s = d - c;
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() < 1e-4 {
        return None;
    }
    let qp = c - a;
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    // 端点（同一节点的锚点、箭头处）由调用方按路径边距过滤；
    // 内部折点恰好落在交叉点上也应被识别出来。
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
        return None;
    }
    Some((t, u))
}

fn edge_crossings(i: &EdgeDraw, j: &EdgeDraw, margin: f32) -> Vec<EdgeCrossing> {
    let mut out = Vec::new();
    for (si, wi) in i.points.windows(2).enumerate() {
        let a = wi[0];
        let b = wi[1];
        let len_i = i.cum[si + 1] - i.cum[si];
        if len_i < 0.5 {
            continue;
        }
        for (sj, wj) in j.points.windows(2).enumerate() {
            let c = wj[0];
            let d = wj[1];
            let len_j = j.cum[sj + 1] - j.cum[sj];
            if len_j < 0.5 {
                continue;
            }
            let Some((t, u)) = seg_intersection(a, b, c, d) else {
                continue;
            };
            let dist_i = i.cum[si] + t * len_i;
            let dist_j = j.cum[sj] + u * len_j;
            if dist_i < margin
                || dist_i > i.total - margin
                || dist_j < margin
                || dist_j > j.total - margin
            {
                continue;
            }
            let dir_i = (b - a).normalized();
            let dir_j = (d - c).normalized();
            let pos = a.lerp(b, t);
            if out.iter().any(|e: &EdgeCrossing| {
                e.pos.distance(pos) < 2.0 && (e.dist_i - dist_i).abs() < 2.0
            }) {
                continue;
            }
            out.push(EdgeCrossing {
                dist_i,
                dist_j,
                pos,
                dir_i,
                dir_j,
            });
        }
    }
    out
}

fn subtract_interval(intervals: &mut Vec<(f32, f32)>, a: f32, b: f32) {
    let mut next = Vec::with_capacity(intervals.len() + 1);
    for (s, e) in intervals.iter().copied() {
        if b <= s || a >= e {
            next.push((s, e));
        } else {
            if a > s {
                next.push((s, a));
            }
            if b < e {
                next.push((b, e));
            }
        }
    }
    *intervals = next;
}

fn draw_polyline(painter: &egui::Painter, pts: &[Pos2], halo: Stroke, main: Stroke) {
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], halo);
        painter.line_segment([w[0], w[1]], main);
    }
}

fn draw_edge_path(
    painter: &egui::Painter,
    points: &[Pos2],
    cum: &[f32],
    total: f32,
    marks: &[JumpMark],
    zoom: f32,
    halo: Stroke,
    main: Stroke,
    halo_color: Color32,
) {
    let mut intervals = vec![(0.0, total)];
    for m in marks {
        let span = m.kind.half_span(zoom);
        if span > 0.0 {
            subtract_interval(&mut intervals, m.dist - span, m.dist + span);
        }
    }
    for (a, b) in intervals {
        let slice = slice_points(points, cum, a, b);
        if slice.len() >= 2 {
            draw_polyline(painter, &slice, halo, main);
        }
    }
    // 交叉点装饰：弧线 / 方形 / 两面或三面的圆环 / 黑点。
    for m in marks {
        let dir = if m.dir.length_sq() > 1e-6 {
            m.dir.normalized()
        } else {
            vec2(1.0, 0.0)
        };
        // 屏幕坐标 y 向下，向上拱起用 (dir.y, -dir.x)。
        let normal = vec2(dir.y, -dir.x);
        match m.kind {
            JumpMarkKind::Arc => {
                let r = m.kind.half_span(zoom);
                let (p0, _) = point_at_distance(points, cum, m.dist - r);
                let (p2, _) = point_at_distance(points, cum, m.dist + r);
                let control = m.pos + normal * (r * 2.2);
                let quad = [p0, control, p2];
                painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                    quad,
                    false,
                    Color32::TRANSPARENT,
                    halo,
                ));
                painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                    quad,
                    false,
                    Color32::TRANSPARENT,
                    main,
                ));
            }
            JumpMarkKind::Square => {
                let r = m.kind.half_span(zoom);
                let (p0, _) = point_at_distance(points, cum, m.dist - r);
                let (p2, _) = point_at_distance(points, cum, m.dist + r);
                let off = normal * r;
                let path = [p0, p0 + off, p2 + off, p2];
                draw_polyline(painter, &path, halo, main);
            }
            JumpMarkKind::Ring => {
                let r = 3.2 * zoom;
                painter.circle_stroke(m.pos, r, halo);
                painter.circle_stroke(m.pos, r, main);
            }
            JumpMarkKind::Dot => {
                let r = 3.4 * zoom;
                painter.circle_filled(m.pos, r + 1.5, halo_color);
                painter.circle_filled(m.pos, r, main.color);
            }
            JumpMarkKind::Gap | JumpMarkKind::SmallGap => {}
        }
    }
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    fn draw_data<'a>(edge: &'a ArchEdge, pts: Vec<Pos2>) -> EdgeDraw<'a> {
        let mut cum = vec![0.0];
        let mut walked = 0.0;
        for w in pts.windows(2) {
            walked += w[0].distance(w[1]);
            cum.push(walked);
        }
        EdgeDraw {
            edge,
            route: EdgeRoute::Polyline(pts.clone()),
            points: pts,
            cum,
            total: walked,
            color: Color32::BLACK,
            width: 2.0,
            selected: false,
        }
    }

    #[test]
    fn perpendicular_polylines_produce_one_crossing() {
        let mut graph = ArchitectureGraph::new();
        let a = graph.add_node(vec2(0.0, 0.0), "A", crate::NodeShape::Rounded);
        let b = graph.add_node(vec2(200.0, 0.0), "B", crate::NodeShape::Rounded);
        graph.connect(a, b);
        let edge = &graph.edges()[0];
        let horizontal = draw_data(
            edge,
            vec![pos2(0.0, 100.0), pos2(100.0, 100.0), pos2(200.0, 100.0)],
        );
        let vertical = draw_data(
            edge,
            vec![pos2(100.0, 0.0), pos2(100.0, 100.0), pos2(100.0, 200.0)],
        );
        let events = edge_crossings(&horizontal, &vertical, 20.0);
        assert_eq!(events.len(), 1, "十字交叉应只识别出一个交点");
        assert!((events[0].pos.x - 100.0).abs() < 0.01);
        assert!((events[0].pos.y - 100.0).abs() < 0.01);
        assert!(events[0].dir_i.x.abs() > events[0].dir_i.y.abs());
        assert!(events[0].dir_j.y.abs() > events[0].dir_j.x.abs());
        assert!((events[0].dist_i - 100.0).abs() < 0.01);
        assert!((events[0].dist_j - 100.0).abs() < 0.01);
    }

    #[test]
    fn shared_endpoint_and_parallel_lines_are_not_crossings() {
        let mut graph = ArchitectureGraph::new();
        let a = graph.add_node(vec2(0.0, 0.0), "A", crate::NodeShape::Rounded);
        let b = graph.add_node(vec2(100.0, 0.0), "B", crate::NodeShape::Rounded);
        graph.connect(a, b);
        let edge = &graph.edges()[0];
        // 同一节点出发的两条线在起点相接，不算交叉。
        let e1 = draw_data(edge, vec![pos2(50.0, 50.0), pos2(150.0, 50.0)]);
        let e2 = draw_data(edge, vec![pos2(50.0, 50.0), pos2(50.0, 150.0)]);
        assert!(edge_crossings(&e1, &e2, 20.0).is_empty());
        // 平行线没有交点。
        let e3 = draw_data(edge, vec![pos2(0.0, 60.0), pos2(200.0, 60.0)]);
        let e4 = draw_data(edge, vec![pos2(0.0, 80.0), pos2(200.0, 80.0)]);
        assert!(edge_crossings(&e3, &e4, 20.0).is_empty());
    }

    #[test]
    fn subtract_interval_splits_line_around_crossing() {
        let mut intervals = vec![(0.0, 100.0)];
        subtract_interval(&mut intervals, 40.0, 60.0);
        assert_eq!(intervals, vec![(0.0, 40.0), (60.0, 100.0)]);
        subtract_interval(&mut intervals, 70.0, 90.0);
        assert_eq!(intervals, vec![(0.0, 40.0), (60.0, 70.0), (90.0, 100.0)]);
    }

    fn crossing_graph() -> ArchitectureGraph {
        let mut graph = ArchitectureGraph::new();
        let a = graph.add_node(vec2(0.0, 0.0), "A", crate::NodeShape::Rounded);
        let b = graph.add_node(vec2(320.0, 0.0), "B", crate::NodeShape::Rounded);
        let c = graph.add_node(vec2(160.0, -180.0), "C", crate::NodeShape::Rounded);
        let d = graph.add_node(vec2(160.0, 180.0), "D", crate::NodeShape::Rounded);
        for id in [a, b, c, d] {
            if let Some(n) = graph.node_mut(id) {
                n.size = vec2(60.0, 40.0);
            }
        }
        graph.connect(a, b);
        graph.connect(c, d);
        graph
    }

    fn edge_shape_count(logic: crate::JumpLogic, style: crate::JumpStyle) -> usize {
        let mut graph = crossing_graph();
        graph.set_jump_logic(logic);
        graph.set_jump_style(style);
        let style = ArchitectureStyle::default();
        let canvas = ArchitectureCanvas::default();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ArchitectureCanvas::draw_edges(ui.painter(), &graph, &style, &canvas, None);
        });
        let count = output.shapes.len();
        output.textures_delta.clear();
        count
    }

    #[test]
    fn crossing_edges_render_jump_decorations_for_every_style() {
        use crate::{JumpLogic, JumpStyle};
        let none = edge_shape_count(JumpLogic::None, JumpStyle::Gap);
        let arc = edge_shape_count(JumpLogic::Earlier, JumpStyle::Arc);
        let gap = edge_shape_count(JumpLogic::Earlier, JumpStyle::Gap);
        let square = edge_shape_count(JumpLogic::Earlier, JumpStyle::Square);
        let two = edge_shape_count(JumpLogic::Earlier, JumpStyle::TwoSide);
        let three = edge_shape_count(JumpLogic::Earlier, JumpStyle::ThreeSide);
        let dot = edge_shape_count(JumpLogic::Earlier, JumpStyle::Dot);
        assert!(arc > none, "弧线跳线应比普通交叉多出弧线图元");
        assert!(gap >= none, "间隙跳线应正常渲染");
        assert!(square > none, "正方形跳线应多出绕行折线");
        assert!(dot > none, "黑点样式应在交点多画一个圆点");
        let _ = gap;
        assert_ne!(three, two, "三面比两面多一个交点圆环");
        // 水平/垂直逻辑都必须能正常跑完渲染。
        let _ = edge_shape_count(JumpLogic::Horizontal, JumpStyle::Arc);
        let _ = edge_shape_count(JumpLogic::Vertical, JumpStyle::Gap);
        let _ = edge_shape_count(JumpLogic::Later, JumpStyle::Square);
    }

    #[test]
    fn jump_mark_spans_scale_with_zoom() {
        assert!(JumpMarkKind::Arc.half_span(1.0) > JumpMarkKind::Gap.half_span(1.0));
        assert_eq!(JumpMarkKind::Dot.half_span(1.0), 0.0);
        assert!(JumpMarkKind::Gap.breaks_line());
        assert!(!JumpMarkKind::Dot.breaks_line());
    }
}
