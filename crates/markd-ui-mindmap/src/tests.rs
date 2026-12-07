use super::*;
use crate::prelude::*;

#[test]
fn fishbone_layout_stays_compact() {
    let code = "中心主题\n    主刺一\n        子节点\n        子节点\n    主刺二\n        子节点\n        子节点\n    主刺三\n        子节点\n        子节点\n    主刺四\n        子节点\n        子节点\n    主刺五\n        子节点\n        子节点\n    主刺六\n        子节点\n        子节点";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle {
        skeleton: MindSkeleton::FishboneRight,
        ..Default::default()
    };
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let max_x = layout
            .nodes
            .iter()
            .map(|n| n.center.x.abs() + n.size.x / 2.0)
            .fold(0.0_f32, f32::max);
        let max_y = layout
            .nodes
            .iter()
            .map(|n| n.center.y.abs() + n.size.y / 2.0)
            .fold(0.0_f32, f32::max);
        assert!(max_x < 640.0, "鱼骨图默认横向太长：{max_x}");
        assert!(max_y < 560.0, "鱼骨图默认纵向太高：{max_y}");
    });
}

#[test]
fn fishbone_variants_alternate_bones_along_spine() {
    let code = "中心\n    采集\n        网页剪藏\n        用户访谈\n    输出\n        文章\n    复盘\n        数据";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for skeleton in [
        MindSkeleton::FishboneRight,
        MindSkeleton::FishboneLeft,
        MindSkeleton::FishboneRib,
        MindSkeleton::FishboneFish,
        MindSkeleton::FishboneFishRib,
        MindSkeleton::FishboneSketch,
    ] {
        let style = MindStyle {
            skeleton,
            ..Default::default()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            let root = layout.nodes[0].center;
            let bones: Vec<Pos2> = layout
                .metas
                .iter()
                .enumerate()
                .filter(|(_, n)| n.depth == 1)
                .map(|(i, _)| layout.nodes[i].center)
                .collect();
            assert_eq!(bones.len(), 3);
            assert!(bones[0].y < root.y, "{skeleton:?} 第一根主刺应在上方");
            assert!(bones[1].y > root.y, "{skeleton:?} 第二根主刺应在下方");
            assert!(bones[2].y < root.y, "{skeleton:?} 第三根主刺应在上方");
            if skeleton.fixed_left() {
                assert!(bones[0].x > bones[1].x && bones[1].x > bones[2].x);
                assert!(bones[0].x < root.x);
            } else {
                assert!(bones[0].x < bones[1].x && bones[1].x < bones[2].x);
                assert!(bones[0].x > root.x);
            }
        });
    }
}

#[test]
fn timeline_variants_share_axis_and_alternate_branches() {
    let code = "中心\n    采集\n        网页剪藏\n        用户访谈\n    输出\n        文章\n    复盘\n        数据";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for skeleton in [
        MindSkeleton::TimelineRight,
        MindSkeleton::TimelineCenter,
        MindSkeleton::TimelineDown,
        MindSkeleton::TimelineUp,
        MindSkeleton::TimelineLeft,
    ] {
        let style = MindStyle {
            skeleton,
            ..Default::default()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            let root = layout.nodes[0].center;
            let bones: Vec<Pos2> = layout
                .metas
                .iter()
                .enumerate()
                .filter(|(_, n)| n.depth == 1)
                .map(|(i, _)| layout.nodes[i].center)
                .collect();
            assert_eq!(bones.len(), 3);
            for b in &bones {
                assert!(
                    (b.y - root.y).abs() < 0.5,
                    "{skeleton:?} 一级主题应落在轴线上"
                );
            }
            assert!(bones[0].x < bones[1].x && bones[1].x < bones[2].x);
            let child_of = |parent_idx: usize| -> Pos2 {
                let child = layout
                    .metas
                    .iter()
                    .enumerate()
                    .find(|(_, n)| n.parent == Some(parent_idx))
                    .map(|(i, _)| layout.nodes[i].center)
                    .expect("一级主题应有子节点");
                child
            };
            let first = layout
                .metas
                .iter()
                .enumerate()
                .find(|(_, n)| n.depth == 1)
                .map(|(i, _)| i)
                .unwrap();
            assert!(
                child_of(first).y < root.y,
                "{skeleton:?} 第一个分支应在轴线上方"
            );
            let second = layout
                .metas
                .iter()
                .enumerate()
                .filter(|(_, n)| n.depth == 1)
                .map(|(i, _)| i)
                .nth(1)
                .unwrap();
            assert!(
                child_of(second).y > root.y,
                "{skeleton:?} 第二个分支应在轴线下方"
            );
        });
    }
}

#[test]
fn numbering_formats() {
    assert_eq!(MindNumbering::Arabic.format(3), "3");
    assert_eq!(MindNumbering::Roman.format(4), "IV");
    assert_eq!(MindNumbering::Roman.format(9), "IX");
    assert_eq!(MindNumbering::LowerAlpha.format(2), "b");
    assert_eq!(MindNumbering::UpperAlpha.format(27), "AA");
    assert_eq!(MindNumbering::Circled.format(2), "②");
    assert_eq!(MindNumbering::None.format(5), "");
}

