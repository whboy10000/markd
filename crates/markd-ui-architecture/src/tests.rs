use super::*;
use egui::{Color32, Pos2, Rect, Vec2, emath::TSTransform, pos2, vec2};

#[test]
fn free_arrow_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_free_arrow(ArchFreeArrow {
        start: Vec2::new(10.0, 20.0),
        end: Vec2::new(210.0, 20.0),
        bend_y: Some(120.0),
        inset: 36.0,
    });
    let parsed = ArchitectureGraph::from_source(&graph.to_source());
    let restored = parsed.free_arrows()[id];
    assert_eq!(restored.start, Vec2::new(10.0, 20.0));
    assert_eq!(restored.end, Vec2::new(210.0, 20.0));
    assert_eq!(restored.bend_y, Some(120.0));
    assert_eq!(restored.points().len(), 6);
    assert!(parsed
        .to_source()
        .lines()
        .any(|line| line.starts_with("@arrow ")));
}

#[test]
fn code_block_node_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(Vec2::new(10.0, 20.0), "ignored", NodeShape::Rect);
    if let Some(node) = graph.node_mut(id) {
        node.is_code_block = true;
        node.code_language = "Rust".to_string();
        node.code_show_line_numbers = false;
        node.code_word_wrap = true;
        node.text = "fn main() {\n    println!(\"hi\");\n}".to_string();
    }
    let parsed = ArchitectureGraph::from_source(&graph.to_source());
    let node = parsed.node(id).unwrap();
    assert!(node.is_code_block);
    assert_eq!(node.code_language, "Rust");
    assert!(!node.code_show_line_numbers);
    assert!(node.code_word_wrap);
    assert_eq!(node.text, "fn main() {\n    println!(\"hi\");\n}");
}

#[test]
fn text_style_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::sample();
    let id = graph.nodes().next().unwrap().0;
    if let Some(node) = graph.node_mut(id) {
        node.style.font_family = Some("思源黑体".to_string());
        node.style.font_size = Some(13.0);
        node.style.bold = Some(true);
        node.style.italic = Some(true);
        node.style.underline = Some(true);
        node.style.strikethrough = Some(true);
        node.style.superscript = Some(true);
        node.style.subscript = Some(true);
        node.style.text_warp = Some(crate::TextWarp::QuarterUpRight);
        node.style.list_style = Some(crate::ListStyle::UpperRomanDot);
        node.style.text_color = Some(Color32::RED);
        node.style.highlight = Some(Color32::YELLOW);
        node.style.text_direction = Some(TextDirection::VerticalRtl);
        node.style.h_align = Some(TextAlignH::Right);
        node.style.v_align = Some(TextAlignV::Bottom);
        node.style.line_height = Some(1.25);
        node.style.letter_spacing = Some(2.5);
    }
    let source = graph.to_source();
    let parsed = ArchitectureGraph::from_source(&source);
    let restored = parsed.nodes().next().unwrap().1.style.clone();
    assert_eq!(restored.font_family.as_deref(), Some("思源黑体"));
    assert_eq!(restored.font_size, Some(13.0));
    assert_eq!(restored.bold, Some(true));
    assert_eq!(restored.italic, Some(true));
    assert_eq!(restored.underline, Some(true));
    assert_eq!(restored.strikethrough, Some(true));
    assert_eq!(restored.superscript, Some(true));
    assert_eq!(restored.subscript, Some(true));
    assert_eq!(restored.text_warp, Some(crate::TextWarp::QuarterUpRight));
    assert_eq!(restored.list_style, Some(crate::ListStyle::UpperRomanDot));
    assert_eq!(restored.text_color, Some(Color32::RED));
    assert_eq!(restored.highlight, Some(Color32::YELLOW));
    assert_eq!(restored.text_direction, Some(TextDirection::VerticalRtl));
    assert_eq!(restored.h_align, Some(TextAlignH::Right));
    assert_eq!(restored.v_align, Some(TextAlignV::Bottom));
    assert_eq!(restored.line_height, Some(1.25));
    assert_eq!(restored.letter_spacing, Some(2.5));
}

