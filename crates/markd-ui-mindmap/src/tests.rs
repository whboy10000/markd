use super::*;
use crate::marks::{MarkShape, mark_from_symbol, mark_shapes, split_leading_mark};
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
            image: None,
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
                    if skeleton.is_tree_table() {
                        // 树形表格格子无缝贴合，边界相交是设计使然。
                    } else if skeleton.is_tree() {
                        // 树形图六种骨架统一：根在上、主干向下，左右只决定分支挂哪侧。
                        assert!(root.y < child.y, "{skeleton:?} 根应在最上方");
                    } else if skeleton.vertical() {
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
                            if skeleton.is_tree_table() {
                                continue; // 格子无缝贴合，边界相交是设计使然
                            }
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
    assert!(
        thin.contains("stroke-width=\"1.0\""),
        "极细档未生效：{thin}"
    );
    assert!(
        thick.contains("stroke-width=\"5.0\""),
        "极粗档未生效：{thick}"
    );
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
    assert!(render(&sharp).contains("rx=\"0.0\""), "形状控件未生效");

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
    assert!(render(&dot).contains("<circle "), "末端圆点未生效");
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
    assert!(
        style.free_layout,
        "默认应开启分支自由布局，用户可以直接拖动节点"
    );
}

#[test]
fn dragging_a_node_enables_free_layout() {
    let mut style = default_mindmap_style();
    style.free_layout = false;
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
fn taper_line_compact_gap_keeps_uneven_branches_separated() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n        子一\n        子二\n        子三\n        子四\n    分支二\n        子一\n    分支三\n        子一\n        子二\n    分支四";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::TaperLine),
        dir: MindDir::Both,
        branch_gap_h: 100.0,
        branch_gap_v: 80.0,
        child_gap_h: 28.0,
        child_gap_v: 14.0,
        ..default_mindmap_style()
    };
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        for i in 0..layout.nodes.len() {
            for j in (i + 1)..layout.nodes.len() {
                let a = Rect::from_center_size(layout.nodes[i].center, layout.nodes[i].size);
                let b = Rect::from_center_size(layout.nodes[j].center, layout.nodes[j].size);
                assert!(
                    !a.intersects(b),
                    "紧凑间距下节点不应重叠：{i}/{j} {a:?} vs {b:?}"
                );
            }
        }
    });
}

#[test]
fn taper_line_child_tail_extends_past_the_node_box() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n        细分一\n        细分二\n        细分三";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::TaperLine),
        dir: MindDir::Both,
        branch_gap_h: 100.0,
        branch_gap_v: 80.0,
        child_gap_h: 28.0,
        child_gap_v: 14.0,
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut box_right = 0.0_f32;
    let mut line_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let r = Rect::from_center_size(layout.nodes[2].center, layout.nodes[2].size);
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        // 锥形分支连线压在节点底部外扩 6px 的位置。
        box_right = r.right();
        line_y = r.bottom() + 6.0;
    });
    let tail_x = box_right + 14.0;
    assert!(
        svg.contains(&format!("L {tail_x:.1} {line_y:.1}")),
        "孙子节点的水平尾线要越过框右缘兜住文字，实际 SVG：{svg}"
    );
}

#[test]
fn round_rule_connector_starts_at_center_side_with_thin_stroke() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n    分支二\n    分支三";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::RoundRule),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
        let side = layout.metas[1].side;
        start_x = if side >= 0 { root.right() } else { root.left() };
        start_y = root.center().y;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("M {start_x:.1} {start_y:.1}")),
        "圆角托线应从中心框左右侧中线出线，而不是从顶/底边：{svg}"
    );
    assert!(
        svg.contains("stroke-width=\"2.1\""),
        "中心到子节点的连接线应是细线：{svg}"
    );
    assert!(
        svg.contains("stroke-width=\"3.0\""),
        "子节点下方应保留稍粗的托线：{svg}"
    );
}

#[test]
fn sharp_rule_connector_starts_at_center_side_with_thin_stroke() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n    分支二\n    分支三";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::SharpRule),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
        let side = layout.metas[1].side;
        start_x = if side >= 0 { root.right() } else { root.left() };
        start_y = root.center().y;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("M {start_x:.1} {start_y:.1}")),
        "斜线托线应从中心框左右侧中线出线：{svg}"
    );
    assert!(
        svg.contains("stroke-width=\"2.1\""),
        "中心到子节点的连接线应是细线：{svg}"
    );
    assert!(
        svg.contains("stroke-width=\"3.0\""),
        "子节点下方应保留稍粗的托线：{svg}"
    );
}

