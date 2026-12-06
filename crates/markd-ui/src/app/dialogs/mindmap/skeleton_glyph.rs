use super::*;

/// 骨架画廊卡片：白底 + 迷你骨架示意，选中时描边用主题强调色。
pub(crate) fn paint_mind_skeleton_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    selected: bool,
    theme: &Theme,
) {
    painter.rect_filled(rect, 9.0, egui::Color32::WHITE);
    painter.rect_stroke(
        rect,
        9.0,
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                theme.accent
            } else {
                egui::Color32::from_rgb(0xE4, 0xE8, 0xEF)
            },
        ),
        egui::StrokeKind::Inside,
    );
    let area = rect.shrink2(egui::vec2(10.0, 9.0));
    paint_mind_skeleton_glyph(painter, area, skeleton, dir, theme);
}

/// 骨架缩略图本身（不含卡片底色和文字），下拉预览与画廊卡片共用。
pub(crate) fn paint_mind_skeleton_glyph(
    painter: &egui::Painter,
    area: egui::Rect,
    skeleton: MindSkeleton,
    dir: MindDir,
    theme: &Theme,
) {
    let c = area.center();
    // 缩略图统一走灰阶：白底卡片上层次更稳定，也不受主题撞色影响。
    let toned = Theme {
        accent: egui::Color32::from_rgb(0x8D, 0x9A, 0xAD),
        dim: egui::Color32::from_rgb(0xB9, 0xC4, 0xD3),
        ..theme.clone()
    };
    let theme = &toned;
    let ink = egui::Stroke::new(1.3, theme.dim);
    let node = |p: egui::Pos2, w: f32, h: f32, fill: egui::Color32| {
        painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(w, h)), 2.5, fill);
    };
    // 空心节点：圆角组织结构图用白底 + 细描边，和参考缩略图一致。
    let outline = |p: egui::Pos2, w: f32, h: f32| {
        let r = egui::Rect::from_center_size(p, egui::vec2(w, h));
        painter.rect_filled(r, 2.5, egui::Color32::WHITE);
        painter.rect_stroke(
            r,
            2.5,
            egui::Stroke::new(1.0, theme.dim),
            egui::StrokeKind::Inside,
        );
    };
    // 圆角折线：竖直 → 圆角 → 水平 → 圆角 → 竖直。
    let rounded_elbow = |from: egui::Pos2, to: egui::Pos2, r: f32| {
        let mid = (from.y + to.y) / 2.0;
        let dir = (to.x - from.x).signum();
        painter.line_segment([from, egui::pos2(from.x, mid - r)], ink);
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [
                egui::pos2(from.x, mid - r),
                egui::pos2(from.x, mid),
                egui::pos2(from.x + dir * r, mid),
            ],
            false,
            egui::Color32::TRANSPARENT,
            ink,
        ));
        painter.line_segment(
            [egui::pos2(from.x + dir * r, mid), egui::pos2(to.x - dir * r, mid)],
            ink,
        );
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [
                egui::pos2(to.x - dir * r, mid),
                egui::pos2(to.x, mid),
                egui::pos2(to.x, mid + r),
            ],
            false,
            egui::Color32::TRANSPARENT,
            ink,
        ));
        painter.line_segment([egui::pos2(to.x, mid + r), to], ink);
    };
    match skeleton {
        MindSkeleton::Basic(kind) => {
            // 基础思维导图：9 种迷你示意图，尽量贴近参考图的连线与节点形态。
            let curve = |from: egui::Pos2, to: egui::Pos2| {
                let mid = (from.x + to.x) * 0.5;
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [
                        from,
                        egui::pos2(mid, from.y),
                        egui::pos2(mid, to.y),
                        to,
                    ],
                    false,
                    egui::Color32::TRANSPARENT,
                    ink,
                ));
            };
            let rule = |p: egui::Pos2, w: f32| {
                painter.line_segment(
                    [
                        egui::pos2(p.x - w * 0.5, p.y),
                        egui::pos2(p.x + w * 0.5, p.y),
                    ],
                    egui::Stroke::new(2.0, theme.accent),
                );
            };
            let squiggle = || {
                let x = area.right() - 11.0;
                let y = area.top() + 8.0;
                for dy in [0.0_f32, 4.5] {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        [
                            egui::pos2(x - 8.0, y + dy),
                            egui::pos2(x - 3.0, y + dy - 4.0),
                            egui::pos2(x, y + dy + 3.0),
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        egui::Stroke::new(1.1, theme.accent),
                    ));
                }
            };
            match kind {
                BasicStyle::Card => {
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let p = egui::pos2(c.x + sx * 31.0, c.y + dy);
                            curve(
                                egui::pos2(c.x + sx * 12.0, c.y),
                                egui::pos2(p.x - sx * 8.0, p.y),
                            );
                            node(p, 16.0, 6.0, theme.dim);
                        }
                    }
                }
                BasicStyle::BranchCurve => {
                    outline(c, 25.0, 11.0);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let from = egui::pos2(c.x + sx * 12.0, c.y);
                            let p = egui::pos2(c.x + sx * 33.0, c.y + dy);
                            let mid = (from.x + p.x) * 0.5;
                            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                                [
                                    from,
                                    egui::pos2(mid, from.y),
                                    egui::pos2(mid, p.y),
                                    p,
                                ],
                                false,
                                egui::Color32::TRANSPARENT,
                                egui::Stroke::new(2.2, theme.dim),
                            ));
                            rule(p, 13.0);
                        }
                    }
                }
                BasicStyle::SharpBranch => {
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let from = egui::pos2(c.x + sx * 12.0, c.y);
                            let p = egui::pos2(c.x + sx * 33.0, c.y + dy);
                            let mid = (from.x + p.x) * 0.5;
                            painter.line_segment([from, egui::pos2(mid, from.y)], ink);
                            painter.line_segment(
                                [egui::pos2(mid, from.y), egui::pos2(mid, p.y)],
                                ink,
                            );
                            painter.line_segment([egui::pos2(mid, p.y), p], ink);
                            rule(p, 13.0);
                        }
                    }
                }
                BasicStyle::SlantBranch => {
                    node(c, 24.0, 10.0, theme.accent);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-11.0_f32, 0.0, 11.0] {
                            let from = egui::pos2(c.x + sx * 12.0, c.y);
                            let p = egui::pos2(c.x + sx * 33.0, c.y + dy);
                            let knee = egui::pos2(
                                from.x + sx * (p.y - c.y).abs(),
                                p.y,
                            );
                            painter.line_segment([from, knee], ink);
                            painter.line_segment([knee, p], ink);
                            rule(p, 13.0);
                        }
                    }
                }
                BasicStyle::SketchCard => {
                    outline(c, 25.0, 10.0);
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 10.0] {
                            let p = egui::pos2(c.x + sx * 31.0, c.y + dy);
                            curve(
                                egui::pos2(c.x + sx * 12.0, c.y),
                                egui::pos2(p.x - sx * 7.0, p.y),
                            );
                            outline(p, 15.0, 6.0);
                        }
                    }
                    squiggle();
                }
                BasicStyle::EllipseFan => {
                    let pts: Vec<egui::Pos2> = (0..32)
                        .map(|k| {
                            let a = std::f32::consts::TAU * k as f32 / 32.0;
                            egui::pos2(c.x + 14.0 * a.cos(), c.y + 8.0 * a.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::convex_polygon(
                        pts,
                        theme.accent,
                        egui::Stroke::NONE,
                    ));
                    for sx in [-1.0_f32, 1.0] {
                        for dy in [-10.0_f32, 0.0, 10.0] {
                            let p = egui::pos2(c.x + sx * 32.0, c.y + dy);
                            painter.line_segment([c, p], ink);
                            painter.rect_filled(
                                egui::Rect::from_center_size(p, egui::vec2(16.0, 7.0)),
                                3.5,
                                theme.dim,
                            );
                        }
                    }
                    squiggle();
                }
                BasicStyle::CardRight => {
                    let root = egui::pos2(area.left() + 12.0, c.y);
                    node(root, 18.0, 9.0, theme.accent);
                    let mid = egui::pos2(area.left() + area.width() * 0.44, c.y);
                    curve(
                        egui::pos2(root.x + 9.0, root.y),
                        egui::pos2(mid.x - 12.0, mid.y),
                    );
                    node(mid, 22.0, 9.0, theme.accent);
                    let spine = egui::pos2(mid.x + 16.0, c.y);
                    painter.line_segment([egui::pos2(mid.x + 11.0, c.y), spine], ink);
                    painter.line_segment(
                        [egui::pos2(spine.x, c.y - 10.0), egui::pos2(spine.x, c.y + 10.0)],
                        ink,
                    );
                    for dy in [-10.0_f32, 10.0] {
                        let p = egui::pos2(area.right() - 10.0, c.y + dy);
                        painter.line_segment([egui::pos2(spine.x, p.y), egui::pos2(p.x - 7.0, p.y)], ink);
                        node(p, 14.0, 5.0, theme.dim);
                    }
                }
                BasicStyle::CurveRight => {
                    let root = egui::pos2(area.left() + 12.0, c.y);
                    node(root, 18.0, 9.0, theme.accent);
                    for dy in [-10.0_f32, 10.0] {
                        let p = egui::pos2(area.right() - 17.0, c.y + dy);
                        curve(egui::pos2(root.x + 9.0, root.y), egui::pos2(p.x - 10.0, p.y));
                        rule(p, 22.0);
                    }
                }
                BasicStyle::HollowRight => {
                    let root = egui::pos2(area.left() + 14.0, c.y);
                    let rr = egui::Rect::from_center_size(root, egui::vec2(24.0, 11.0));
                    painter.rect_filled(rr, 5.5, egui::Color32::WHITE);
                    painter.rect_stroke(
                        rr,
                        5.5,
                        egui::Stroke::new(1.1, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    for dy in [-10.0_f32, 10.0] {
                        let p = egui::pos2(area.right() - 17.0, c.y + dy);
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [
                                egui::pos2(root.x + 12.0, root.y),
                                egui::pos2(root.x + 26.0, root.y),
                                egui::pos2(p.x - 24.0, p.y),
                                egui::pos2(p.x - 10.0, p.y),
                            ],
                            false,
                            egui::Color32::TRANSPARENT,
                            ink,
                        ));
                        rule(p, 22.0);
                    }
                }
            }
        }
        MindSkeleton::ArcFan => {
            // 中心 + 每侧三个方框，中心到方框画弧线；同一水平线上自然成直线。
            let both = dir == MindDir::Both;
            let left = dir == MindDir::Left;
            let root = if both {
                c
            } else {
                egui::pos2(
                    if left {
                        area.right() - 12.0
                    } else {
                        area.left() + 12.0
                    },
                    c.y,
                )
            };
            node(root, 22.0, 8.0, theme.accent);
            let sides: &[f32] = if both { &[-1.0, 1.0] } else { &[if left { -1.0 } else { 1.0 }] };
            for &sx in sides {
                for dy in [-12.0, 0.0, 12.0] {
                    let p = egui::pos2(root.x + sx * 32.0, c.y + dy);
                    let start = egui::pos2(root.x + sx * 11.0, c.y);
                    let end = egui::pos2(p.x - sx * 8.0, p.y);
                    let mid = (start.x + end.x) / 2.0;
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        [
                            start,
                            egui::pos2(mid, start.y),
                            egui::pos2(mid, end.y),
                            end,
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        ink,
                    ));
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::Logic | MindSkeleton::LogicLine | MindSkeleton::CenterMap
            if dir == MindDir::Both || skeleton == MindSkeleton::CenterMap =>
        {
            node(c, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                for sx in [-1.0, 1.0] {
                    let p = egui::pos2(c.x + sx * 29.0, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::Logic
        | MindSkeleton::LogicLine
        | MindSkeleton::CenterMap
        | MindSkeleton::OrgRight
        | MindSkeleton::OrgLeft => {
            let left = dir == MindDir::Left || skeleton == MindSkeleton::OrgLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::OrgDown => {
            // 经典三层：根在顶部，两个分支各带两个子节点。
            let root = egui::pos2(c.x, area.top() + 7.0);
            node(root, 26.0, 8.0, theme.accent);
            let row1 = egui::pos2(c.x, area.top() + 19.0);
            painter.line_segment([egui::pos2(root.x, root.y + 4.0), row1], ink);
            for dx in [-22.0_f32, 22.0] {
                let child = egui::pos2(c.x + dx, area.top() + 26.0);
                painter.line_segment([row1, egui::pos2(child.x, row1.y)], ink);
                painter.line_segment(
                    [egui::pos2(child.x, row1.y), egui::pos2(child.x, child.y - 3.0)],
                    ink,
                );
                node(child, 18.0, 6.0, theme.dim);
                let row2 = egui::pos2(child.x, area.top() + 39.0);
                painter.line_segment([egui::pos2(child.x, child.y + 3.0), row2], ink);
                for gdx in [-8.0_f32, 8.0] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    painter.line_segment([row2, egui::pos2(g.x, row2.y)], ink);
                    painter.line_segment([egui::pos2(g.x, row2.y), egui::pos2(g.x, g.y - 2.0)], ink);
                    node(g, 12.0, 4.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgUp => {
            let root = egui::pos2(c.x, area.bottom() - 6.0);
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(c.x + dx, area.top() + 6.0);
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::OrgRound => {
            // 与经典同构，节点改为空心描边，连线走圆角。
            let root = egui::pos2(c.x, area.top() + 7.0);
            outline(root, 26.0, 8.0);
            for dx in [-22.0_f32, 22.0] {
                let child = egui::pos2(c.x + dx, area.top() + 26.0);
                rounded_elbow(
                    egui::pos2(root.x, root.y + 4.0),
                    egui::pos2(child.x, child.y - 3.0),
                    4.0,
                );
                outline(child, 18.0, 6.0);
                for gdx in [-8.0_f32, 8.0] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    rounded_elbow(
                        egui::pos2(child.x, child.y + 3.0),
                        egui::pos2(g.x, g.y - 2.0),
                        3.0,
                    );
                    outline(g, 12.0, 4.0);
                }
            }
        }
        MindSkeleton::OrgDouble => {
            // 两个深色顶框并排，各自向下挂两个子框。
            for top_x in [c.x - 20.0_f32, c.x + 20.0] {
                let top = egui::pos2(top_x, area.top() + 8.0);
                node(top, 20.0, 10.0, theme.accent);
                painter.line_segment([egui::pos2(top.x, top.y + 5.0), egui::pos2(top.x, c.y)], ink);
                for dx in [-12.0_f32, 12.0] {
                    let p = egui::pos2(top.x + dx, area.bottom() - 6.0);
                    painter.line_segment([egui::pos2(top.x, c.y), egui::pos2(p.x, c.y)], ink);
                    painter.line_segment([egui::pos2(p.x, c.y), p], ink);
                    node(p, 14.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgGroup => {
            // 分组：三个分支各自带两个子节点，和经典两分支区分开。
            let root = egui::pos2(c.x, area.top() + 6.0);
            node(root, 22.0, 8.0, theme.accent);
            let mid1 = root.y + 12.0;
            for dx in [-28.0_f32, 0.0, 28.0] {
                let child = egui::pos2(c.x + dx, root.y + 19.0);
                painter.line_segment(
                    [egui::pos2(root.x, root.y + 4.0), egui::pos2(root.x, mid1)],
                    ink,
                );
                painter.line_segment([egui::pos2(root.x, mid1), egui::pos2(child.x, mid1)], ink);
                painter.line_segment(
                    [egui::pos2(child.x, mid1), egui::pos2(child.x, child.y - 3.0)],
                    ink,
                );
                node(child, 16.0, 6.0, theme.dim);
                let mid2 = child.y + 11.0;
                for gdx in [-6.5_f32, 6.5] {
                    let g = egui::pos2(child.x + gdx, area.bottom() - 4.0);
                    painter.line_segment(
                        [egui::pos2(child.x, child.y + 3.0), egui::pos2(child.x, mid2)],
                        ink,
                    );
                    painter.line_segment([egui::pos2(child.x, mid2), egui::pos2(g.x, mid2)], ink);
                    painter.line_segment([egui::pos2(g.x, mid2), egui::pos2(g.x, g.y - 2.0)], ink);
                    node(g, 10.0, 4.0, theme.dim);
                }
            }
        }
        MindSkeleton::OrgAlign => {
            // 左对齐列表：根在顶部左侧，子节点沿一条竖脊向下排列。
            let root = egui::pos2(area.left() + 18.0, area.top() + 7.0);
            node(root, 26.0, 8.0, theme.accent);
            let spine_x = root.x;
            painter.line_segment(
                [egui::pos2(spine_x, root.y + 4.0), egui::pos2(spine_x, area.bottom() - 6.0)],
                ink,
            );
            for k in 0..3 {
                let row_y = area.top() + 20.0 + k as f32 * 13.0;
                let p = egui::pos2(spine_x + 32.0, row_y);
                painter.line_segment([egui::pos2(spine_x, row_y), egui::pos2(p.x - 12.0, row_y)], ink);
                node(p, 24.0, 5.0, theme.dim);
            }
        }
        MindSkeleton::TreeDown | MindSkeleton::TreeUp | MindSkeleton::TreeTableDown => {
            let up = skeleton == MindSkeleton::TreeUp;
            let root = egui::pos2(
                c.x,
                if up {
                    area.bottom() - 6.0
                } else {
                    area.top() + 6.0
                },
            );
            node(root, 22.0, 8.0, theme.accent);
            for dx in [-18.0, 18.0] {
                let p = egui::pos2(
                    c.x + dx,
                    if up {
                        area.top() + 6.0
                    } else {
                        area.bottom() - 6.0
                    },
                );
                let mid = (root.y + p.y) / 2.0;
                painter.line_segment([root, egui::pos2(root.x, mid)], ink);
                painter.line_segment([egui::pos2(root.x, mid), egui::pos2(p.x, mid)], ink);
                painter.line_segment([egui::pos2(p.x, mid), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeBoth => {
            node(c, 22.0, 8.0, theme.accent);
            for dx in [-26.0, 26.0] {
                for dy in [-10.0, 10.0] {
                    let p = egui::pos2(c.x + dx, c.y + dy);
                    painter.line_segment([c, p], ink);
                    node(p, 16.0, 6.0, theme.dim);
                }
            }
        }
        MindSkeleton::TreeFan => {
            let root = egui::pos2(area.left() + 12.0, c.y);
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-12.0, 0.0, 12.0] {
                let p = egui::pos2(area.right() - 12.0, c.y + dy);
                painter.line_segment([root, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::TreeRight | MindSkeleton::TreeLeft | MindSkeleton::TreeTableRight => {
            let left = skeleton == MindSkeleton::TreeLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            for dy in [-10.0, 10.0] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    c.y + dy,
                );
                let mid = (root.x + p.x) / 2.0;
                painter.line_segment([root, egui::pos2(mid, root.y)], ink);
                painter.line_segment([egui::pos2(mid, root.y), egui::pos2(mid, p.y)], ink);
                painter.line_segment([egui::pos2(mid, p.y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::FishboneRight
        | MindSkeleton::FishboneLeft
        | MindSkeleton::FishboneRib
        | MindSkeleton::FishboneFish
        | MindSkeleton::FishboneFishRib
        | MindSkeleton::FishboneSketch => {
            let left = skeleton == MindSkeleton::FishboneLeft;
            let fish = skeleton.fishbone_fish();
            let rib = skeleton.fishbone_rib();
            let sketch = skeleton.fishbone_sketch();
            let root = egui::pos2(
                if left {
                    area.right() - 14.0
                } else {
                    area.left() + 14.0
                },
                c.y,
            );
            let head_x = if left {
                area.left() + 14.0
            } else {
                area.right() - 14.0
            };
            let spine_end = egui::pos2(head_x, c.y);
            if fish {
                // 鱼头 / 鱼尾：缩略图里用实心轮廓表示。
                painter.circle_filled(root, 11.0, theme.accent);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(root.x + if left { 6.0 } else { -6.0 }, root.y - 11.0),
                        egui::pos2(root.x + if left { 18.0 } else { -18.0 }, root.y),
                        egui::pos2(root.x + if left { 6.0 } else { -6.0 }, root.y + 11.0),
                    ],
                    theme.accent,
                    egui::Stroke::NONE,
                ));
                let tail_dir = if left { -1.0 } else { 1.0 };
                // 鱼尾上下两片三角，中间留出 V 形缺口。
                for sign in [-1.0_f32, 1.0] {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(spine_end.x + tail_dir * 2.0, c.y),
                            egui::pos2(
                                spine_end.x + tail_dir * 2.0,
                                c.y + sign * 11.0,
                            ),
                            egui::pos2(
                                spine_end.x + tail_dir * 15.0,
                                c.y + sign * 15.0,
                            ),
                            egui::pos2(
                                spine_end.x + tail_dir * 8.0,
                                c.y + sign * 4.0,
                            ),
                        ],
                        theme.accent,
                        egui::Stroke::NONE,
                    ));
                }
            } else {
                node(root, 20.0, 8.0, theme.accent);
            }
            painter.line_segment([root, spine_end], ink);
            // 三根主刺：上、下、上，末端挂子节点。
            let bones = [
                (0.36, -1.0, rib),
                (0.58, 1.0, false),
                (0.78, -1.0, rib),
            ];
            for (t, side, extra) in bones {
                let anchor = egui::pos2(
                    root.x + (spine_end.x - root.x) * t,
                    c.y,
                );
                let tip = egui::pos2(anchor.x, c.y + side * 13.0);
                painter.line_segment([anchor, tip], ink);
                node(tip, 15.0, 5.0, theme.dim);
                if extra {
                    for k in 0..2 {
                        let y = c.y + side * (5.0 + k as f32 * 4.0);
                        painter.line_segment(
                            [
                                egui::pos2(anchor.x, y),
                                egui::pos2(anchor.x + if left { -9.0 } else { 9.0 }, y),
                            ],
                            egui::Stroke::new(0.9, theme.dim),
                        );
                    }
                }
            }
            if sketch {
                // 右上角两笔手绘弧线。
                let x = area.right() - 14.0;
                let y = area.top() + 8.0;
                for dy in [0.0, 5.0] {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        [
                            egui::pos2(x - 8.0, y + dy),
                            egui::pos2(x - 3.0, y + dy - 4.0),
                            egui::pos2(x, y + dy + 3.0),
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        egui::Stroke::new(1.2, theme.accent),
                    ));
                }
            }
        }
        MindSkeleton::TimelineDown
        | MindSkeleton::TimelineUp
        | MindSkeleton::TimelineRight
        | MindSkeleton::TimelineLeft
        | MindSkeleton::TimelineCenter => {
            let circle = skeleton.timeline_circle();
            let hollow = skeleton.timeline_outline();
            let text = skeleton.timeline_text();
            let y = c.y;
            let x0 = area.left() + 16.0;
            let x1 = area.left() + area.width() * 0.46;
            let x2 = area.left() + area.width() * 0.74;
            painter.line_segment(
                [egui::pos2(x0, y), egui::pos2(area.right() - 10.0, y)],
                ink,
            );
            // 根节点：极简样式画短横条 + 下划线，其余画卡片 / 空心框。
            if text {
                painter.line_segment(
                    [egui::pos2(x0 - 8.0, y - 2.0), egui::pos2(x0 + 8.0, y - 2.0)],
                    egui::Stroke::new(2.6, theme.accent),
                );
                painter.line_segment(
                    [egui::pos2(x0 - 8.0, y + 5.0), egui::pos2(x0 + 2.0, y + 5.0)],
                    egui::Stroke::new(1.4, theme.dim),
                );
            } else if hollow {
                outline(egui::pos2(x0, y), 20.0, 10.0);
            } else {
                node(egui::pos2(x0, y), 20.0, 10.0, theme.accent);
            }
            // 两个一级节点，子树上下交替。
            for (idx, &x) in [x1, x2].iter().enumerate() {
                let up = idx % 2 == 0;
                let side = if up { -1.0 } else { 1.0 };
                let by = y + side * 11.0;
                if text {
                    painter.line_segment(
                        [egui::pos2(x - 6.0, y - 2.0), egui::pos2(x + 6.0, y - 2.0)],
                        egui::Stroke::new(2.2, theme.accent),
                    );
                    painter.line_segment([egui::pos2(x, y), egui::pos2(x, by)], ink);
                    painter.line_segment(
                        [egui::pos2(x, by), egui::pos2(x + 26.0, by)],
                        ink,
                    );
                    for k in 0..2 {
                        let ly = by + side * (k as f32 * 5.0);
                        painter.line_segment(
                            [egui::pos2(x + 14.0, ly), egui::pos2(x + 26.0, ly)],
                            egui::Stroke::new(1.4, theme.dim),
                        );
                    }
                } else {
                    if circle {
                        painter.circle_filled(egui::pos2(x, y), 5.5, theme.accent);
                    } else if hollow {
                        painter.circle_filled(egui::pos2(x, y), 5.0, egui::Color32::WHITE);
                        painter.circle_stroke(
                            egui::pos2(x, y),
                            5.0,
                            egui::Stroke::new(1.0, theme.dim),
                        );
                    } else {
                        node(egui::pos2(x, y), 14.0, 7.0, theme.dim);
                    }
                    painter.line_segment([egui::pos2(x, y), egui::pos2(x, by)], ink);
                    painter.line_segment(
                        [egui::pos2(x, by), egui::pos2(x + 26.0, by)],
                        ink,
                    );
                    for k in 0..2 {
                        let py = by + side * (k as f32 * 7.0);
                        if hollow {
                            outline(egui::pos2(x + 19.0, py), 13.0, 5.0);
                        } else {
                            node(egui::pos2(x + 19.0, py), 13.0, 5.0, theme.dim);
                        }
                    }
                }
            }
            if skeleton.timeline_sketch() {
                // 右上角两笔手绘弧线。
                let sx = area.right() - 12.0;
                let sy = area.top() + 7.0;
                for dy in [0.0_f32, 5.0] {
                    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
                        [
                            egui::pos2(sx - 9.0, sy + dy),
                            egui::pos2(sx - 4.0, sy + dy - 5.0),
                            egui::pos2(sx, sy + dy + 3.0),
                        ],
                        false,
                        egui::Color32::TRANSPARENT,
                        egui::Stroke::new(1.2, theme.accent),
                    ));
                }
            }
        }
        MindSkeleton::Radial | MindSkeleton::Network | MindSkeleton::Star => {
            node(c, 20.0, 8.0, theme.accent);
            let n = if skeleton == MindSkeleton::Star { 4 } else { 6 };
            let radius = if skeleton == MindSkeleton::Network {
                28.0
            } else {
                26.0
            };
            for k in 0..n {
                let a = std::f32::consts::TAU * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                let p = egui::pos2(c.x + a.cos() * radius, c.y + a.sin() * radius);
                painter.line_segment([c, p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
        MindSkeleton::BracketRight | MindSkeleton::BracketLeft => {
            let left = skeleton == MindSkeleton::BracketLeft;
            let root = egui::pos2(
                if left {
                    area.right() - 12.0
                } else {
                    area.left() + 12.0
                },
                c.y,
            );
            node(root, 22.0, 8.0, theme.accent);
            let spine_x = c.x + if left { -8.0 } else { 8.0 };
            painter.line_segment([root, egui::pos2(spine_x, root.y)], ink);
            let top = c.y - 12.0;
            let bottom = c.y + 12.0;
            painter.line_segment([egui::pos2(spine_x, top), egui::pos2(spine_x, bottom)], ink);
            for y in [top, bottom] {
                let p = egui::pos2(
                    if left {
                        area.left() + 12.0
                    } else {
                        area.right() - 12.0
                    },
                    y,
                );
                painter.line_segment([egui::pos2(spine_x, y), p], ink);
                node(p, 16.0, 6.0, theme.dim);
            }
        }
    }
}