#[test]
fn canvas_backgrounds_include_blank_and_stripes() {
    let labels: Vec<&str> = CanvasBackground::all()
        .into_iter()
        .map(CanvasBackground::label)
        .collect();
    assert!(labels.contains(&"空白背景"));
    assert!(labels.contains(&"条纹背景"));
    assert!(labels.contains(&"田字格背景"));
    assert_eq!(CanvasBackground::default(), CanvasBackground::Grid);
    assert_eq!(CanvasBackground::Checker.next(), CanvasBackground::Dots);
}

#[test]
fn graph_uses_slotmap_keys_and_keeps_edges_valid() {
    let mut g = ArchitectureGraph::new();
    let a = g.add_node(vec2(0.0, 0.0), "入口", NodeShape::Rounded);
    let b = g.add_node(vec2(200.0, 0.0), "服务", NodeShape::Rect);

    assert_eq!(g.node_count(), 2);
    assert!(g.connect(a, b));
    assert!(!g.connect(a, b), "重复边不该插入两次");
    assert!(!g.connect(a, a), "自环不该插入");
    assert_eq!(g.edge_count(), 1);

    assert!(g.remove_node(a));
    assert_eq!(g.node_count(), 1);
    assert_eq!(g.edge_count(), 0, "删除节点时相关边必须一起清掉");
    assert!(g.node(b).is_some(), "另一个节点的 id 不能失效");
}

#[test]
fn hit_node_respects_diamond_shape() {
    let mut g = ArchitectureGraph::new();
    g.add_node(vec2(100.0, 100.0), "判断", NodeShape::Diamond);
    assert!(g.hit_node(vec2(184.0, 132.0)).is_some(), "中心要命中");
    assert!(
        g.hit_node(vec2(106.0, 106.0)).is_none(),
        "菱形左上角在形状外，不能像矩形一样命中"
    );
}

#[test]
fn hit_anchor_finds_right_side() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(vec2(20.0, 40.0), "节点", NodeShape::Rounded);
    let transform = TSTransform::IDENTITY;
    let hit = hit_anchor(&g, pos2(188.0, 72.0), pos2(0.0, 0.0), &transform, 9.0);
    assert_eq!(hit, Some((id, AnchorSide::Right)));

    let miss = hit_anchor(&g, pos2(400.0, 400.0), pos2(0.0, 0.0), &transform, 9.0);
    assert!(miss.is_none());
}

#[test]
fn scroll_direction_follows_platform_convention() {
    let scroll = vec2(12.0, -8.0);
    assert_eq!(pan_delta_for_scroll(scroll, true), scroll);
    assert_eq!(pan_delta_for_scroll(scroll, false), -scroll);
}

#[test]
fn pinch_zoom_keeps_pointer_world_position() {
    let mut canvas = ArchitectureCanvas::default();
    let min = Pos2::ZERO;
    let pointer = pos2(240.0, 180.0);
    let before = canvas.screen_to_world(min, pointer);
    assert!(canvas.zoom_at(min, pointer, 1.25));
    let after = canvas.screen_to_world(min, pointer);
    assert!(
        (before - after).length() < 0.01,
        "锚点漂移：{before:?} -> {after:?}"
    );
    assert!((canvas.zoom - 1.25).abs() < 0.001);
}

#[test]
fn screen_world_roundtrip_keeps_pointer_position() {
    let mut canvas = ArchitectureCanvas::default();
    canvas.pan = vec2(30.0, -20.0);
    canvas.zoom = 1.6;
    let min = pos2(10.0, 5.0);
    let world = vec2(120.0, 80.0);

    let screen = canvas.world_to_screen(min, world);
    let back = canvas.screen_to_world(min, screen);
    assert!(
        (back - world).length() < 0.01,
        "{back:?} 应还原为 {world:?}"
    );
}

#[test]
fn add_node_at_center_uses_current_view() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    canvas.last_rect = Some(Rect::from_min_size(pos2(10.0, 20.0), vec2(800.0, 600.0)));

    let id = canvas.add_node_at_center(&mut graph, "服务", NodeShape::Rect);
    let node = graph.node(id).unwrap();
    assert_eq!(canvas.selected, Some(id));
    // 视口中心是 (410, 320)，减去画布 min 得世界坐标 (400, 300)，再扣半个默认尺寸。
    assert!(
        (node.pos - vec2(316.0, 268.0)).length() < 0.01,
        "{:?}",
        node.pos
    );
}