#[test]
fn parse_mindmap_keeps_source_lines() {
    let nodes = parse_mindmap(
        "mindmap\n    root((中心))\n        采集\n            网页剪藏\n        输出\n",
    );
    assert_eq!(nodes.len(), 4);
    assert_eq!(nodes[0].label, "中心");
    assert_eq!(nodes[0].depth, 0);
    assert_eq!(nodes[1].line, 2);
    assert_eq!(nodes[2].line, 3);
    assert_eq!(nodes[2].parent, Some(1));
    assert_eq!(nodes[3].line, 4);
    assert_eq!(nodes[3].branch, 2);
}

#[test]
fn style_comment_roundtrips_and_ignores_bad_values() {
    let code = "mindmap\n    root((中心))\n        子节点";
    let mut style = MindStyle {
        skeleton: MindSkeleton::OrgUp,
        dir: MindDir::Both,
        theme: MindThemeKind::Forest,
        bg: hex_color("#F5F7FA"),
        shape: MindShape::Square,
        font_size: 20,
        fill: Some(Color32::from_rgb(58, 126, 201)),
        border: Some(Color32::from_rgb(31, 42, 68)),
        border_width: 2.0,
        line: Some(Color32::from_rgb(214, 92, 74)),
        line_width: 2.5,
        positions: Vec::new(),
        ..Default::default()
    };
    style.set_position(1, Vec2::new(120.5, 48.0));
    style.set_position(0, Vec2::new(32.0, 64.0));
    // 节点样式只覆盖指定节点，写回后再读回必须一致。
    style.set_node_style(
        1,
        MindNodeStyle {
            fill: Color32::from_rgb(0x4F, 0x9B, 0xE8),
            border: Some(Color32::from_rgb(0x1F, 0x2A, 0x44)),
            border_width: 1.6,
            text_color: None,
            dashed: true,
        },
    );
    // 单节点加粗也只影响指定节点。
    style.set_node_bold(1, true);
    let styled = with_mind_style(code, &style);
    assert!(styled.starts_with("@style"));
    assert!(
        styled.contains("@node 1 "),
        "节点样式应随样式写回：{styled}"
    );
    assert!(
        styled.contains("@nb 1 1"),
        "单节点加粗应随样式写回：{styled}"
    );
    assert_eq!(style.node_bold_of(0), None);
    assert_eq!(style.node_bold_of(1), Some(true));
    assert_eq!(style.node_style_of(0), None);
    assert_eq!(
        style.node_style_of(1).map(|s| s.fill),
        Some(Color32::from_rgb(0x4F, 0x9B, 0xE8))
    );
    assert!(styled.contains("@pos 0=32.0,64.0 1=120.5,48.0"));
    assert!(
        styled.contains("skeleton=org-up"),
        "骨架应随样式写回：{styled}"
    );
    assert!(styled.contains("font=20"), "字号应随样式写回：{styled}");
    assert!(
        styled.contains("fill=#3a7ec9")
            && styled.contains("border=#1f2a44")
            && styled.contains("bw=2")
            && styled.contains("line=#d65c4a")
            && styled.contains("lw=2.5"),
        "主题样式应随样式写回：{styled}"
    );
    assert_eq!(parse_mind_style(&styled), style);
    assert_eq!(parse_mindmap(&styled).len(), 2, "注释行不该变成节点");

    let broken = "mindmap\n%% markd-style layout=sideways bg=oops\n    root";
    assert_eq!(parse_mind_style(broken).dir, MindDir::Both);
    assert_eq!(parse_mind_style(broken).bg, MindStyle::default().bg);
}

#[test]
fn style_text_extras_and_watermark_roundtrip() {
    let code = "mindmap\n    中心";
    let mut style = MindStyle {
        mono: true,
        bold: true,
        italic: true,
        underline: true,
        dashed: true,
        border_style: MindBorderStyle::Dashed,
        text_color: Some(Color32::from_rgb(214, 92, 74)),
        watermark: "内部资料".to_string(),
        ..Default::default()
    };
    let styled = with_mind_style(code, &style);
    assert!(styled.contains("mono=1 bold=1 italic=1 underline=1 dashed=1"));
    assert!(styled.contains("color=#d65c4a"));
    assert!(styled.contains("@watermark 内部资料"));
    assert_eq!(parse_mind_style(&styled), style);

    style.watermark.clear();
    let cleared = with_mind_style(&styled, &style);
    assert!(!cleared.contains(WATERMARK_PREFIX), "空水印应移除旧水印行");
    assert_eq!(parse_mind_style(&cleared), style);
}

#[test]
fn summary_directive_roundtrip_and_layout_expands() {
    let code = "mindmap\n    中心\n        分支主题";
    let mut style = MindStyle::default();
    style.set_summary(1, "概要");
    let styled = with_mind_style(code, &style);
    assert!(
        styled.contains("@summary 1 概要"),
        "摘要应随样式写回：{styled}"
    );
    assert_eq!(parse_mind_style(&styled), style);

    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, "中心\n    分支主题", &theme, &style, 1.0);
        assert_eq!(layout.summaries.len(), 1);
        let s = &layout.summaries[0];
        assert_eq!(s.node, 1, "摘要挂在第二个节点上");
        let node = &layout.nodes[s.node];
        let pill = summary_rect(
            Rect::from_center_size(node.center, node.size),
            s.size,
            layout.metas[s.node].side,
            1.0,
        );
        assert!(
            pill.right() <= layout.size.x + 0.1,
            "气泡不能被画布裁掉：{pill:?} / {:?}",
            layout.size
        );
    });

    // 留空即删除摘要。
    style.set_summary(1, "  ");
    assert!(style.summaries.is_empty());
}