#[test]
fn hollow_cards_connector_is_curve_to_child_box_edge() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n    分支二\n    分支三";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::HollowCards),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut end_x = 0.0_f32;
    let mut end_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let child = Rect::from_center_size(layout.nodes[1].center, layout.nodes[1].size);
        let side = layout.metas[1].side;
        end_x = if side >= 0 {
            child.left()
        } else {
            child.right()
        };
        end_y = child.center().y;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("L {end_x:.1} {end_y:.1}")),
        "曲线应连接到子节点靠近中心的框边：{svg}"
    );
    assert!(
        svg.contains("fill=\"none\" stroke="),
        "空心线框的子节点应保留描边框：{svg}"
    );
}

#[test]
fn spine_right_grandchild_uses_curve_to_node_edge() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n        子主题";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::SpineRight),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut end_x = 0.0_f32;
    let mut end_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let grand = Rect::from_center_size(layout.nodes[2].center, layout.nodes[2].size);
        end_x = grand.left();
        end_y = grand.center().y;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("L {end_x:.1} {end_y:.1}")),
        "主干分支的孙子连线应是到节点左缘中点的曲线：{svg}"
    );
}

#[test]
fn long_line_uses_curves_from_center_side_to_child_line() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n        子主题";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::LongLine),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    let mut child_end_x = 0.0_f32;
    let mut child_end_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
        let child = Rect::from_center_size(layout.nodes[1].center, layout.nodes[1].size);
        start_x = root.right();
        start_y = root.center().y;
        child_end_x = child.right();
        child_end_y = child.bottom() - 4.0;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("M {start_x:.1} {start_y:.1}")),
        "长线托线应从中心框右侧中线出曲线：{svg}"
    );
    assert!(
        svg.contains(&format!("L {child_end_x:.1} {child_end_y:.1}")),
        "曲线应压平到子节点文字下方的横线末端：{svg}"
    );
}

#[test]
fn capsule_right_uses_curves_at_node_centers() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题\n        子主题";
    let style = MindStyle {
        skeleton: MindSkeleton::Basic(BasicStyle::CapsuleRight),
        ..default_mindmap_style()
    };
    let mut svg = String::new();
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    let mut end_x = 0.0_f32;
    let mut end_y = 0.0_f32;
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &style, 1.0);
        let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
        let child = Rect::from_center_size(layout.nodes[1].center, layout.nodes[1].size);
        start_x = root.right();
        start_y = root.center().y;
        end_x = child.left();
        end_y = child.center().y;
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains(&format!("M {start_x:.1} {start_y:.1}")),
        "胶囊分支应从中心框右侧中线出曲线：{svg}"
    );
    assert!(
        svg.contains(&format!("L {end_x:.1} {end_y:.1}")),
        "曲线应落到子节点左侧中线：{svg}"
    );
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
                for (compact, balance) in
                    [(false, true), (false, false), (true, true), (true, false)]
                {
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
                                if skeleton.is_tree_table() {
                                    continue; // 格子无缝贴合，边界相交是设计使然
                                }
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

#[test]
fn tree_skeletons_use_vertical_trunk_layout() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n        子主题\n        子主题\n    分支二\n        子主题\n        子主题";
    for sk in [
        MindSkeleton::TreeRight,
        MindSkeleton::TreeLeft,
        MindSkeleton::TreeDown,
        MindSkeleton::TreeUp,
        MindSkeleton::TreeBoth,
        MindSkeleton::TreeFan,
    ] {
        let style = MindStyle {
            skeleton: sk,
            ..default_mindmap_style()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            let root = layout.nodes[0].center;
            let b1 = layout.nodes[1].center;
            let b2 = layout.nodes[4].center;
            assert!(b1.y > root.y + 20.0, "{sk:?} 第一个分支应在中心下方");
            assert!(b2.y > b1.y + 20.0, "{sk:?} 第二个分支应继续沿主干向下");
            assert!(layout.nodes[2].center.y > b1.y, "{sk:?} 子节点应在分支下方");
        });
    }
}