#[test]
fn architecture_fence_roundtrips_nodes_and_edges() {
    let mut graph = ArchitectureGraph::sample();
    let id = graph.add_node(vec2(40.0, 420.0), "缓存 服务", NodeShape::Ellipse);
    let service = graph
        .nodes()
        .find(|(_, n)| n.text == "业务服务")
        .map(|(id, _)| id)
        .unwrap();
    graph.connect(service, id);

    let source = graph.to_source();
    assert!(source.contains("@edge"), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.node_count(), graph.node_count());
    assert_eq!(restored.edge_count(), graph.edge_count());
    assert!(
        restored
            .nodes()
            .any(|(_, n)| n.text == "缓存 服务" && n.shape == NodeShape::Ellipse)
    );
}

#[test]
fn hit_edge_finds_quadratic_midpoint() {
    let mut g = ArchitectureGraph::new();
    let a = g.add_node(vec2(0.0, 0.0), "入口", NodeShape::Rounded);
    let b = g.add_node(vec2(300.0, 0.0), "服务", NodeShape::Rect);
    g.connect(a, b);
    let edge = g.edges().first().unwrap().clone();
    let route = edge_route(&g, &edge).unwrap();
    let mid = route_midpoint(&route);
    let transform = TSTransform::IDENTITY;
    assert_eq!(
        hit_edge(&g, mid, pos2(0.0, 0.0), &transform, 6.0),
        Some(edge)
    );
    assert!(hit_edge(&g, pos2(4000.0, 4000.0), pos2(0.0, 0.0), &transform, 6.0).is_none());
}

#[test]
fn snap_node_position_aligns_centers() {
    let mut g = ArchitectureGraph::new();
    g.add_node(vec2(200.0, 100.0), "目标", NodeShape::Rect);
    let moving = g.add_node(vec2(214.0, 107.0), "移动", NodeShape::Rect);
    let (pos, guides) = snap_node_position(&g, moving, vec2(214.0, 107.0), 20.0);
    assert!((pos - vec2(200.0, 100.0)).length() < 0.01, "{pos:?}");
    assert_eq!(guides.len(), 2, "X/Y 各应给出一条对齐参考线");
    assert!(guides.iter().any(|g| g.vertical));
    assert!(guides.iter().any(|g| !g.vertical));
}

#[test]
fn canvas_deletes_selected_edge() {
    let mut g = ArchitectureGraph::sample();
    let mut canvas = ArchitectureCanvas::default();
    canvas.selected_edge = Some(g.edges().first().unwrap().clone());
    let before = g.edge_count();
    assert!(canvas.delete_selected_edge(&mut g));
    assert_eq!(g.edge_count(), before - 1);
    assert!(canvas.selected_edge.is_none());
}

#[test]
fn style_adapts_to_dark_theme() {
    let light = ArchitectureStyle::default();
    let dark = ArchitectureStyle::from_theme(
        Color32::from_rgb(20, 22, 28),
        Color32::from_rgb(32, 35, 43),
        Color32::from_rgb(235, 238, 245),
        Color32::from_rgb(148, 156, 176),
        Color32::from_rgb(96, 165, 250),
        Color32::from_rgb(70, 76, 92),
        true,
    );
    assert_ne!(light.background, dark.background);
    assert_ne!(
        light.fill(NodeShape::Rounded),
        dark.fill(NodeShape::Rounded)
    );
    assert_ne!(light.shadow, dark.shadow);
    assert_ne!(light.text, dark.text);
}

#[test]
fn undo_redo_restores_graph_source() {
    let mut graph = ArchitectureGraph::sample();
    let mut canvas = ArchitectureCanvas::default();
    let before = graph.to_source();
    canvas.push_history(&graph);
    let id = graph.nodes().next().unwrap().0;
    graph.remove_node(id);
    assert_ne!(graph.to_source(), before);
    assert!(canvas.undo(&mut graph));
    assert_eq!(graph.to_source(), before);
    assert!(canvas.redo(&mut graph));
    assert_ne!(graph.to_source(), before);
}

