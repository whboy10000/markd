    use crate::prelude::*;
    use super::*;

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
        assert!(styled.contains("@node 1 "), "节点样式应随样式写回：{styled}");
        assert!(styled.contains("@nb 1 1"), "单节点加粗应随样式写回：{styled}");
        assert_eq!(style.node_bold_of(0), None);
        assert_eq!(style.node_bold_of(1), Some(true));
        assert_eq!(style.node_style_of(0), None);
        assert_eq!(style.node_style_of(1).map(|s| s.fill), Some(Color32::from_rgb(0x4F, 0x9B, 0xE8)));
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
                        let logic =
                            matches!(skeleton, MindSkeleton::Logic | MindSkeleton::LogicLine);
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
    #[ignore]
    fn dump_basic_previews() {
        let two_sided = "中心主题\n    核心需求偏好特征\n        子主题\n    分支主题\n        子主题\n    目标受众画像\n        子主题\n    分支主题\n        子主题";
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
            let style = MindStyle {
                skeleton: MindSkeleton::Basic(kind),
                dir: if two { MindDir::Both } else { MindDir::Right },
                theme: MindThemeKind::Terracotta,
                branch_gap_h: 50.0,
                branch_gap_v: if two { 64.0 } else { 34.0 },
                child_gap_h: 28.0,
                child_gap_v: 20.0,
                ..Default::default()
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