#[test]
fn tree_skeletons_connections_are_all_straight_lines() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支一\n        子主题\n        子主题\n    分支二\n        子主题\n        子主题";
    for sk in [
        MindSkeleton::TreeRight,
        MindSkeleton::TreeLeft,
        MindSkeleton::TreeDown,
        MindSkeleton::TreeUp,
        MindSkeleton::TreeBoth,
        MindSkeleton::TreeFan,
    ] {
        let style = MindStyle {
            skeleton: sk,
            ..default_mindmap_style()
        };
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        assert!(!svg.contains('C'), "{sk:?} 不应有三次贝塞尔曲线：{svg}");
        assert!(!svg.contains('Q'), "{sk:?} 不应有二次贝塞尔曲线：{svg}");
        assert!(svg.contains("<path d=\"M "), "{sk:?} 应有折线路径：{svg}");
    }
}

#[test]
fn tree_skeletons_use_fixed_terracotta_colors() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle {
        skeleton: MindSkeleton::TreeRight,
        ..default_mindmap_style()
    };
    for (branch, expected) in [(0, "b9503e"), (1, "608a7b"), (3, "d88561")] {
        let c = tree_branch_color(&style, &theme, branch);
        assert_eq!(
            format!("{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()),
            expected,
            "树形图分支 {branch} 应固定用陶土色"
        );
    }
}

#[test]
fn tree_skeletons_branch_side_modes_follow_reference() {
    assert_eq!(
        MindSkeleton::TreeRight.tree_side_mode(),
        TreeSideMode::AlternateRight
    );
    assert_eq!(
        MindSkeleton::TreeLeft.tree_side_mode(),
        TreeSideMode::AlternateRight
    );
    assert_eq!(
        MindSkeleton::TreeFan.tree_side_mode(),
        TreeSideMode::AlternateRight
    );
    assert_eq!(MindSkeleton::TreeDown.tree_side_mode(), TreeSideMode::Left);
    assert_eq!(MindSkeleton::TreeUp.tree_side_mode(), TreeSideMode::Right);
    assert_eq!(MindSkeleton::TreeBoth.tree_side_mode(), TreeSideMode::Right);
}

#[test]
fn tree_table_cells_tile_without_gaps() {
    let code = "中心主题\n    分支主题 1\n        细分主题 1\n        细分主题 2\n        细分主题 3\n    分支主题 2\n    分支主题 3";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for sk in [
        MindSkeleton::TreeTableDown,
        MindSkeleton::TreeTableRight,
        MindSkeleton::TreeTableSketch,
    ] {
        let style = MindStyle {
            skeleton: sk,
            ..default_mindmap_style()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            // 所有格子拼成一张无缝矩形：中心格与任一相邻分支格应恰好贴合。
            let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
            let b1 = Rect::from_center_size(layout.nodes[1].center, layout.nodes[1].size);
            if sk.tree_table_top() {
                assert!(
                    (b1.top() - root.bottom()).abs() < 0.5,
                    "{sk:?} 中心下缘应与分支上缘贴合"
                );
            } else {
                assert!(
                    (b1.left() - root.right()).abs() < 0.5,
                    "{sk:?} 中心右缘应与分支左缘贴合"
                );
            }
            // 细分主题格与分支 1 横向并列、纵向同高。
            let sub = Rect::from_center_size(layout.nodes[2].center, layout.nodes[2].size);
            assert!(sub.min.x >= b1.max.x - 0.5, "{sk:?} 细分主题应在分支格右侧");
            // 三个细分格纵向均分分支行：每格高度约为分支行的 1/3。
            let sub2 = Rect::from_center_size(layout.nodes[3].center, layout.nodes[3].size);
            let sub3 = Rect::from_center_size(layout.nodes[4].center, layout.nodes[4].size);
            let pitch = (b1.height() / 3.0).abs();
            assert!(
                (sub.height() - pitch).abs() < 1.0
                    && (sub2.height() - pitch).abs() < 1.0
                    && (sub3.height() - pitch).abs() < 1.0,
                "{sk:?} 三个细分格应纵向均分分支行"
            );
        });
    }
}

#[test]
fn tree_table_skeletons_have_no_connection_lines() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题 1\n        细分主题 1\n    分支主题 2";
    for sk in [
        MindSkeleton::TreeTableDown,
        MindSkeleton::TreeTableRight,
        MindSkeleton::TreeTableSketch,
    ] {
        let style = MindStyle {
            skeleton: sk,
            ..default_mindmap_style()
        };
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        // 树形表格的格子边框允许 <path>（手绘风），但连线会带圆角端点属性。
        assert!(
            !svg.contains("stroke-linecap=\"round\""),
            "{sk:?} 树形表格不应有连线：{svg}"
        );
    }
}