#[test]
fn copy_paste_duplicates_nodes_and_edges() {
    let mut graph = ArchitectureGraph::sample();
    let mut canvas = ArchitectureCanvas::default();
    canvas.select_all(&graph);
    assert_eq!(canvas.selected_nodes.len(), graph.node_count());
    assert!(canvas.copy_selection(&graph));
    let nodes_before = graph.node_count();
    let edges_before = graph.edge_count();
    assert!(canvas.paste_at(&mut graph, vec2(1200.0, 900.0)));
    assert_eq!(graph.node_count(), nodes_before * 2);
    assert_eq!(graph.edge_count(), edges_before * 2);
}

#[test]
fn edge_style_arrow_label_and_waypoint_roundtrip() {
    let mut graph = ArchitectureGraph::sample();
    let edge = graph.edges().first().unwrap().clone();
    graph.set_edge_style(edge.from, edge.to, EdgeStyle::Orthogonal);
    graph.set_edge_arrow(edge.from, edge.to, ArrowEnd::Both);
    graph.set_edge_label(edge.from, edge.to, "同步 调用");
    graph.add_waypoint(edge.from, edge.to, vec2(410.0, 230.0));

    let restored = ArchitectureGraph::from_source(&graph.to_source());
    let restored_edge = restored
        .edges()
        .iter()
        .find(|e| e.from == edge.from && e.to == edge.to)
        .unwrap();
    assert_eq!(restored_edge.style, EdgeStyle::Orthogonal);
    assert_eq!(restored_edge.arrow, ArrowEnd::Both);
    assert_eq!(restored_edge.label, "同步 调用");
    assert_eq!(restored_edge.waypoints.len(), 1);
    assert!((restored_edge.waypoints[0] - vec2(410.0, 230.0)).length() < 0.01);
}

#[test]
fn align_and_distribute_nodes() {
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(vec2(0.0, 10.0), "A", NodeShape::Rect);
    let b = graph.add_node(vec2(120.0, 30.0), "B", NodeShape::Rect);
    let c = graph.add_node(vec2(300.0, 80.0), "C", NodeShape::Rect);
    let ids = [a, b, c];

    assert!(graph.align_nodes(&ids, AlignMode::Top));
    assert!(graph.nodes().all(|(_, n)| (n.pos.y - 10.0).abs() < 0.01));

    assert!(graph.distribute_nodes(&ids, true));
    let xs: Vec<f32> = ids
        .iter()
        .map(|id| graph.node(*id).unwrap().pos.x)
        .collect();
    assert!((xs[0] - 0.0).abs() < 0.01);
    assert!((xs[2] - 300.0).abs() < 0.01);
    assert!((xs[1] - xs[0] - (xs[2] - xs[1])).abs() < 0.01, "{xs:?}");
}

#[test]
fn groups_and_frames_roundtrip_through_source() {
    let mut graph = ArchitectureGraph::sample();
    let ids: Vec<NodeId> = graph.nodes().take(2).map(|(id, _)| id).collect();
    let group = graph.add_group("前端层", &ids);
    graph.toggle_group(group);
    graph.add_frame(
        FrameKind::Region,
        Rect::from_min_size(pos2(20.0, 20.0), vec2(400.0, 320.0)),
        "前端层",
    );
    graph.add_frame(
        FrameKind::Sticky,
        Rect::from_min_size(pos2(900.0, 40.0), vec2(200.0, 120.0)),
        "备注",
    );

    let source = graph.to_source();
    assert!(source.contains("@group"), "{source}");
    assert!(source.contains("@frame"), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.groups().count(), 1);
    assert_eq!(restored.frames().count(), 2);
    assert!(restored.groups().next().unwrap().1.collapsed);
    assert!(
        restored
            .frames()
            .any(|(_, f)| f.kind == FrameKind::Sticky && f.label == "备注")
    );
}