#[test]
fn frame_directive_roundtrip() {
    let code = "mindmap\n    中心\n        分支主题";
    let mut style = MindStyle::default();
    style.toggle_frame(1);
    let styled = with_mind_style(code, &style);
    assert!(styled.contains("@frame 1"), "外框应随样式写回：{styled}");
    assert_eq!(parse_mind_style(&styled), style);
    assert_eq!(parse_mindmap(&styled).len(), 2, "指令行不该变成节点");

    style.toggle_frame(1);
    assert!(style.frames.is_empty());
}

#[test]
fn annotation_directive_roundtrip_and_layout() {
    let code = "mindmap\n    中心\n        分支主题";
    let mut style = MindStyle::default();
    style.set_annotation(1, "重点说明");
    let styled = with_mind_style(code, &style);
    assert!(
        styled.contains("@note 1 重点说明"),
        "标注应随样式写回：{styled}"
    );
    assert_eq!(parse_mind_style(&styled), style);
    assert_eq!(parse_mindmap(&styled).len(), 2, "指令行不该变成节点");

    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, "中心\n    分支主题", &theme, &style, 1.0);
        assert_eq!(layout.annotations.len(), 1);
        let note = &layout.annotations[0];
        assert_eq!(note.node, 1);
        let node = &layout.nodes[note.node];
        let bubble = mind_annotation_rect(
            Rect::from_center_size(node.center, node.size),
            note.size,
            1.0,
        );
        assert!(
            bubble.top() >= 0.0 && bubble.right() <= layout.size.x + 0.1,
            "标注气泡不能被画布裁掉：{bubble:?} / {:?}",
            layout.size
        );
    });

    // 留空即删除标注。
    style.set_annotation(1, " ");
    assert!(style.annotations.is_empty());
}

#[test]
fn relation_directive_roundtrip_and_remove() {
    let code = "mindmap\n    中心\n        分支主题\n        另一分支";
    let mut style = MindStyle::default();
    style.set_relation(1, 2, "参考");
    let styled = with_mind_style(code, &style);
    assert!(
        styled.contains("@rel 1 2 参考"),
        "关联应随样式写回：{styled}"
    );
    assert_eq!(parse_mind_style(&styled), style);
    assert_eq!(parse_mindmap(&styled).len(), 3, "指令行不该变成节点");

    // 已存在同一对节点时只更新说明，不重复添加。
    style.set_relation(2, 1, "更新");
    assert_eq!(style.relations.len(), 1);
    assert_eq!(style.relations[0].label, "更新");
    style.remove_relation(1, 2);
    assert!(style.relations.is_empty());
}

#[test]
fn export_svg_rasterizes_and_encodes() {
    // 小画布同时包含图形与文字，确保 resvg 的文本特性可用。
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"32\">\
                   <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\
                   <text x=\"32\" y=\"16\" text-anchor=\"middle\" dominant-baseline=\"central\" \
                   font-size=\"12\" fill=\"#000000\">测试</text></svg>";
    let (w, h, rgba) = rasterize_svg(svg, 1.0).expect("SVG 应能栅格化");
    assert_eq!((w, h), (64, 32));
    assert_eq!(rgba.len(), (w * h * 4) as usize);
    assert!(rgba.chunks_exact(4).any(|p| p[3] > 0), "画布不应全透明");

    let png = encode_png(w, h, &rgba).expect("PNG 编码");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let jpg = encode_jpeg(w, h, &rgba).expect("JPEG 编码");
    assert_eq!(&jpg[..2], [0xFF, 0xD8]);
}

#[test]
fn all_shapes_serialize_and_geometry_is_valid() {
    let code = "mindmap\n    中心\n        分支主题";
    for shape in MindShape::ALL {
        let mut style = MindStyle::default();
        style.shape = shape;
        let styled = with_mind_style(code, &style);
        assert_eq!(
            parse_mind_style(&styled).shape,
            shape,
            "形状 {} 序列化后应能还原",
            shape.label()
        );
        egui::__run_test_ui(|ui| {
            let r = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 40.0));
            match shape.kind() {
                ShapeKind::Closed => {
                    let pts = shape.points(r, 1.0, 1);
                    assert!(pts.len() >= 4, "{} 的轮廓点太少", shape.label());
                    assert!(
                        pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
                        "{} 的轮廓点出现 NaN",
                        shape.label()
                    );
                }
                ShapeKind::Lines => {
                    assert!(!shape.line_segments(r, 1.0).is_empty());
                }
                ShapeKind::Brackets => {
                    assert!(shape.brackets().is_some());
                }
                ShapeKind::Stack => {}
            }
            paint_shape_icon(ui.painter(), shape, r, Color32::BLACK, 1.0);
        });
    }
}