#[test]
fn tree_table_sketch_token_roundtrip() {
    assert_eq!(
        MindSkeleton::parse("tree-table-sketch"),
        Some(MindSkeleton::TreeTableSketch)
    );
    assert_eq!(MindSkeleton::TreeTableSketch.token(), "tree-table-sketch");
    assert!(MindSkeleton::TreeTableSketch.tree_table_sketch());
    assert!(MindSkeleton::TreeTableSketch.tree_table_top());
}

#[test]
fn matrix_skeletons_token_roundtrip() {
    for kind in MatrixStyle::ALL {
        let sk = MindSkeleton::Matrix(kind);
        assert_eq!(MindSkeleton::parse(sk.token()), Some(sk));
        assert_eq!(sk.matrix_style(), Some(kind));
        assert!(sk.is_matrix());
    }
}

#[test]
fn matrix_skeletons_place_center_and_headers() {
    let code = "中心主题\n    分支主题 1\n        标签 2\n            细分主题 1\n                细分主题 1\n                细分主题 2\n        标签 3\n            细分主题 2\n                细分主题 1\n                细分主题 2\n    分支主题 2\n    分支主题 3";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for kind in MatrixStyle::ALL {
        let style = MindStyle {
            skeleton: MindSkeleton::Matrix(kind),
            ..default_mindmap_style()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            let root = Rect::from_center_size(layout.nodes[0].center, layout.nodes[0].size);
            // 中心必须跨整行：宽度大于任一分支格。
            for i in 1..layout.nodes.len() {
                let r = Rect::from_center_size(layout.nodes[i].center, layout.nodes[i].size);
                assert!(root.width() >= r.width(), "{kind:?} 中心应跨整行");
                assert!(
                    r.top() >= root.bottom() - 0.5,
                    "{kind:?} 其它节点应在中心下方"
                );
            }
            // 细分叶子不应挤在中心位置。
            let leaf = layout.nodes[4].center;
            assert!(
                (leaf - layout.nodes[0].center).length() > 20.0,
                "{kind:?} 细分叶子应落在独立格子内"
            );
        });
    }
}

#[test]
fn matrix_skeletons_emit_table_grid_and_subbraces() {
    let code = "中心主题\n    分支主题 1\n        标签 2\n            细分主题 1\n                细分主题 1\n                细分主题 2\n        标签 3\n            细分主题 2\n                细分主题 1\n                细分主题 2\n    分支主题 2\n    分支主题 3";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for kind in MatrixStyle::ALL {
        let style = MindStyle {
            skeleton: MindSkeleton::Matrix(kind),
            ..default_mindmap_style()
        };
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        // 表格边框：必须有多个矩形描边。
        assert!(
            svg.matches("fill=\"none\" stroke=").count() >= 4,
            "{kind:?} 应输出表格边框：{svg}"
        );
        // 细分连线：花括号/树形都应是红色折线。
        assert!(
            svg.contains("#b9503e"),
            "{kind:?} 细分连线应用陶土红：{svg}"
        );
    }
}

#[test]
fn dashed_frame_rect_is_closed_and_covers_top_edge() {
    let r = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 70.0));
    let pts = dashed_round_rect_points(r, 12.0);
    assert!(pts.len() > 8, "应采样出完整轮廓");
    // 首尾必须重合，否则顶边（左上弧终点 → 右上弧起点）缺失。
    assert_eq!(pts.first(), pts.last(), "虚线框轮廓必须闭合");
    // 顶边段：必须存在 y≈top 且横跨左右的两个采样点。
    let top_pts: Vec<Pos2> = pts
        .iter()
        .copied()
        .filter(|p| (p.y - r.top()).abs() < 0.5)
        .collect();
    assert!(
        top_pts.len() >= 2,
        "顶边应被轮廓覆盖，实际只有 {} 个点在 y=top",
        top_pts.len()
    );
    let min_x = top_pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let max_x = top_pts
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_x - min_x > r.width() * 0.5,
        "顶边应横跨矩形大半宽度：{min_x}..{max_x}"
    );
}