#[test]
fn canvas_groups_selection_and_applies_layout() {
    let mut graph = ArchitectureGraph::sample();
    let mut canvas = ArchitectureCanvas::default();
    canvas.select_all(&graph);
    assert!(canvas.group_selection(&mut graph));
    assert_eq!(graph.groups().count(), 1);

    let before: Vec<Vec2> = graph.nodes().map(|(_, n)| n.pos).collect();
    assert!(canvas.apply_layout(&mut graph, LayoutMode::Tree));
    let after: Vec<Vec2> = graph.nodes().map(|(_, n)| n.pos).collect();
    assert_ne!(before, after);
}

#[test]
fn node_style_override_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(40.0, 40.0), "定制", NodeShape::Rounded);
    let style = NodeStyleOverride {
        fill: Some(Color32::from_rgb(200, 30, 40)),
        stroke: Some(Color32::from_rgb(90, 10, 20)),
        corner_radius: Some(18.0),
        shadow: Some(Color32::from_rgba_unmultiplied(0, 0, 0, 90)),
        font_size: Some(20.0),
        ..Default::default()
    };
    graph.node_mut(id).unwrap().style = style.clone();

    let source = graph.to_source();
    assert!(source.contains("@style"), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.node(id).unwrap().style, style);
}

#[test]
fn format_brush_copies_style_to_selection() {
    let mut graph = ArchitectureGraph::new();
    let source = graph.add_node(vec2(0.0, 0.0), "源", NodeShape::Rounded);
    let style = NodeStyleOverride {
        fill: Some(Color32::from_rgb(12, 34, 56)),
        font_size: Some(22.0),
        ..Default::default()
    };
    graph.node_mut(source).unwrap().style = style.clone();
    let target = graph.add_node(vec2(220.0, 0.0), "目标", NodeShape::Rect);

    let mut canvas = ArchitectureCanvas::default();
    canvas.selected_nodes.insert(source);
    assert!(canvas.copy_style_from_selection(&graph));
    canvas.selected_nodes.clear();
    canvas.selected_nodes.insert(target);
    assert!(canvas.apply_style_brush(&mut graph));
    assert_eq!(graph.node(target).unwrap().style, style);
}

#[test]
fn context_target_prefers_node_over_blank() {
    let graph = ArchitectureGraph::sample();
    let canvas = ArchitectureCanvas::default();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
    let target = canvas.context_target_at(&graph, pos2(100.0, 200.0), rect);
    assert!(matches!(target, ContextTarget::Node(_)), "{target:?}");
    let blank = canvas.context_target_at(&graph, pos2(1100.0, 700.0), rect);
    assert!(matches!(blank, ContextTarget::Blank), "{blank:?}");
}

#[test]
fn edge_route_detours_around_blocking_node() {
    let mut graph = ArchitectureGraph::new();
    let from = graph.add_node(vec2(0.0, 0.0), "起点", NodeShape::Rect);
    let to = graph.add_node(vec2(520.0, 0.0), "终点", NodeShape::Rect);
    graph.add_node(vec2(220.0, 0.0), "障碍", NodeShape::Rect);
    assert!(graph.connect(from, to));
    let edge = graph.edges()[0].clone();

    let route = edge_route(&graph, &edge).unwrap();
    let EdgeRoute::Polyline(pts) = route else {
        panic!("遮挡时应改成折线绕行：{route:?}");
    };
    let blocker = graph.nodes().nth(2).unwrap().1.rect();
    let crosses = pts.windows(2).any(|w| {
        let mid = w[0].lerp(w[1], 0.5);
        blocker.contains(pos2(mid.x, mid.y))
    });
    assert!(!crosses, "路径不应穿过障碍节点：{pts:?}");
    assert!(
        pts.iter()
            .any(|p| (p.y - blocker.top()).abs() < 20.0 || (p.y - blocker.bottom()).abs() < 20.0),
        "应沿障碍上下绕行：{pts:?}"
    );
}

