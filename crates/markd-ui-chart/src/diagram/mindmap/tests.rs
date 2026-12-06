    use super::*;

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
        assert_eq!(nodes[3].branch, 3);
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
        let styled = with_mind_style(code, &style);
        assert!(styled.starts_with("@style"));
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
        assert_eq!(parse_mind_style(broken).bg, None);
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

        let theme = Theme::get(crate::theme::ThemeKind::Light);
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

        let theme = Theme::get(crate::theme::ThemeKind::Light);
        egui::__run_test_ui(|ui| {
            let layout = cached_layout(ui, "中心\n    分支主题", &theme, &style, 1.0);
            assert_eq!(layout.annotations.len(), 1);
            let note = &layout.annotations[0];
            assert_eq!(note.node, 1);
            let node = &layout.nodes[note.node];
            let bubble = annotation_rect(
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
        let theme = Theme::get(crate::theme::ThemeKind::Light);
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
        let shift = shift_for(&acc, &contours, SIBLING_GAP);
        assert!((shift - 72.0).abs() < 0.01, "shift={shift}");
    }

    #[test]
    fn auto_layout_never_overlaps_nodes() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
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