#[test]
fn circle_skeletons_token_roundtrip() {
    for kind in CircleStyle::ALL {
        let sk = MindSkeleton::Circle(kind);
        assert_eq!(MindSkeleton::parse(sk.token()), Some(sk));
        assert_eq!(sk.circle_style(), Some(kind));
        assert!(sk.is_circle());
    }
}

#[test]
fn circle_skeletons_render_rings_and_lines() {
    let code = "中心主题\n    主题\n    主题\n    主题\n    主题\n    主题\n    主题\n    主题\n    主题\n    主题\n    主题";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for kind in CircleStyle::ALL {
        let style = MindStyle {
            skeleton: MindSkeleton::Circle(kind),
            ..default_mindmap_style()
        };
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        // 10 色高饱和配色必须出现。
        assert!(svg.contains("#ff009f"), "{kind:?} 应有粉色扇区/节点：{svg}");
        assert!(svg.contains("#174eff"), "{kind:?} 应有蓝色扇区/节点：{svg}");
        if kind == CircleStyle::Bubble {
            assert!(svg.contains("<line "), "气泡图应有放射直线：{svg}");
        }
        if kind == CircleStyle::Circle {
            assert!(svg.contains("#ff009f"), "圆形图应有粉色外圆：{svg}");
        }
    }
}

#[test]
fn circle_positions_are_centered_and_distinct() {
    let code = "中心主题\n    主题\n    主题\n    主题\n    主题";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    for kind in CircleStyle::ALL {
        let style = MindStyle {
            skeleton: MindSkeleton::Circle(kind),
            ..default_mindmap_style()
        };
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, code, &theme, &style, 1.0);
            let root = layout.nodes[0].center;
            let children: Vec<Pos2> = (1..layout.nodes.len())
                .map(|i| layout.nodes[i].center)
                .collect();
            assert!(children.len() >= 4, "{kind:?} 应有多个分支");
            // 所有分支围绕中心，距离不为零且互不重叠。
            for &p in &children {
                assert!((p - root).length() > 10.0, "{kind:?} 分支不能压在中心");
            }
            let d0 = (children[0] - children[1]).length();
            assert!(d0 > 8.0, "{kind:?} 相邻分支不应重叠");
        });
    }
}

#[test]
fn empty_placeholder_label_keeps_node_in_layout() {
    let code = "中心主题\n    \"\"\n    分支二";
    let nodes = parse_mindmap(code);
    assert_eq!(nodes.len(), 3, "空占位节点仍应被解析出来");
    assert!(nodes[1].label.is_empty(), "占位的 label 应为空串");
    assert_eq!(nodes[1].depth, 1, "空节点应保留层级");

    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    egui::__run_test_ui(|ui| {
        let layout = cached_layout(ui, code, &theme, &MindStyle::default(), 1.0);
        assert_eq!(layout.nodes.len(), 3);
        assert!(
            layout.nodes[1].size.x > 0.0 && layout.nodes[1].size.y > 0.0,
            "空节点仍应有可见的最小框"
        );
    });
}

#[test]
fn mindmap_canvas_defaults_to_fcfcfc() {
    let style = MindStyle::default();
    assert_eq!(style.canvas_color(), Color32::from_rgb(0xFC, 0xFC, 0xFC));
    // 显式 None（用户选的无填充）仍保留透明语义，但取色兜底是 FCFCFC。
    let mut transparent = MindStyle::default();
    transparent.bg = None;
    assert_eq!(
        transparent.canvas_color(),
        Color32::from_rgb(0xFC, 0xFC, 0xFC)
    );
}

#[test]
fn light_theme_switch_keeps_fcfcfc_background() {
    let mut style = MindStyle::default();
    for kind in [
        MindThemeKind::Dawn,
        MindThemeKind::Retro,
        MindThemeKind::Forest,
        MindThemeKind::Vivid,
        MindThemeKind::Contrast,
    ] {
        style.apply_theme_background(kind);
        let expected = kind
            .canvas_bg()
            .unwrap_or(Color32::from_rgb(0xFC, 0xFC, 0xFC));
        assert_eq!(style.bg, Some(expected), "{kind:?} 切换后应有确定底色");
    }
}

#[test]
fn svg_export_uses_fcfcfc_background() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let style = MindStyle::default();
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, "中心\n    分支", &theme, &style, 1.0, false);
    });
    assert!(
        svg.contains("fill=\"#fcfcfc\""),
        "SVG 背景应为 #fcfcfc：{svg}"
    );
}