#[test]
fn avoid_obstacles_flag_roundtrips() {
    let mut graph = ArchitectureGraph::sample();
    let edge = graph.edges()[0].clone();
    graph.set_edge_avoid_obstacles(edge.from, edge.to, false);
    let source = graph.to_source();
    assert!(source.contains("@avoid"), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    let restored_edge = restored
        .edges()
        .iter()
        .find(|e| e.from == edge.from && e.to == edge.to)
        .unwrap();
    assert!(!restored_edge.avoid_obstacles);
}

#[test]
fn svg_export_contains_nodes_and_embedded_source() {
    let graph = ArchitectureGraph::sample();
    let style = ArchitectureStyle::default();
    let svg = graph.to_svg(&style, true);
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(svg.contains("客户端"), "{svg}");
    assert!(svg.contains("markd-architecture-source"), "{svg}");
    assert!(svg.contains("@node n0"), "{svg}");
}

#[test]
fn extended_shapes_roundtrip_through_source() {
    for (i, shape) in NodeShape::all().into_iter().enumerate() {
        let mut graph = ArchitectureGraph::new();
        let id = graph.add_node(vec2(i as f32 * 200.0, 0.0), "形状", shape);
        let source = graph.to_source();
        let restored = ArchitectureGraph::from_source(&source);
        assert_eq!(
            restored.node(id).unwrap().shape,
            shape,
            "{} 源码往返失败：{source}",
            shape.label()
        );
    }
}

#[test]
fn decorative_glyphs_roundtrip_through_source() {
    use crate::ShapeGlyph as G;
    let all = [
        G::Rect { round: 30 },
        G::Ellipse { ring: true, heavy: false },
        G::Ellipse { ring: false, heavy: true },
        G::Polygon { sides: 6, rot: 0, skew: 0 },
        G::Polygon { sides: 4, rot: 0, skew: 1 },
        G::Polygon { sides: 3, rot: 0, skew: 3 },
        G::Star { points: 5, inner: 45, rot: -90 },
        G::Gear { teeth: 12, inner: 70 },
        G::Flower { petals: 6 },
        G::Heart, G::Moon, G::Drop, G::Shield, G::Lightning, G::Cross, G::Plus,
        G::Chevron, G::Crown, G::Wave, G::SWave, G::Cloud,
        G::Callout { round: true }, G::DoubleRect { round: 10 },
        G::Grid { kind: 1 }, G::Pie { half: true }, G::Note,
        G::Tape, G::Predefined, G::Subprocess, G::Person, G::PersonRound,
        G::YesOval, G::Cylinder, G::CurvedSides, G::CircleTail, G::CylinderH,
        G::Tag, G::DoubleLine, G::PentagonDown, G::ArrowRight, G::DocLines,
        G::Arc, G::Brace { left: true }, G::Brace { left: false },
        // UML 图形符号
        G::UmlClass, G::UmlInterface, G::UmlEnum, G::UmlPackage, G::UmlComponent, G::UmlNode,
        G::UmlAggregation, G::UmlComposition, G::UmlGeneralization, G::UmlDependency,
        G::UmlActor, G::UmlLifeline, G::UmlActivation, G::UmlMessage, G::UmlUseCase,
        G::UmlStart, G::UmlEnd, G::UmlDecision, G::UmlFork, G::UmlNote,
        G::UmlSwimlane, G::UmlPool,
        G::UmlState, G::UmlChoice, G::UmlHistory, G::UmlDeepHistory,
        G::UmlBoundary, G::UmlControl, G::UmlEntity, G::UmlDestroy, G::UmlSelfMessage,
        G::UmlPort, G::UmlProvidedInterface, G::UmlRequiredInterface,
        G::UmlArtifact, G::UmlDevice, G::UmlExecutionEnv,
        G::UmlInstance, G::UmlDatatype, G::UmlSignal, G::UmlObject, G::UmlInterrupt,
        G::UmlMerge, G::UmlJoin, G::UmlSendSignal, G::UmlAcceptEvent, G::UmlSystemBoundary,
    ];
    for (i, glyph) in all.into_iter().enumerate() {
        let mut graph = ArchitectureGraph::new();
        let id = graph.add_node(vec2(i as f32 * 200.0, 0.0), "图形", NodeShape::Rounded);
        if let Some(node) = graph.node_mut(id) {
            node.glyph = Some(glyph);
        }
        let source = graph.to_source();
        let restored = ArchitectureGraph::from_source(&source);
        assert_eq!(
            restored.node(id).unwrap().glyph,
            Some(glyph),
            "glyph {:?} 源码往返失败：{source}",
            glyph
        );
    }
}

#[test]
fn polygon_shapes_hit_by_real_outline() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(100.0, 100.0), "三角形", NodeShape::Triangle);
    let node = graph.node(id).unwrap();
    assert!(node.contains(vec2(184.0, 160.0)), "底边中点应命中");
    assert!(!node.contains(vec2(110.0, 110.0)), "左上空白处不应命中");
}

