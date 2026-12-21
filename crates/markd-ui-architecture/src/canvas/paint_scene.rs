use super::*;

impl ArchitectureCanvas {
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
        Self::draw_background(&painter, rect, style, &canvas);
        Self::draw_frames(&painter, graph, style, &canvas);
        Self::draw_groups(&painter, graph, style, &canvas);
        Self::draw_curves(&painter, graph, style, &canvas, None);
        Self::draw_lines(&painter, graph, style, &canvas, None);
        Self::draw_beziers(&painter, graph, style, &canvas, None);
        Self::draw_sketches(&painter, graph, style, &canvas, None);
        Self::draw_free_arrows(&painter, graph, style, &canvas);
        Self::draw_edges(&painter, graph, style, &canvas, None);
        Self::draw_nodes(
            &painter, graph, style, &canvas, None, None, None, false, None, None,
        );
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
    pub(crate) fn minimap_rect(rect: Rect) -> Rect {
        let size = vec2(184.0, 124.0);
        Rect::from_min_size(
            pos2(rect.right() - size.x - 12.0, rect.bottom() - size.y - 12.0),
            size,
        )
    }

    pub(crate) fn jump_to_minimap(
        &mut self,
        graph: &ArchitectureGraph,
        rect: Rect,
        minimap: Rect,
        p: Pos2,
    ) {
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

    pub(crate) fn draw_marquee(painter: &egui::Painter, style: &ArchitectureStyle, canvas: &Self) {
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

    pub(crate) fn draw_minimap(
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
}

impl NodeGhost {
    /// 把预览形状画到任意 painter 上；`alpha` 用于拖拽浮层的半透明。`zoom` 已体现在 rect 尺寸里。
    pub fn paint(&self, painter: &egui::Painter, rect: Rect, alpha: f32) {
        let fade = |c: Color32| {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * alpha) as u8)
        };
        let fill = fade(self.style.fill.unwrap_or(Color32::from_gray(240)));
        let stroke = Stroke::new(
            1.5,
            fade(self.style.stroke.unwrap_or(Color32::from_gray(80))),
        );
        if let Some(glyph) = self.glyph {
            crate::paint_glyph(painter, rect, glyph, stroke, fill);
            return;
        }
        match self.shape {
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
                let radius = self.style.corner_radius.unwrap_or(8.0);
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
}

impl ArchitectureCanvas {
    /// 落点涟漪：松手后在落点画两圈快速扩散并淡出的圆环。
    pub(crate) fn draw_drop_ripples(painter: &egui::Painter, now: f64, canvas: &Self) {
        for (pos, start) in &canvas.drop_ripples {
            let age = ((now - *start) / 0.55).clamp(0.0, 1.0) as f32;
            let ease = 1.0 - (1.0 - age).powi(3);
            let alpha = ((1.0 - age) * 190.0) as u8;
            let color = Color32::from_rgba_unmultiplied(37, 99, 235, alpha);
            for (delay, base) in [(0.0_f32, 10.0_f32), (0.18, 18.0)] {
                let t = ((age - delay) / (1.0 - delay)).clamp(0.0, 1.0);
                if t <= 0.0 || t >= 1.0 {
                    continue;
                }
                let radius = base + ease * 26.0;
                painter.circle_stroke(*pos, radius, Stroke::new(2.0, color));
            }
        }
    }

    pub(crate) fn draw_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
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

    pub(crate) fn draw_lock(painter: &egui::Painter, center: Pos2, scale: f32, stroke: Stroke) {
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

    pub(crate) fn draw_frames(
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

    pub(crate) fn draw_groups(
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

    pub(crate) fn draw_background(
        painter: &egui::Painter,
        rect: Rect,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        let pan = canvas.pan;
        let zoom = canvas.zoom;
        let bg = canvas.background_color.unwrap_or(style.background);
        let dark_bg = (bg.r() as u32 + bg.g() as u32 + bg.b() as u32) < 380;
        painter.rect_filled(rect, 0.0, bg);
        let grid_step = canvas.grid_step.max(2.0);
        if canvas.show_grid {
            match canvas.background {
                CanvasBackground::Blank => {}
                CanvasBackground::Dots => {
                    let step = (grid_step * zoom).max(12.0);
                    let dot = if dark_bg {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 70)
                    } else {
                        style.grid
                    };
                    let mut x = rect.left() + pan.x.rem_euclid(step);
                    while x <= rect.right() {
                        let mut y = rect.top() + pan.y.rem_euclid(step);
                        while y <= rect.bottom() {
                            painter.circle_filled(pos2(x, y), 1.0, dot);
                            y += step;
                        }
                        x += step;
                    }
                }
                CanvasBackground::Stripes => {
                    let step = (grid_step * 0.5 * zoom).max(10.0);
                    let base = if dark_bg {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 60)
                    } else {
                        style.grid
                    };
                    let stroke = Stroke::new(1.0, base);
                    let major = Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(
                            base.r(),
                            base.g(),
                            base.b(),
                            (base.a() as f32 * 1.6).min(255.0) as u8,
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
                    // 田字格：细线每格一条，每 4 格一条粗线；暗色底自动换成淡白线。
                    let step = (grid_step * zoom).max(8.0);
                    let (minor, major) = if dark_bg {
                        (
                            Stroke::new(0.7, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
                            Stroke::new(1.3, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
                        )
                    } else {
                        (
                            Stroke::new(0.7, Color32::from_rgb(0xF2, 0xF2, 0xF2)),
                            Stroke::new(1.3, Color32::from_rgb(0xE0, 0xE0, 0xE0)),
                        )
                    };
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
                    let step = (grid_step * zoom).max(20.0);
                    let tint = if dark_bg {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                    } else {
                        Color32::from_rgba_unmultiplied(
                            style.grid.r(),
                            style.grid.g(),
                            style.grid.b(),
                            22,
                        )
                    };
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
        Self::draw_page_guides(painter, rect, style, canvas);
        Self::draw_watermark(painter, rect, canvas);
    }

    /// 页面边框 + 页面外压暗 + 打印分隔线（按页面尺寸在世界坐标里循环铺开）。
    fn draw_page_guides(
        painter: &egui::Painter,
        rect: Rect,
        style: &ArchitectureStyle,
        canvas: &Self,
    ) {
        if canvas.zoom <= 0.0 || (!canvas.show_page_border && !canvas.show_print_breaks) {
            return;
        }
        let min = rect.min;
        let world_min = canvas.screen_to_world(min, rect.min);
        let world_max = canvas.screen_to_world(min, rect.max);
        let page_w = canvas.page_size.x.max(50.0);
        let page_h = canvas.page_size.y.max(50.0);
        if canvas.show_page_border {
            let p0 = canvas.world_to_screen(min, vec2(0.0, 0.0));
            let p1 = canvas.world_to_screen(min, vec2(page_w, page_h));
            let page = Rect::from_two_pos(p0, p1);
            let dark = (style.background.r() as u32
                + style.background.g() as u32
                + style.background.b() as u32)
                < 380;
            let dim = if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 70)
            } else {
                Color32::from_rgba_unmultiplied(15, 23, 42, 22)
            };
            // 页面外侧四块压暗，让画布尺寸一眼可见。
            let clip = rect.intersect(page);
            if clip.is_positive() {
                if page.top() > rect.top() {
                    painter.rect_filled(
                        Rect::from_min_max(rect.min, pos2(rect.right(), clip.top())),
                        0.0,
                        dim,
                    );
                }
                if page.bottom() < rect.bottom() {
                    painter.rect_filled(
                        Rect::from_min_max(pos2(rect.left(), clip.bottom()), rect.max),
                        0.0,
                        dim,
                    );
                }
                if page.left() > rect.left() {
                    painter.rect_filled(
                        Rect::from_min_max(
                            pos2(rect.left(), clip.top()),
                            pos2(clip.left(), clip.bottom()),
                        ),
                        0.0,
                        dim,
                    );
                }
                if page.right() < rect.right() {
                    painter.rect_filled(
                        Rect::from_min_max(
                            pos2(clip.right(), clip.top()),
                            pos2(rect.right(), clip.bottom()),
                        ),
                        0.0,
                        dim,
                    );
                }
            } else {
                painter.rect_filled(rect, 0.0, dim);
            }
            let border = Stroke::new(
                1.5,
                if dark {
                    style.selection.gamma_multiply(0.85)
                } else {
                    Color32::from_rgb(0x94, 0xA3, 0xB8)
                },
            );
            painter.rect_stroke(page, 0.0, border, StrokeKind::Middle);
        }
        if canvas.show_print_breaks {
            let dash = Stroke::new(1.0, Color32::from_rgb(0x9C, 0xB4, 0xD4));
            let k0 = (world_min.x / page_w).floor() as i64;
            let k1 = (world_max.x / page_w).ceil() as i64;
            for k in k0..=k1 {
                let x = canvas.world_to_screen(min, vec2(k as f32 * page_w, 0.0)).x;
                if x > rect.left() + 0.5 && x < rect.right() - 0.5 {
                    painter.extend(Shape::dashed_line(
                        &[pos2(x, rect.top()), pos2(x, rect.bottom())],
                        dash,
                        6.0,
                        4.0,
                    ));
                }
            }
            let r0 = (world_min.y / page_h).floor() as i64;
            let r1 = (world_max.y / page_h).ceil() as i64;
            for k in r0..=r1 {
                let y = canvas.world_to_screen(min, vec2(0.0, k as f32 * page_h)).y;
                if y > rect.top() + 0.5 && y < rect.bottom() - 0.5 {
                    painter.extend(Shape::dashed_line(
                        &[pos2(rect.left(), y), pos2(rect.right(), y)],
                        dash,
                        6.0,
                        4.0,
                    ));
                }
            }
        }
    }

    /// 斜向平铺的水印文字：低不透明度、随缩放变化，压在图形下方以免干扰阅读。
    fn draw_watermark(painter: &egui::Painter, rect: Rect, canvas: &Self) {
        let wm = &canvas.watermark;
        if !wm.enabled || wm.text.trim().is_empty() {
            return;
        }
        let font_px = (wm.size * canvas.zoom).clamp(10.0, 240.0);
        let color = wm.color.gamma_multiply(wm.opacity.clamp(0.02, 1.0));
        let galley = painter.layout_no_wrap(wm.text.clone(), FontId::proportional(font_px), color);
        let size = galley.size();
        let step_x = (size.x + font_px * 3.2).max(90.0);
        let step_y = (size.y + font_px * 2.4).max(60.0);
        let angle = wm.angle.clamp(-90.0, 90.0).to_radians();
        let mut y = rect.top() - step_y + canvas.pan.y.rem_euclid(step_y);
        while y < rect.bottom() + step_y {
            let mut x = rect.left() - step_x + canvas.pan.x.rem_euclid(step_x);
            while x < rect.right() + step_x {
                let pos = pos2(x - size.x * 0.5, y - size.y * 0.5);
                let mut shape = egui::epaint::TextShape::new(pos, galley.clone(), color);
                shape.angle = angle;
                painter.add(Shape::Text(shape));
                x += step_x;
            }
            y += step_y;
        }
    }

    pub(crate) fn draw_guides(painter: &egui::Painter, style: &ArchitectureStyle, canvas: &Self) {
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

    pub(crate) fn draw_link(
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
        // 末端箭头：与最终生成的边同款，让「拖动即连线」的反馈一目了然。
        let size = 9.0 * canvas.zoom.clamp(0.7, 1.4);
        painter.add(egui::Shape::convex_polygon(
            crate::arrow_points(end, points[1], size).to_vec(),
            style.selection,
            egui::Stroke::NONE,
        ));
    }
}