#[test]
fn mind_tags_codec_roundtrip() {
    let mut style = MindStyle::default();
    style.set_tags(2, vec!["标签 3".into(), "标签 2".into()]);
    style.set_tags(5, vec!["重要".into()]);
    let code = "中心\n    分支一\n    分支二";
    let written = with_mind_style(code, &style);
    assert!(
        written.contains("@tag 2 标签 2,标签 3"),
        "写入应按字典序：{written}"
    );
    assert!(
        written.contains("@tag 5 重要"),
        "第二个标签行应写入：{written}"
    );
    let parsed = parse_mind_style(&written);
    assert_eq!(
        parsed.tags_of(2),
        &["标签 2".to_string(), "标签 3".to_string()]
    );
    assert_eq!(parsed.tags_of(5), &["重要".to_string()]);
}

#[test]
fn mind_tags_auto_sort_toggle() {
    let mut style = MindStyle::default();
    style.auto_sort_tags = false;
    style.set_tags(1, vec!["标签 3".into(), "标签 2".into()]);
    assert_eq!(
        style.tags_of(1),
        &["标签 3".to_string(), "标签 2".to_string()],
        "默认不排序"
    );
    style.auto_sort_tags = true;
    style.resort_tags();
    assert_eq!(
        style.tags_of(1),
        &["标签 2".to_string(), "标签 3".to_string()],
        "开启后应排序"
    );
}

#[test]
fn mind_tags_render_as_chips_in_svg() {
    let code = "中心\n    分支一\n    分支二";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut style = MindStyle::default();
    style.set_tags(1, vec!["标签 2".into(), "标签 3".into()]);
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
    });
    assert!(svg.contains("fill=\"#f2f2f2\""), "应有灰色 chip 底：{svg}");
    assert!(
        svg.contains("标签 2") && svg.contains("标签 3"),
        "chip 文字应输出：{svg}"
    );
}

#[test]
fn mark_prefix_is_split_from_label() {
    for (line, expected_text) in [
        ("📌 标记文字", "标记文字"),
        ("✅ 完成项", "完成项"),
        ("① 优先", "优先"),
        ("⅛ 进度", "进度"),
        ("普通文字", "普通文字"),
    ] {
        let (mark, used, rest) = split_leading_mark(line);
        assert_eq!(rest, expected_text, "{line:?} 应剥离标记");
        if line == "普通文字" {
            assert!(mark.is_none() && used == 0);
        } else {
            assert!(mark.is_some(), "{line:?} 应识别为标记");
        }
    }
}

#[test]
fn emoji_marks_render_as_shapes_not_font() {
    let code = "中心主题\n    📌 标记\n    ✅ 完成\n    💡 想法";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &MindStyle::default(), 1.0, false);
    });
    // 标记走自绘圆点：应有三个彩色 <circle>；文字里不应再含 emoji。
    assert!(
        !svg.contains("📌") && !svg.contains("✅") && !svg.contains("💡"),
        "emoji 不应出现在 SVG 文字里：{svg}"
    );
    assert!(
        svg.matches("<circle").count() >= 3,
        "三个 emoji 标记应画成彩色圆点：{svg}"
    );
}

#[test]
fn mark_shapes_badge_uses_disc_and_white_text() {
    let glyph = mark_from_symbol("①").unwrap();
    let shapes = mark_shapes(&glyph, Pos2::ZERO, 1.0);
    assert!(
        matches!(shapes.first(), Some(MarkShape::Disc(..))),
        "徽章应有彩圆底"
    );
    assert!(
        shapes
            .iter()
            .any(|s| matches!(s, MarkShape::Text(_, t, ..) if t == "①")),
        "① 应画白字"
    );
    let emoji = mark_from_symbol("💡").unwrap();
    let shapes = mark_shapes(&emoji, Pos2::ZERO, 1.0);
    assert!(
        !shapes.iter().any(|s| matches!(s, MarkShape::Text(..))),
        "emoji 标记不应输出文字（字体无字形）"
    );
}