#[test]
fn convex_fill_keeps_boundary_only() {
    let r = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 40.0));
    for shape in MindShape::ALL {
        if shape.kind() != ShapeKind::Closed || !shape.is_convex() {
            continue;
        }
        let pts = shape.points(r, 1.0, 1);
        match filled_polygon(&pts, Color32::BLACK, true) {
            egui::Shape::Path(p) => assert_eq!(
                p.points.len(),
                pts.len(),
                "{} 的填充路径不应额外插入质心",
                shape.label()
            ),
            _ => panic!("{} 的凸多边形应走 PathShape 填充", shape.label()),
        }
    }
}

#[test]
fn root_node_is_centered_in_canvas() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(
            ui,
            "mindmap\n    root((中心))\n        采集\n        输出",
            &theme,
            &MindStyle::default(),
            1.0,
        );
        let root = layout.nodes[0].center;
        assert!(
            (root.x - layout.size.x / 2.0).abs() < 0.1,
            "中心主题应水平居中：{root:?} / {:?}",
            layout.size
        );
        assert!(
            (root.y - layout.size.y / 2.0).abs() < 0.1,
            "中心主题应垂直居中：{root:?} / {:?}",
            layout.size
        );
    });
}

#[test]
fn contour_shift_separates_siblings() {
    // 上一棵子树在 depth 1 延伸到 y=40，新子树从 y=-10 开始 →
    // 至少下移 40 + 22(SIBLING_GAP) + 10 = 72。
    let acc = vec![(-10.0, 10.0), (20.0, 40.0)];
    let contours = vec![(-5.0, 5.0), (-10.0, -5.0)];
    let shift = shift_for(&acc, &contours, 22.0);
    assert!((shift - 72.0).abs() < 0.01, "shift={shift}");
}

#[test]
fn auto_layout_never_overlaps_nodes() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    // 多个一级分支、每个分支两个孩子：根节点曾因为没进 entries 全部堆在 y=0，
    // 表现为分支互相盖住。这里直接检查任意两个节点矩形都不相交。
    let codes = [
        "中心主题\n    采集\n        网页剪藏\n        手动录入\n    整理\n        标签体系\n        双向链接\n    输出\n        文章\n        演示文稿\n    新节点",
        // 兄弟节点名字完全相同时，也不能因为子树指纹相同而复用同一个位置。
        "中心主题\n    分支主题\n    分支主题\n    分支主题\n    分支主题",
    ];
    for code in codes {
        for skeleton in [
            MindSkeleton::Logic,
            MindSkeleton::LogicLine,
            MindSkeleton::OrgDown,
            MindSkeleton::OrgUp,
            MindSkeleton::OrgRight,
            MindSkeleton::OrgLeft,
            MindSkeleton::OrgRound,
            MindSkeleton::OrgDouble,
            MindSkeleton::OrgAlign,
            MindSkeleton::OrgGroup,
            MindSkeleton::TreeRight,
            MindSkeleton::TreeLeft,
            MindSkeleton::TreeDown,
            MindSkeleton::TreeUp,
            MindSkeleton::TreeBoth,
            MindSkeleton::TreeFan,
            MindSkeleton::FishboneRight,
            MindSkeleton::FishboneLeft,
            MindSkeleton::TimelineDown,
            MindSkeleton::TimelineUp,
            MindSkeleton::TimelineRight,
            MindSkeleton::TimelineLeft,
            MindSkeleton::TimelineCenter,
            MindSkeleton::CenterMap,
            MindSkeleton::BracketRight,
            MindSkeleton::BracketLeft,
            MindSkeleton::TreeTableDown,
            MindSkeleton::TreeTableRight,
        ] {
            for dir in [MindDir::Both, MindDir::Right, MindDir::Left] {
                let style = MindStyle {
                    skeleton,
                    dir,
                    ..Default::default()
                };
                egui::__run_test_ui(|ui| {
                    let layout = cached_layout(ui, code, &theme, &style, 1.0);
                    // 组织结构图 / 树形图 / 时间轴的根必须落在对应方向的最外侧。
                    let root = layout.nodes[0].center;
                    let child = layout.nodes[1].center;
                    let both = skeleton.both_sides(dir) || skeleton == MindSkeleton::CenterMap;
                    let logic = matches!(skeleton, MindSkeleton::Logic | MindSkeleton::LogicLine);
                    if skeleton.vertical() {
                        if skeleton.upward() {
                            assert!(root.y > child.y, "{skeleton:?} 根应在最下方");
                        } else {
                            assert!(root.y < child.y, "{skeleton:?} 根应在最上方");
                        }
                    } else if both {
                        // 双侧布局根在中间，不做左右断言。
                    } else if skeleton.fixed_left() || (logic && dir == MindDir::Left) {
                        assert!(root.x > child.x, "{skeleton:?} 根应在右侧");
                    } else {
                        assert!(root.x < child.x, "{skeleton:?} 根应在左侧");
                    }
                    for i in 0..layout.nodes.len() {
                        for j in (i + 1)..layout.nodes.len() {
                            let a = egui::Rect::from_center_size(
                                layout.nodes[i].center,
                                layout.nodes[i].size,
                            );
                            let b = egui::Rect::from_center_size(
                                layout.nodes[j].center,
                                layout.nodes[j].size,
                            );
                            assert!(
                                !a.intersects(b),
                                "{skeleton:?}/{dir:?} 布局里节点 {i} 与 {j} 重叠：{a:?} / {b:?}"
                            );
                        }
                    }
                });
            }
        }
    }
}