#[test]
fn drag_ghost_animation_eases_and_lifts() {
    use crate::ShapeGlyph;
    let mut canvas = ArchitectureCanvas::default();
    canvas.ghost = Some(crate::NodeGhost {
        shape: NodeShape::Rounded,
        glyph: Some(ShapeGlyph::Star { points: 5, inner: 45, rot: -90 }),
        size: vec2(120.0, 84.0),
        style: Default::default(),
    });

    // 第一帧：位置直接落在指针上，抬起从 0 开始。
    canvas.update_ghost_anim(Some(pos2(300.0, 200.0)), 0.016, 1.0);
    assert_eq!(canvas.ghost_eased_pos, Some(pos2(300.0, 200.0)));
    assert!(canvas.ghost_lift > 0.0 && canvas.ghost_lift < 1.0);

    // 指针跳到新位置：缓动位置应在旧值与新值之间，而不是瞬间吸附。
    canvas.update_ghost_anim(Some(pos2(500.0, 200.0)), 0.016, 1.016);
    let eased = canvas.ghost_eased_pos.unwrap();
    assert!(eased.x > 300.0 && eased.x < 500.0, "位置应缓动，实际 {eased:?}");

    // 足够时间后抬起进度到顶，松手清 ghost 会重置。
    for _ in 0..30 {
        canvas.update_ghost_anim(Some(pos2(500.0, 200.0)), 0.016, 1.1);
    }
    assert_eq!(canvas.ghost_lift, 1.0);
    canvas.note_drop(pos2(500.0, 200.0), 2.0);
    assert_eq!(canvas.drop_ripples.len(), 1);
    canvas.ghost = None;
    canvas.update_ghost_anim(None, 0.016, 2.1);
    assert_eq!(canvas.ghost_eased_pos, None);
    assert_eq!(canvas.ghost_lift, 0.0);
    // 涟漪过期后清理。
    canvas.update_ghost_anim(None, 0.016, 3.0);
    assert!(canvas.drop_ripples.is_empty());
}

#[test]
fn mermaid_roundtrip_keeps_nodes_and_edges() {
    let graph = ArchitectureGraph::sample();
    let mermaid = graph.to_mermaid();
    assert!(mermaid.starts_with("flowchart LR"), "{mermaid}");
    let restored = ArchitectureGraph::from_mermaid(&mermaid);
    assert_eq!(restored.node_count(), graph.node_count());
    assert_eq!(restored.edge_count(), graph.edge_count());
    assert!(
        restored
            .nodes()
            .any(|(_, n)| n.text == "客户端" && n.shape == NodeShape::Rounded)
    );
}

#[test]
fn templates_build_valid_graphs() {
    for template in TemplateKind::all() {
        let graph = ArchitectureGraph::from_source(template.source());
        if template == TemplateKind::Blank {
            assert_eq!(graph.node_count(), 0, "{}", template.label());
        } else {
            assert!(graph.node_count() >= 5, "{}", template.label());
            assert!(graph.edge_count() >= 3, "{}", template.label());
        }
    }
}

#[test]
fn apply_template_can_be_undone() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    canvas.apply_template(&mut graph, TemplateKind::Flow);
    assert!(graph.node_count() >= 6);
    assert!(canvas.undo(&mut graph));
    assert_eq!(graph.node_count(), 0);
}