#[test]
fn all_panel_marks_are_recognized() {
    // 标记面板里的全部符号都必须被 mark_from_symbol 识别，
    // 否则写进节点后会当普通文字渲染，emoji 变乱码方块。
    const PANEL: &[&str] = &[
        "⅛", "¼", "⅜", "½", "⅝", "¾", "⅞", "✓", "⚑", "①", "②", "③", "④", "⑤", "⑥", "⑦", "⑧", "⑨",
        "⑩", "⑪", "⑫", "⑬", "⑭", "⑮", "⑯", "○", "◔", "◑", "◕", "●", "✔", "★", "↑", "→", "↓", "←",
        "↗", "↘", "↙", "↖", "📋", "🕓", "⚠", "ℹ", "❓", "💡", "👥", "🔒", "🔓", "✉", "📎", "⚙",
        "👤", "📱", "📲", "👍", "👎", "🔑", "❤", "🛡", "💼", "✏", "📠", "📉", "📈", "Jan", "Feb",
        "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec", "Sun", "Mon", "Tue",
        "Wed", "Thu", "Fri", "Sat", "✅", "❌", "📅", "🕐", "⚠️", "ℹ️", "⁉️", "🔔", "🧭", "🏠",
        "✉️", "🔗", "⚙️", "📄", "📌",
    ];
    for s in PANEL {
        assert!(
            mark_from_symbol(s).is_some(),
            "面板符号 {s:?} 未被识别，写进节点会乱码"
        );
    }
}

#[test]
fn ri_icon_tokens_are_lookupable() {
    assert_eq!(ri_icon("pushpin").map(|i| i.name), Some("pushpin-line"));
    assert_eq!(ri_icon("check").map(|i| i.name), Some("check-line"));
    assert!(ri_icon("nonexistent").is_none());
    assert!(RI_ICONS.len() >= 40, "应有足够多的图标");
}

#[test]
fn ri_path_parses_remixicon_commands() {
    // check-line: 只有 M/L/Z
    let polys = parse_ri_path("M9 15L19 5L20 7L9 17L3 11L5 10L9 15Z");
    assert_eq!(polys.len(), 1, "应解析出一个闭合多边形");
    assert!(polys[0].len() >= 6);
    // 贝塞尔细分
    let polys = parse_ri_path("M0 0C0 0 12 0 12 12Z");
    assert!(polys[0].len() > 3, "C 命令应细分成多个点");
    // scale 到 24px 中心
    let scaled = scale_ri(&polys, Pos2::new(100.0, 100.0), 24.0);
    assert!(scaled[0].iter().all(|p| p.x >= 88.0 && p.x <= 112.0));
}

#[test]
fn ri_mark_renders_colored_polygon_in_svg() {
    let code = "中心主题\n    ri:pushpin 标记\n    ri:check 完成";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &MindStyle::default(), 1.0, false);
    });
    // 图标走彩色多边形，不应出现 token 文字。
    assert!(
        !svg.contains("ri:pushpin") && !svg.contains("ri:check"),
        "token 不应出现在 SVG 文字里：{svg}"
    );
    // 红色图钉 (#e12d4a) 和绿色对勾 (#1ba850) 的彩色 polygon。
    let red = "fill=\"#e12d4a\"";
    let green = "fill=\"#1ba850\"";
    assert!(svg.contains(&red), "图钉应渲染成红色：{svg}");
    assert!(svg.contains(&green), "对勾应渲染成绿色：{svg}");
    assert!(svg.matches("<polygon").count() >= 2, "应输出彩色多边形");
}

#[test]
fn all_ri_tokens_render_without_leaking_source() {
    // 面板用到的每个 token 都必须能查表，否则节点里会显示 `ri:xxx` 源码。
    const TOKENS: &[&str] = &[
        "circle",
        "checkbox",
        "checkbox-circle",
        "dot",
        "check",
        "close",
        "flag",
        "star",
        "heart",
        "bookmark",
        "pushpin",
        "alert",
        "question",
        "info",
        "lightbulb",
        "rocket",
        "mail",
        "lock",
        "unlock",
        "settings",
        "user",
        "users",
        "smartphone",
        "thumb-up",
        "thumb-down",
        "key",
        "shield",
        "briefcase",
        "pencil",
        "file-copy",
        "image",
        "calendar",
        "time",
        "trending-up",
        "trending-down",
        "arrow-up",
        "arrow-down",
        "arrow-left",
        "arrow-right",
        "arrow-up-right",
        "arrow-down-right",
        "arrow-down-left",
        "arrow-up-left",
    ];
    for &t in TOKENS {
        assert!(ri_icon(t).is_some(), "图标表缺少 token {t:?}");
    }
    // 即便 token 拼错，也不能把源码当文字画出来。
    let (mark, _used, rest) = split_leading_mark("ri:nonexistent 分支主题");
    assert!(mark.is_some(), "未知 ri token 也应识别为标记");
    assert_eq!(rest, "分支主题");
}