#[test]
fn line_width_and_taper_options_change_rendered_strokes() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题";
    let render = |width: f32, taper: bool| {
        let style = MindStyle {
            skeleton: MindSkeleton::Basic(BasicStyle::Card),
            line_width: width,
            line_taper: taper,
            fill: None,
            ..default_mindmap_style()
        };
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        svg
    };
    let thin = render(1.0, false);
    let thick = render(5.0, false);
    let tapered = render(3.0, true);
    assert!(thin.contains("stroke-width=\"1.0\""), "极细档未生效：{thin}");
    assert!(thick.contains("stroke-width=\"5.0\""), "极粗档未生效：{thick}");
    assert!(
        tapered.contains("<polygon points="),
        "线条渐细档应导出变宽多边形：{tapered}"
    );
}

#[test]
fn branch_style_controls_affect_rendered_connections() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n    分支主题";
    let base = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::Card),
        fill: None,
        line_taper: false,
        rainbow: false,
        ..default_mindmap_style()
    };
    let render = |style: &MindStyle| {
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, style, 1.0, false);
        });
        svg
    };

    let normal = render(&base);
    let mut sharp = base.clone();
    sharp.shape = MindShape::Line;
    assert!(
        render(&sharp).contains("rx=\"0.0\""),
        "形状控件未生效"
    );

    let mut dashed = base.clone();
    dashed.line_style = MindLineStyle::Dashed;
    assert!(
        render(&dashed).contains("stroke-dasharray"),
        "虚线线型未生效"
    );
    let mut sketch = base.clone();
    sketch.line_style = MindLineStyle::Sketch;
    assert_ne!(render(&sketch), normal, "手绘线型未生效");

    let mut dot = base.clone();
    dot.endpoint = MindEndpoint::Dot;
    assert!(
        render(&dot).contains("<circle "),
        "末端圆点未生效"
    );
    let mut arrow = base.clone();
    arrow.endpoint = MindEndpoint::ArrowFilled;
    assert_ne!(render(&arrow), normal, "末端箭头未生效");

    let mut colored = base.clone();
    colored.line = Some(Color32::from_rgb(0x12, 0x34, 0x56));
    assert!(
        render(&colored).contains("stroke=\"#123456\""),
        "连线颜色未生效"
    );

    let mut elbow = base.clone();
    elbow.connector = MindConnector::SharpElbow;
    assert_ne!(render(&elbow), normal, "连线类型未生效");

    let mut rainbow = base.clone();
    rainbow.rainbow = true;
    assert_ne!(render(&rainbow), normal, "彩虹分支未生效");
}

#[test]
fn free_layout_keeps_root_anchor_when_child_dragged() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut style = default_mindmap_style();
    style.set_position(0, Vec2::new(320.0, 240.0));
    style.set_position(1, Vec2::new(900.0, 100.0));
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, "中心主题\n    分支主题", &theme, &style, 1.0);
        assert_eq!(layout.nodes[0].center, egui::pos2(320.0, 240.0));
        assert_eq!(layout.nodes[1].center, egui::pos2(900.0, 100.0));
    });
}

#[test]
fn generic_curve_connector_uses_project_quadratic() {
    let start = egui::pos2(0.0, 0.0);
    let end = egui::pos2(100.0, 60.0);
    let pts = crate::geometry::connector_points(MindConnector::Curve, start, end, 1.0);
    assert_eq!(pts.len(), 19);
    let cx = start.x + (end.x - start.x) * 0.12;
    let mid = pts[9]; // t = 0.5
    let expected_x = 0.25 * start.x + 0.5 * cx + 0.25 * end.x;
    let expected_y = 0.25 * start.y + 0.5 * end.y + 0.25 * end.y;
    assert!((mid.x - expected_x).abs() < 0.01);
    assert!((mid.y - expected_y).abs() < 0.01);
}

#[test]
fn connector_icons_match_project_shapes() {
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(36.0, 25.0));
    let paths = crate::geometry::connector_icon_paths(MindConnector::Curve, rect);
    assert_eq!(paths.len(), 2, "曲线图标应有上下两条弧");
    assert!(paths[0].len() > 8, "曲线图标应使用项目算法的采样弧线");
    assert!((paths[0][0].x - 36.0 * 0.08).abs() < 0.01);
    let sharp = crate::geometry::connector_icon_paths(MindConnector::SharpElbow, rect);
    assert_eq!(sharp[1].len(), 3, "尖角折线应是三段直线");
    let line = crate::geometry::connector_icon_paths(MindConnector::LineBranch, rect);
    assert_eq!(line[1].len(), 2, "直线分支应是直的两条");
}

#[test]
fn elixir_curve_start_moves_with_branch_distance() {
    let pr = egui::Rect::from_center_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 50.0));
    let near = egui::Rect::from_center_size(egui::pos2(300.0, 10.0), egui::vec2(80.0, 30.0));
    let far = egui::Rect::from_center_size(egui::pos2(300.0, 90.0), egui::vec2(80.0, 30.0));
    let (near_pts, _) = crate::paint_basic::elixir_main_pts(pr, near, 1, 200.0, 1.0, 10.0, false);
    let (far_pts, _) = crate::paint_basic::elixir_main_pts(pr, far, 1, 200.0, 1.0, 90.0, false);
    assert!(
        near_pts[0].x > far_pts[0].x,
        "靠近中线的分支起点应更靠外：{:.1} vs {:.1}",
        near_pts[0].x,
        far_pts[0].x
    );
    assert!((near_pts[0].y - 0.0).abs() < 0.01);
}