#[test]
fn preset_drop_uses_world_landing_point() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    let size = vec2(160.0, 60.0);
    let landing = vec2(320.0, 180.0);
    let id = canvas.add_preset_at(
        &mut graph,
        landing,
        "拖入节点",
        NodeShape::Rounded,
        size,
        NodeStyleOverride::default(),
        None,
    );
    let node = graph.node(id).unwrap();
    assert!((node.center() - landing).length() < 0.01);
    assert_eq!(canvas.take_rename_request(), Some(id));
}

#[test]
fn preset_insert_requests_rename() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    let id = canvas.add_preset_node(
        &mut graph,
        "判断",
        NodeShape::Diamond,
        vec2(150.0, 90.0),
        NodeStyleOverride::default(),
        None,
    );
    assert_eq!(canvas.take_rename_request(), Some(id));
    assert_eq!(canvas.take_rename_request(), None);
}

#[test]
fn bezier_control_point_leaves_from_chosen_side() {
    let from = pos2(100.0, 100.0);
    let to = pos2(300.0, 100.0);
    let pts = bezier_points(from, to, AnchorSide::Right);
    assert_eq!(pts[0], from);
    assert_eq!(pts[2], to);
    assert!(pts[1].x > from.x, "从右侧锚点拉线要先向右离开节点");

    let pts = bezier_points(from, to, AnchorSide::Top);
    assert!(pts[1].y < from.y, "从顶部锚点拉线要先向上离开节点");
}

#[test]
fn json_export_includes_structure_and_layer_state() {
    let mut graph = ArchitectureGraph::sample();
    let id = graph.nodes().next().unwrap().0;
    if let Some(node) = graph.node_mut(id) {
        node.style.z_order = Some(7);
        node.style.lock_flags = Some(1 << 11);
    }
    let json = graph.to_json();
    assert!(json.contains("\"version\": 1"));
    assert!(json.contains("\"nodes\": ["));
    assert!(json.contains("\"edges\": ["));
    assert!(json.contains("\"groups\": ["));
    assert!(json.contains("\"frames\": ["));
    assert!(json.contains("\"zOrder\":7"));
    assert!(json.contains("\"lockFlags\":2048"));
}

#[test]
fn bpmn_icon_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    let id = canvas.add_bpmn_preset_node(
        &mut graph,
        "开始事件",
        NodeShape::Rounded,
        vec2(120.0, 96.0),
        NodeStyleOverride::default(),
        "start-event",
    );
    assert_eq!(graph.node(id).unwrap().bpmn.as_deref(), Some("start-event"));

    let source = graph.to_source();
    assert!(source.contains("@bpmn n0 start-event"), "源码应含 @bpmn 行: {source}");

    let restored = ArchitectureGraph::from_source(&source);
    let restored_node = restored.nodes().next().unwrap().1;
    assert_eq!(restored_node.bpmn.as_deref(), Some("start-event"));
    assert_eq!(restored_node.text, "开始事件");
}

#[test]
fn bpmn_node_degrades_to_plain_mermaid_node() {
    let mut graph = ArchitectureGraph::new();
    let mut canvas = ArchitectureCanvas::default();
    canvas.add_bpmn_preset_node(
        &mut graph,
        "网关",
        NodeShape::Rounded,
        vec2(120.0, 96.0),
        NodeStyleOverride::default(),
        "gateway",
    );
    let mermaid = graph.to_mermaid();
    // BPMN 节点导出为普通圆角节点，label 保留；不塞图标信息。
    assert!(mermaid.contains("网关"), "mermaid 应含标签: {mermaid}");
    assert!(!mermaid.contains("gateway"), "mermaid 不应含图标 key: {mermaid}");
    // 导入回来是普通节点（无 bpmn 标记），符合「兼容 mermaid 就行」。
    let back = ArchitectureGraph::from_mermaid(&mermaid);
    assert_eq!(back.node_count(), 1);
    assert!(back.nodes().next().unwrap().1.bpmn.is_none());
}

#[test]
fn node_without_bpmn_has_none_field() {
    let graph = ArchitectureGraph::from_source("@node n0 0 0 100 40 rounded 普通节点");
    assert!(graph.nodes().next().unwrap().1.bpmn.is_none());
}