#[test]
fn ri_circle_renders_as_icon_not_source_text() {
    let code = "中心主题\n    ri:circle 分支主题1";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &MindStyle::default(), 1.0, false);
    });
    assert!(!svg.contains("ri:circle"), "SVG 不应出现 token 源码：{svg}");
    assert!(svg.contains("分支主题1"), "文字部分应保留");
}

#[test]
fn ri_color_suffix_overrides_icon_color() {
    let glyph = mark_from_symbol("ri:flag:f33c53").unwrap();
    assert_eq!(
        glyph,
        MarkGlyph::Ri {
            token: "flag".to_string(),
            rgb: [0xF3, 0x3C, 0x53]
        }
    );
    // 不带颜色后缀时用图标默认色。
    let default = mark_from_symbol("ri:flag").unwrap();
    assert!(matches!(default, MarkGlyph::Ri { rgb, .. } if rgb != [0xF3, 0x3C, 0x53]));
    // 非法 hex 不应 panic，退回默认色。
    let bad = mark_from_symbol("ri:flag:zzz").unwrap();
    assert!(matches!(bad, MarkGlyph::Ri { rgb, .. } if rgb != [0xF3, 0x3C, 0x53]));
}

#[test]
fn ri_color_suffix_renders_custom_color_in_svg() {
    let code = "中心主题\n    ri:flag:f33c53 红旗";
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let mut svg = String::new();
    egui::__run_test_ui(|ui| {
        svg = mindmap_svg_with(ui, code, &theme, &MindStyle::default(), 1.0, false);
    });
    assert!(svg.contains("fill=\"#f33c53\""), "应渲染自定义红色：{svg}");
    assert!(!svg.contains("ri:flag"), "不应露出 token 源码：{svg}");
}

/// 节点图片来源（本地 data URI / 图床 URL）必须能随 @node 指令往返。
#[test]
fn node_image_roundtrips_through_style_codec() {
    for source in [
        "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=",
        "https://cdn.example.com/pic.png?x=1",
    ] {
        let code = "中心主题\n  子节点";
        let mut style = MindStyle::default();
        style.set_node_style(
            1,
            MindNodeStyle {
                fill: Color32::WHITE,
                border: None,
                border_width: 0.0,
                text_color: None,
                dashed: false,
                image: Some(source.to_string()),
            },
        );
        let styled = crate::codec::with_mind_style(code, &style);
        assert!(styled.contains("@node 1 "), "应写回 @node：{styled}");
        assert!(styled.contains(source), "应写回图片来源：{styled}");

        let back = crate::codec::parse_mind_style(&styled);
        let img = back
            .node_style_of(1)
            .and_then(|s| s.image.as_ref())
            .expect("往返后应保留图片来源");
        assert_eq!(img, source);
        assert!(
            back.node_style_of(0)
                .and_then(|s| s.image.as_ref())
                .is_none()
        );
    }
}

/// 导出 SVG 必须带上图片节点：本地 data URI 内联、网络 URL 作为 href 引用。
#[test]
fn svg_export_includes_node_images() {
    let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
    let code = "中心主题\n    分支主题";
    let local =
        "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";
    let remote = "https://cdn.example.com/pic.png?x=1&y=2";

    for source in [local, remote] {
        let mut style = MindStyle {
            skeleton: MindSkeleton::Basic(BasicStyle::Card),
            fill: None,
            ..default_mindmap_style()
        };
        style.set_node_style(
            1,
            MindNodeStyle {
                fill: Color32::WHITE,
                border: None,
                border_width: 0.0,
                text_color: None,
                dashed: false,
                image: Some(source.to_string()),
            },
        );
        let mut svg = String::new();
        egui::__run_test_ui(|ui| {
            svg = mindmap_svg_with(ui, code, &theme, &style, 1.0, false);
        });
        // 图片节点的 <image> 应带对应来源；URL 的 & 必须转义为 &amp;。
        let href = source.replace('&', "&amp;");
        assert!(
            svg.contains(&format!("href=\"{href}\"")),
            "导出 SVG 应含图片来源：{svg}"
        );
        assert!(svg.contains("<image"), "导出 SVG 应含 <image> 元素");
    }
}