#[test]
fn auto_balance_keeps_grandchildren_to_the_right() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = default_mindmap_style();
    let code = "中心主题\n    分支主题 2\n        细分主题 1\n        细分主题 2";
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let parent = layout.nodes[1].center;
        for child in [2, 3] {
            let c = layout.nodes[child].center;
            assert!(
                c.x > parent.x + 20.0,
                "孙子节点必须留在父节点右侧：parent={parent:?} child={c:?}"
            );
            assert!(
                c.x - parent.x > layout.nodes[1].size.x * 0.3,
                "孙子节点不能和父节点水平重叠：parent={parent:?} child={c:?}"
            );
        }
    });
}

#[test]
fn card_grandchildren_render_as_pill_cards() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = default_mindmap_style();
    let code = "中心主题\n    分支主题\n        细分主题1\n        细分主题2";
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    let node_rects = svg.matches("<rect x=").count();
    assert_eq!(
        node_rects, 4,
        "中心 + 分支 + 两个孙子节点都应有胶囊底框：{svg}"
    );
    assert_eq!(basic_text_lift(BasicStyle::Card, 2), 0.0);
}

#[test]
fn border_controls_change_rendered_svg() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题";
    let render = |style: &MindStyle| {
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, style, 1.0, false);
        });
        svg
    };
    let mut base = default_mindmap_style();
    base.fill = None;
    base.border = Some(egui::Color32::from_rgb(0x12, 0x34, 0x56));
    base.border_width = 3.0;

    // 边框颜色
    let red = {
        let mut st = base.clone();
        st.border = Some(egui::Color32::RED);
        render(&st)
    };
    assert!(red.contains("stroke=\"#ff0000\""), "边框颜色未生效");

    // 边框宽度
    let thin = {
        let mut st = base.clone();
        st.border_width = 1.0;
        render(&st)
    };
    let thick = {
        let mut st = base.clone();
        st.border_width = 4.0;
        render(&st)
    };
    assert!(
        thin.contains("stroke-width=\"1.0\"") && thick.contains("stroke-width=\"4.0\""),
        "边框宽度未生效"
    );

    // 边框类型
    let dashed = {
        let mut st = base.clone();
        st.border_style = MindBorderStyle::Dashed;
        render(&st)
    };
    assert!(
        dashed.contains("stroke-dasharray"),
        "虚线边框未生效：{dashed}"
    );

    // 边框形状
    let round = render(&base);
    let diamond = {
        let mut st = base.clone();
        st.shape = MindShape::Diamond;
        render(&st)
    };
    assert!(round.contains("<rect "), "默认圆角应为矩形框");
    assert!(diamond.contains("<polygon "), "菱形形状未生效");
}

#[test]
fn all_basic_skeletons_respect_line_width() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n    分支主题";
    let render = |style: &MindStyle| {
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, style, 1.0, false);
        });
        svg
    };
    for kind in BasicStyle::ALL {
        let base = MindStyle {
            skeleton: MindSkeleton::Basic(kind),
            fill: None,
            ..default_mindmap_style()
        };
        let mut thin = base.clone();
        thin.line_width = 0.8;
        let mut thick = base;
        thick.line_width = 6.0;
        assert_ne!(
            render(&thin),
            render(&thick),
            "{kind:?} 的线条粗细档位没有生效"
        );
    }
}

#[test]
fn card_branches_straight_and_curved_by_count() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::Card),
        fill: None,
        line_taper: false,
        ..default_mindmap_style()
    };
    let render = |code: &str| {
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        svg
    };
    let one = render("中心主题\n    分支主题");
    let two = render("中心主题\n    分支主题\n    分支主题");
    let three = render("中心主题\n    分支主题\n    分支主题\n    分支主题");
    assert!(one.contains("<path "), "单个子节点应为直线：{one}");
    assert_ne!(two, one, "两个子节点应变成弧线");
    assert_ne!(three, two, "三个子节点应有中间直线、两侧弧线");
}

#[test]
fn card_root_fill_and_line_width_are_overridden() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::Card),
        fill: Some(Color32::from_rgb(0xC7, 0x65, 0x4E)),
        line_width: 3.0,
        ..default_mindmap_style()
    };
    let code = "中心主题\n    分支主题\n        子主题";
    egui::__run_test_ui(|ui| {
        let svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        assert!(
            svg.contains("fill=\"#c7654e\""),
            "中心主题应使用预设底色：{svg}"
        );
        assert!(
            svg.contains("<polygon points="),
            "渐细连线应导出为变宽多边形：{svg}"
        );
    });
}

#[test]
fn align_siblings_layout_snaps_same_level_columns() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut style = default_mindmap_style();
    style.align_siblings = true;
    let code = "中心主题\n    分支一\n    分支二\n    分支三\n    分支四";
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        for side in [-1_i8, 1] {
            let xs: Vec<f32> = layout
                .metas
                .iter()
                .enumerate()
                .filter(|(_, m)| m.depth == 1 && m.side == side)
                .map(|(i, _)| layout.nodes[i].center.x)
                .collect();
            if xs.len() > 1 {
                assert!(
                    xs.iter().all(|x| (x - xs[0]).abs() < 0.01),
                    "同级同侧节点应归到同一列：{xs:?}"
                );
            }
        }
    });
}

#[test]
fn default_style_uses_curve_connector() {
    let style = default_mindmap_style();
    assert_eq!(style.skeleton, MindSkeleton::Basic(BasicStyle::Card));
    assert_eq!(
        style.connector,
        MindConnector::Curve,
        "默认必须走项目曲线算法，而不是通用折线"
    );
    assert_eq!(
        style.node_bold_of(0),
        Some(true),
        "默认中心主题必须显式加粗"
    );
    assert!(!style.free_layout, "默认不应开启分支自由布局");
}

#[test]
fn dragging_a_node_enables_free_layout() {
        let mut style = default_mindmap_style();
        assert!(!style.free_layout);
        style.set_position(3, Vec2::new(120.0, 80.0));
        assert!(style.free_layout, "拖动后必须按手动坐标渲染");
        assert_eq!(style.position_of(3), Some(Vec2::new(120.0, 80.0)));
    }

#[test]
fn taper_line_free_layout_keeps_manual_branch_positions() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    上左\n    上右\n    下左\n    下右";
    let mut style = default_mindmap_style();
    style.set_position(1, Vec2::new(400.0, -80.0));
    style.set_position(3, Vec2::new(400.0, 60.0));
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let diff_xy = (layout.nodes[3].center.x - layout.nodes[1].center.x).abs()
            + (layout.nodes[3].center.y - layout.nodes[1].center.y - 140.0).abs();
        assert!(
            diff_xy < 0.5,
            "自由布局必须保留手动拖出的分支位置：{diff_xy}"
        );
    });
}

    #[test]
    fn card_style_has_filled_boxes_and_child_brackets() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::Card),
        theme: MindThemeKind::Terracotta,
        ..default_mindmap_style()
    };
    assert_eq!(style.skeleton, MindSkeleton::Basic(BasicStyle::Card));
    assert_eq!(style.theme, MindThemeKind::Terracotta);
    assert!(style.child_gap_h > 0.0, "子主题应在卡片外侧留出间隔");

    let code = "中心主题\n    分支主题\n        子主题\n        子主题\n    分支主题\n        子主题\n        子主题\n    分支主题\n    核心价值定位\n        子主题\n        子主题\n    分支主题\n        子主题\n        子主题\n    分支主题\n    分支主题";
    egui::__run_test_ui(|ui| {
        let svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        // 中心与六个一级分支都是实色圆角框。
        for fill in ["#c7654e", "#608a7b", "#e9cc72", "#d8e3ce", "#d88561"] {
            assert!(
                svg.contains(&format!("fill=\"{fill}\"")),
                "缺少填充色 {fill}：{svg}"
            );
        }
        assert!(
            !svg.contains("fill=\"none\" stroke=\"#c7654e\""),
            "中心不应是空心框：{svg}"
        );

        // 每个孙子节点都有一条独立连线，不再共享括号主干。
        let connectors = svg.matches("<polygon points=").count();
        assert!(
            connectors >= 10,
            "每个分支和孙子节点都应有独立连线：{connectors}"
        );
    });
}

#[test]
#[ignore]
fn dump_basic_previews() {
    let two_sided = "中心主题\n    分支主题\n        子主题\n        子主题\n    分支主题\n        子主题\n        子主题\n    核心价值\n        子主题\n        子主题\n    分支主题\n        子主题\n        子主题\n    分支主题\n    分支主题";
    let right_only = "中心主题\n    核心需求偏好特征\n        子主题\n    目标受众画像\n        子主题\n    分支主题\n        子主题\n    分支主题\n        子主题";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for (name, kind) in [
        ("basic_card", BasicStyle::Card),
        ("basic_taper", BasicStyle::TaperLine),
        ("basic_round", BasicStyle::RoundRule),
        ("basic_sharp", BasicStyle::SharpRule),
        ("basic_hollow", BasicStyle::HollowCards),
        ("basic_sketch", BasicStyle::SketchEllipse),
        ("basic_spine", BasicStyle::SpineRight),
        ("basic_long", BasicStyle::LongLine),
        ("basic_capsule", BasicStyle::CapsuleRight),
        ("basic_card_right", BasicStyle::CardRight),
        ("basic_brush", BasicStyle::BrushRight),
        ("basic_hatch", BasicStyle::HatchRight),
    ] {
        let two = kind.two_sided();
        let code = if two { two_sided } else { right_only };
        let style = if kind == BasicStyle::Card {
            default_mindmap_style()
        } else {
            MindStyle {
                skeleton: MindSkeleton::Basic(kind),
                dir: if two { MindDir::Both } else { MindDir::Right },
                theme: MindThemeKind::Terracotta,
                branch_gap_h: if kind == BasicStyle::TaperLine {
                    24.0
                } else {
                    50.0
                },
                branch_gap_v: if kind == BasicStyle::TaperLine {
                    54.0
                } else if two {
                    48.0
                } else {
                    34.0
                },
                child_gap_h: 28.0,
                child_gap_v: if kind == BasicStyle::TaperLine {
                    14.0
                } else if two {
                    10.0
                } else {
                    20.0
                },
                ..Default::default()
            }
        };
        egui::__run_test_ui(|ui| {
            let svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
            let _ = std::fs::write(format!("/tmp/basic_{name}.svg"), &svg);
            if let Some((w, h, px)) = rasterize_svg(&svg, 2.0) {
                if let Some(png) = encode_png(w, h, &px) {
                    let _ = std::fs::write(format!("/tmp/basic_{name}.png"), png);
                }
            }
        });
    }
}

#[test]
fn audit_all_skeletons_for_deep_tree_overlaps() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n        细分 A\n        细分 B\n            细节 A1\n    分支二\n        细分 C\n        细分 D\n    分支三\n        细分 E\n        细分 F";
    let skeletons: Vec<MindSkeleton> = vec![
        MindSkeleton::Logic,
        MindSkeleton::LogicLine,
        MindSkeleton::OrgDown,
        MindSkeleton::OrgUp,
        MindSkeleton::OrgRight,
        MindSkeleton::OrgLeft,
        MindSkeleton::OrgRound,
        MindSkeleton::OrgDouble,
        MindSkeleton::OrgAlign,
        MindSkeleton::OrgGroup,
        MindSkeleton::TreeRight,
        MindSkeleton::TreeLeft,
        MindSkeleton::TreeDown,
        MindSkeleton::TreeUp,
        MindSkeleton::TreeBoth,
        MindSkeleton::TreeFan,
        MindSkeleton::FishboneRight,
        MindSkeleton::FishboneLeft,
        MindSkeleton::FishboneRib,
        MindSkeleton::FishboneFish,
        MindSkeleton::FishboneFishRib,
        MindSkeleton::FishboneSketch,
        MindSkeleton::TimelineDown,
        MindSkeleton::TimelineUp,
        MindSkeleton::TimelineRight,
        MindSkeleton::TimelineLeft,
        MindSkeleton::TimelineCenter,
        MindSkeleton::Radial,
        MindSkeleton::Network,
        MindSkeleton::Star,
        MindSkeleton::CenterMap,
        MindSkeleton::BracketRight,
        MindSkeleton::BracketLeft,
        MindSkeleton::TreeTableDown,
        MindSkeleton::TreeTableRight,
        MindSkeleton::ArcFan,
    ];
    let all: Vec<MindSkeleton> = skeletons
        .into_iter()
        .chain(BasicStyle::ALL.into_iter().map(MindSkeleton::Basic))
        .chain(BracketStyle::ALL.into_iter().map(MindSkeleton::Bracket))
        .collect();
    for skeleton in all {
        for dir in [MindDir::Both, MindDir::Right, MindDir::Left] {
            for align in [false, true] {
                for (compact, balance) in [(false, true), (false, false), (true, true), (true, false)] {
                let style = MindStyle {
                    skeleton,
                    dir,
                    align_siblings: align,
                    compact,
                    auto_balance_layout: balance,
                    ..default_mindmap_style()
                };
                egui::__run_test_ui(|ui| {
                    let layout = cached_layout(ui, code, &theme, &style, 1.0);
                    for i in 0..layout.nodes.len() {
                        for j in (i + 1)..layout.nodes.len() {
                            let a = egui::Rect::from_center_size(
                                layout.nodes[i].center,
                                layout.nodes[i].size,
                            );
                            let b = egui::Rect::from_center_size(
                                layout.nodes[j].center,
                                layout.nodes[j].size,
                            );
                            assert!(
                                !a.intersects(b),
                                "{skeleton:?} dir={dir:?} align={align} compact={compact} balance={balance} 节点 {i}/{j} 重叠：{a:?} vs {b:?}"
                            );
                        }
                    }
                });
                }
            }
        }
    }
}

#[test]
fn card_grandchildren_have_individual_connectors() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = default_mindmap_style();
    let code = "中心主题\n    分支一\n        细分 A\n        细分 B\n        细分 C\n    分支二";
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    // 2 条一级分支 + 3 条孙子连线；渐细线导出为多边形。
    let connector_paths = svg.matches("<polygon points=").count();
    assert_eq!(
        connector_paths, 5,
        "每个孙子节点都应有独立连线，而不是共享一根括号：{svg}"
    );
}

#[test]
fn branch_spacing_grows_with_grandchildren() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = default_mindmap_style();
    let gap = |code: &str| {
        let mut gap = 0.0_f32;
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            gap = (layout.nodes[2].center.y - layout.nodes[1].center.y).abs();
        });
        gap
    };
    let few = gap("中心主题\n    分支一\n    分支二\n        细分 A");
    let many = gap(
        "中心主题\n    分支一\n    分支二\n        细分 A\n        细分 B\n        细分 C\n        细分 D\n        细分 E",
    );
    assert!(
        many > few + 20.0,
        "孙子节点变多时一级分支间距应撑开：few={few:.1} many={many:.1}"
    );
}

#[test]
fn collapse_badge_shows_child_count() {
    assert_eq!(collapse_badge_label(0), "+");
    assert_eq!(collapse_badge_label(3), "3");
}

#[test]
fn selection_frame_is_blue_and_visible() {
    let stroke = selection_stroke(1.0);
    assert_eq!(stroke.color, SELECTION_BLUE);
    assert!(stroke.width >= 2.0);
    assert_eq!(selection_halo().a(), 34);
}
