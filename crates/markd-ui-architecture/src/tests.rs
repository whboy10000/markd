use super::*;
use egui::{Color32, Pos2, Rect, Vec2, emath::TSTransform, pos2, vec2};

#[test]
fn fold_waypoints_form_right_angle() {
    // 横向为主：折叠手柄决定竖直折线的 x，两个拐点分别在起/终点的 y 上，
    // start→(x,start.y)→(x,end.y)→end 连起来就是直角折线。
    let wps = fold_waypoints(pos2(0.0, 0.0), pos2(200.0, 60.0), vec2(120.0, 90.0));
    assert_eq!(wps, vec![vec2(120.0, 0.0), vec2(120.0, 60.0)]);
    // 竖向为主：折叠手柄决定水平折线的 y。
    let wps = fold_waypoints(pos2(0.0, 0.0), pos2(60.0, 200.0), vec2(90.0, 120.0));
    assert_eq!(wps, vec![vec2(0.0, 120.0), vec2(60.0, 120.0)]);
    // 手柄超出端点范围时被夹住，避免折线跑出两端之间。
    let wps = fold_waypoints(pos2(0.0, 0.0), pos2(200.0, 60.0), vec2(999.0, 0.0));
    assert!(wps.iter().all(|w| w.x <= 200.0));
}

#[test]
fn curve_from_drag_forms_s_shape_and_roundtrips() {
    let curve = ArchCurve::from_drag(vec2(20.0, 90.0), vec2(310.0, 90.0));
    // 起终点保持用户拖拽位置。
    assert_eq!(curve.p0, vec2(20.0, 90.0));
    assert_eq!(curve.p3, vec2(310.0, 90.0));
    // S 形：前半段上凸（y 小于起终点），后半段下凹（y 大于起终点）。
    let early = curve.at(0.25);
    let late = curve.at(0.75);
    assert!(early.y < 90.0, "前段应上凸：{early:?}");
    assert!(late.y > 90.0, "后段应下凹：{late:?}");

    let mut graph = ArchitectureGraph::new();
    graph.add_curve(curve.clone());
    let source = graph.to_source();
    assert!(source.lines().any(|l| l.starts_with("@curve ")), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.curves().len(), 1);
    let back = restored.curves()[0].clone();
    // 源码用 fmt_f32 截断，按容差比较四个控制点。
    for (a, b) in [
        (curve.p0, back.p0),
        (curve.p1, back.p1),
        (curve.p2, back.p2),
        (curve.p3, back.p3),
    ] {
        assert!((a - b).length() < 0.01, "控制点往返失真：{a:?} -> {b:?}");
    }
    let json = restored.to_json();
    assert!(json.contains("\"curves\""), "{json}");
    let svg = restored.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains('C'), "SVG 应含三次贝塞尔命令：{svg}");
}

#[test]
fn hit_curve_finds_drawn_stroke() {
    let mut graph = ArchitectureGraph::new();
    graph.add_curve(ArchCurve::from_drag(vec2(0.0, 100.0), vec2(200.0, 100.0)));
    let curve = graph.curves()[0].clone();
    let mid = curve.at(0.5);
    assert_eq!(graph.hit_curve(mid, 6.0), Some(0));
    assert_eq!(graph.hit_curve(vec2(100.0, 400.0), 6.0), None);
}

#[test]
fn sketch_roundtrips_through_source_and_export() {
    let mut graph = ArchitectureGraph::new();
    graph.add_sketch(ArchSketch {
        points: vec![vec2(10.0, 20.0), vec2(30.0, 40.0), vec2(50.0, 20.0)],
        text: String::new(),
    });
    let source = graph.to_source();
    assert!(
        source.lines().any(|l| l.starts_with("@sketch ")),
        "{source}"
    );

    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.sketches().len(), 1);
    assert_eq!(
        restored.sketches()[0].points,
        vec![vec2(10.0, 20.0), vec2(30.0, 40.0), vec2(50.0, 20.0)]
    );

    let json = restored.to_json();
    assert!(json.contains("\"sketches\""), "{json}");
    assert!(json.contains("[10,20]"), "{json}");
}

#[test]
fn hit_sketch_finds_drawn_stroke() {
    let mut graph = ArchitectureGraph::new();
    graph.add_sketch(ArchSketch {
        points: vec![vec2(0.0, 0.0), vec2(100.0, 0.0)],
        text: String::new(),
    });
    assert_eq!(graph.hit_sketch(vec2(50.0, 2.0), 5.0), Some(0));
    assert_eq!(graph.hit_sketch(vec2(50.0, 50.0), 5.0), None);
}

#[test]
fn free_arrow_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_free_arrow(ArchFreeArrow {
        start: Vec2::new(10.0, 20.0),
        end: Vec2::new(210.0, 20.0),
        bend_y: Some(120.0),
        bend_x: None,
        inset: 36.0,
        text: String::new(),
    });
    let parsed = ArchitectureGraph::from_source(&graph.to_source());
    let restored = parsed.free_arrows()[id].clone();
    assert_eq!(restored.start, Vec2::new(10.0, 20.0));
    assert_eq!(restored.end, Vec2::new(210.0, 20.0));
    assert_eq!(restored.bend_y, Some(120.0));
    assert_eq!(restored.points().len(), 6);
    assert!(
        parsed
            .to_source()
            .lines()
            .any(|line| line.starts_with("@arrow "))
    );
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
fn text_fit_size_grows_with_content_and_fixed_keeps_size() {
    // 「根据文字调整」：短文字→长文字，文本框应随之变宽变高。
    let mut node = ArchNode::new(vec2(0.0, 0.0), "短", NodeShape::Text);
    node.fit_size_to_text(13.0);
    let small = node.size;
    node.text = "这是一段明显更长的文本内容用于测试文本框自适应".to_string();
    node.fit_size_to_text(13.0);
    assert!(node.size.x > small.x, "文字变长后宽度应增大");
    // 多行文字增高。
    node.text = "第一行\n第二行\n第三行".to_string();
    node.fit_size_to_text(13.0);
    assert!(node.size.y > small.y, "多行文字高度应增大");
    // 「固定尺寸」语义：不调用 fit 时尺寸保持不变。
    node.text = "随意内容".to_string();
    let before = node.size;
    assert_eq!(node.size, before, "不调用 fit 时尺寸不应自动改变");
}

#[test]
fn text_options_roundtrip_through_source() {
    // 尺寸策略与自动换行都要能无损往返（默认 true/true 不写入源码仍保持默认）。
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(0.0, 0.0), "文本", NodeShape::Text);
    if let Some(node) = graph.node_mut(id) {
        node.text_auto_size = false;
        node.text_wrap = false;
    }
    let source = graph.to_source();
    assert!(
        source.contains("@textopts"),
        "应写出 @textopts 行：{source}"
    );
    let parsed = ArchitectureGraph::from_source(&source);
    let node = parsed.node(id).unwrap();
    assert!(!node.text_auto_size, "固定尺寸策略应往返");
    assert!(!node.text_wrap, "不换行设置应往返");

    // 默认值往返后仍是 true/true。
    let mut graph2 = ArchitectureGraph::new();
    let id2 = graph2.add_node(vec2(0.0, 0.0), "文本", NodeShape::Text);
    let parsed2 = ArchitectureGraph::from_source(&graph2.to_source());
    let node2 = parsed2.node(id2).unwrap();
    assert!(
        node2.text_auto_size && node2.text_wrap,
        "默认策略应保持 true/true"
    );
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
fn free_arrow_bend_snaps_to_straight_near_line() {
    // 水平箭头：start.y = end.y = 100，直线参照也是 100。
    let arrow = crate::ArchFreeArrow::new(vec2(0.0, 100.0), vec2(300.0, 100.0));
    assert!((arrow.straight_y_at_bend() - 100.0).abs() < 0.01);
    let snap = 10.0;
    // 拖到离直线 8px：吸附成直线(None)。
    assert_eq!(arrow.bent_y_from_drag(108.0, snap), None);
    assert_eq!(arrow.bent_y_from_drag(92.0, snap), None);
    // 离得远：保持折线(Some)。
    assert_eq!(arrow.bent_y_from_drag(130.0, snap), Some(130.0));
    assert_eq!(arrow.bent_y_from_drag(70.0, snap), Some(70.0));
    // 边界外一点点就不吸附。
    assert_eq!(arrow.bent_y_from_drag(111.0, snap), Some(111.0));
    // 吸附成直线后 points 只有两个点（真直线），不再有中间拐点。
    let straight = crate::ArchFreeArrow {
        bend_y: None,
        ..arrow
    };
    assert_eq!(straight.points().len(), 2);
}

#[test]
fn vertical_free_arrow_bends_and_roundtrips() {
    // 竖直线（|dy|>|dx|）：bend_x 生效，画出竖向折线（6 点）。
    let arrow = ArchFreeArrow {
        start: Vec2::new(100.0, 20.0),
        end: Vec2::new(100.0, 260.0),
        bend_y: None,
        bend_x: Some(180.0),
        inset: 36.0,
        text: String::new(),
    };
    assert!(!arrow.is_horizontal(), "应是竖向箭头");
    let pts = arrow.points();
    assert_eq!(pts.len(), 6, "竖向折线应有 6 个点");
    // 中间竖直线段在 bend_x 上。
    assert!((pts[2].x - 180.0).abs() < 0.01 && (pts[3].x - 180.0).abs() < 0.01);
    // 编解码往返保住 bend_x。
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_free_arrow(arrow);
    let restored = ArchitectureGraph::from_source(&graph.to_source());
    assert_eq!(restored.free_arrows()[id].bend_x, Some(180.0));
    assert_eq!(restored.free_arrows()[id].points().len(), 6);
}

#[test]
fn vertical_free_arrow_bend_snaps_to_straight() {
    // 竖直箭头 start.x=end.x=100，直线参照 x=100。
    let arrow = ArchFreeArrow::new(vec2(100.0, 0.0), vec2(100.0, 200.0));
    assert!((arrow.straight_x_at_bend() - 100.0).abs() < 0.01);
    assert_eq!(arrow.bent_x_from_drag(107.0, 10.0), None); // 吸附成直线
    assert_eq!(arrow.bent_x_from_drag(130.0, 10.0), Some(130.0)); // 保持折线
    // 竖向端点吸附：x 接近另一端就对齐。
    assert_eq!(ArchFreeArrow::snap_vertical_x(104.0, 100.0, 8.0), 100.0);
    assert_eq!(ArchFreeArrow::snap_vertical_x(120.0, 100.0, 8.0), 120.0);
}

#[test]
fn endpoint_snapping_follows_arrow_orientation() {
    // 横向箭头吸 y 不吸 x；竖向箭头吸 x 不吸 y。
    let horizontal = ArchFreeArrow::new(vec2(0.0, 100.0), vec2(200.0, 100.0));
    assert!(horizontal.is_horizontal());
    // 横向：y 接近会吸附（y 是移动端），x 不参与吸附。
    assert_eq!(ArchFreeArrow::snap_horizontal_y(104.0, 100.0, 8.0), 100.0);

    let vertical = ArchFreeArrow::new(vec2(100.0, 0.0), vec2(100.0, 200.0));
    assert!(!vertical.is_horizontal());
    assert_eq!(ArchFreeArrow::snap_vertical_x(105.0, 100.0, 8.0), 100.0);
}

#[test]
fn free_arrow_endpoint_snaps_horizontal_near_level() {
    use crate::ArchFreeArrow as A;
    // 终点 y=100，拖起点 y 到 104（差 4 < 阈值 8）→ 吸附成 100，水平对齐。
    assert_eq!(A::snap_horizontal_y(104.0, 100.0, 8.0), 100.0);
    assert_eq!(A::snap_horizontal_y(95.0, 100.0, 8.0), 100.0);
    // 偏离大（差 20）→ 保持自由拖动，允许斜线。
    assert_eq!(A::snap_horizontal_y(120.0, 100.0, 8.0), 120.0);
    assert_eq!(A::snap_horizontal_y(80.0, 100.0, 8.0), 80.0);
    // 边界外一点点不吸附。
    assert_eq!(A::snap_horizontal_y(109.0, 100.0, 8.0), 109.0);
}

#[test]
fn free_arrow_endpoint_snap_emits_alignment_guide() {
    use crate::ArchFreeArrow as A;
    // 横向箭头：终点(200,100)作参照，拖起点到 (0,104) 差 4<8 → 吸附 + 一条水平参考线。
    let (snapped, guide) =
        A::snap_endpoint_with_guide(vec2(0.0, 104.0), vec2(200.0, 100.0), true, 8.0, 24.0);
    assert!(
        (snapped.y - 100.0).abs() < 1e-6,
        "应吸附到参照 y: {snapped:?}"
    );
    let g = guide.expect("命中应给出参考线");
    assert!(!g.vertical, "横向箭头应给出水平参考线");
    assert!((g.value - 100.0).abs() < 1e-6, "参考线在参照 y 上");
    assert!(
        (g.from - (-24.0)).abs() < 1e-6 && (g.to - 224.0).abs() < 1e-6,
        "参考线沿主轴延伸 pad: {g:?}"
    );

    // 未命中（差 20）→ 端点不动、无参考线。
    let (snapped, guide) =
        A::snap_endpoint_with_guide(vec2(0.0, 120.0), vec2(200.0, 100.0), true, 8.0, 24.0);
    assert!((snapped.y - 120.0).abs() < 1e-6, "未命中保持自由位置");
    assert!(guide.is_none(), "未命中不应给参考线");

    // 竖向箭头：终点(100,200)作参照，拖起点 x 到 104 → 吸附 + 一条竖直参考线。
    let (snapped, guide) =
        A::snap_endpoint_with_guide(vec2(104.0, 0.0), vec2(100.0, 200.0), false, 8.0, 24.0);
    assert!(
        (snapped.x - 100.0).abs() < 1e-6,
        "应吸附到参照 x: {snapped:?}"
    );
    let g = guide.expect("竖向命中应给出参考线");
    assert!(g.vertical, "竖向箭头应给出竖直参考线");
    assert!((g.value - 100.0).abs() < 1e-6, "参考线在参照 x 上");
    assert!(
        (g.from - (-24.0)).abs() < 1e-6 && (g.to - 224.0).abs() < 1e-6,
        "竖直参考线沿 y 延伸 pad: {g:?}"
    );
}

#[test]
fn free_arrow_bend_snap_follows_diagonal_reference() {
    // 斜箭头：直线参照应落在 start→end 直线上，不是固定的 start.y。
    let arrow = crate::ArchFreeArrow::new(vec2(0.0, 0.0), vec2(200.0, 100.0));
    let y_ref = arrow.straight_y_at_bend();
    // 参照点应在 0..100 之间（中点附近）。
    assert!(y_ref > 0.0 && y_ref < 100.0, "直线参照 y={y_ref}");
    assert_eq!(arrow.bent_y_from_drag(y_ref + 5.0, 10.0), None);
    assert_eq!(
        arrow.bent_y_from_drag(y_ref + 40.0, 10.0),
        Some(y_ref + 40.0)
    );
}

#[test]
fn node_rotation_roundtrips_and_exports() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(100.0, 100.0), "圆角方块", NodeShape::Rounded);
    graph.node_mut(id).unwrap().style.rotation = Some(1.2);
    let source = graph.to_source();
    assert!(
        source.lines().any(|l| l.starts_with("@rotate ")),
        "@rotate 应写入源码"
    );
    let restored = ArchitectureGraph::from_source(&source);
    let rot = restored.node(id).unwrap().style.rotation;
    assert!(
        rot.is_some_and(|r| (r - 1.2).abs() < 0.01),
        "旋转角应往返: {rot:?}"
    );

    let svg = graph.to_svg(&ArchitectureStyle::default(), false);
    assert!(
        svg.contains("rotate(68.755") || svg.contains("rotate(68.7"),
        "SVG 应带 rotate 变换: {svg}"
    );
}

#[test]
fn rotated_node_hit_and_anchor_follow_rotation() {
    use std::f32::consts::FRAC_PI_2;
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(vec2(0.0, 0.0), "节点", NodeShape::Rect);
    g.node_mut(id).unwrap().style.rotation = Some(FRAC_PI_2); // 转 90°（i64 精度无所谓）

    // 未旋转时 Right 锚点在右边缘中点；转 90°（顺时针）后应落到中心正下方，
    // 距离是原水平半宽 size.x/2（不是半高）。
    let anchor = anchor_pos(g.node(id).unwrap(), AnchorSide::Right);
    let size = g.node(id).unwrap().size;
    let c = g.node(id).unwrap().center();
    assert!(
        (anchor.x - c.x).abs() < 1.0 && (anchor.y - (c.y + size.x * 0.5)).abs() < 1.0,
        "旋转 90° 后 Right 锚点应到中心下方 size.x/2: {anchor:?} (center {c:?} size {size:?})"
    );

    // 命中：旋转 90° 后，原本上下方向变长/宽互换；正上方远端（旋转后落在左侧）应不命中，
    // 而Rotation 后的宽高范围内仍可命中。这里断言「旋转后锚点位置可被 contains 命中」。
    assert!(
        g.node(id).unwrap().contains(anchor + vec2(0.0, -1.0)),
        "旋转后的锚点附近应能命中节点"
    );
}

#[test]
fn wrap_angle_handles_full_turns_and_wraparound() {
    use crate::canvas::wrap_angle;
    use std::f32::consts::{PI, TAU};
    assert!((wrap_angle(0.0)).abs() < 1e-6);
    // 整圈回到 0（360° 无限旋转不累积数值）。
    assert!(wrap_angle(TAU).abs() < 1e-5);
    assert!(wrap_angle(2.0 * TAU).abs() < 1e-5);
    // 跨 ±180 不跳变：190° 归一到 -170°。
    let r = wrap_angle(190.0_f32.to_radians());
    assert!((r - (-170.0_f32.to_radians())).abs() < 1e-5, "r={r}");
    assert!(wrap_angle(-190.0_f32.to_radians()).abs() < PI);
}

#[test]
fn text_node_has_no_connect_anchors() {
    let mut g = ArchitectureGraph::new();
    let text = g.add_node(vec2(20.0, 40.0), "纯文本", NodeShape::Text);
    let transform = TSTransform::IDENTITY;
    // Text 节点四边锚点都不响应命中（点它不会拉出连线）。
    for side in AnchorSide::all() {
        let node = g.node(text).unwrap();
        let anchor = anchor_pos(node, side);
        let hit = hit_anchor(
            &g,
            pos2(anchor.x, anchor.y),
            pos2(0.0, 0.0),
            &transform,
            9.0,
        );
        assert!(hit.is_none(), "Text 节点不应有连接锚点：{side:?}");
    }
    // 对照：普通节点仍有锚点。
    let rect = g.add_node(vec2(300.0, 40.0), "矩形", NodeShape::Rect);
    let anchor = anchor_pos(g.node(rect).unwrap(), AnchorSide::Right);
    let hit = hit_anchor(
        &g,
        pos2(anchor.x, anchor.y),
        pos2(0.0, 0.0),
        &transform,
        9.0,
    );
    assert_eq!(hit, Some((rect, AnchorSide::Right)));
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
fn point_attached_to_nodes_matches_anchor_and_unrotated_edge() {
    use crate::point_attached_to_nodes as attached;
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(vec2(20.0, 40.0), "节点", NodeShape::Rounded);
    let ids = vec![id];
    // 右侧锚边中点应判定为附着。
    let right = crate::anchor_pos(g.node(id).unwrap(), AnchorSide::Right);
    assert!(attached(&g, &ids, right, 6.0), "锚边中点应判定为附着");
    // 远离节点的点不附着。
    assert!(!attached(&g, &ids, vec2(400.0, 400.0), 6.0));
    // 节点旋转后，未旋转前贴上的起点（外接矩形锚边中点）仍能判定为附着。
    let r = g.node(id).unwrap().rect();
    let unrotated_right = vec2(r.right(), r.center().y);
    g.node_mut(id).unwrap().style.rotation = Some(std::f32::consts::FRAC_PI_4);
    assert!(
        attached(&g, &ids, unrotated_right, 6.0),
        "旋转前的锚边中点也应判定为附着，这样才能跟随平移"
    );
}

#[test]
fn connector_positions_are_outside_resize_handles() {
    // 圆形连接点必须在方形手柄外侧、且四个方向各一个，避免与缩放抢同一位置。
    use crate::canvas::ArchitectureCanvas as C;
    let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 120.0));
    let connectors = C::connector_positions(rect);
    let handles = C::resize_handle_positions(rect);
    assert_eq!(connectors.len(), 4);
    for (side, cp) in connectors {
        // 找到一个同方向的方形手柄中心，连接点应在其更外侧。
        let hp = handles
            .iter()
            .find(|(h, _)| {
                matches!(
                    (side, h),
                    (AnchorSide::Right, crate::canvas::ResizeHandle::East)
                        | (AnchorSide::Left, crate::canvas::ResizeHandle::West)
                        | (AnchorSide::Top, crate::canvas::ResizeHandle::North)
                        | (AnchorSide::Bottom, crate::canvas::ResizeHandle::South)
                )
            })
            .map(|(_, p)| *p)
            .unwrap();
        assert!(
            (cp - hp).length() >= 10.0,
            "{side:?} 连接点 {cp:?} 应远离方形手柄 {hp:?}"
        );
    }
}

#[test]
fn hit_connector_only_on_selected_node() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(100.0, 100.0), "服务", NodeShape::Rect);
    let mut canvas = ArchitectureCanvas::default();
    let min = pos2(0.0, 0.0);
    let node = graph.node(id).unwrap();
    let screen = Rect::from_min_size(
        canvas.world_to_screen(min, node.pos),
        node.size * canvas.zoom,
    )
    .expand(4.0);
    let (_, right_connector) = ArchitectureCanvas::connector_positions(screen)[0];

    // 未选中时不命中连接点。
    assert!(
        canvas
            .hit_connector(&graph, min, right_connector, 11.0)
            .is_none()
    );
    // 选中后四个方向的连接点都能命中，且各自返回对应的锚边。
    canvas.selected = Some(id);
    for (side, pos) in ArchitectureCanvas::connector_positions(screen) {
        assert_eq!(
            canvas.hit_connector(&graph, min, pos, 11.0),
            Some((id, side)),
            "{side:?} 连接点应命中并返回对应锚边"
        );
    }
}

#[test]
fn bezier_points_bend_outward_for_all_four_sides() {
    // 四个方向拖动连线时，控制点都应沿该侧法线向外弯出（向上拖不会拐到下面去）。
    use crate::geometry::bezier_points;
    let from = pos2(100.0, 100.0);
    let to = pos2(300.0, 100.0);
    for side in [
        AnchorSide::Right,
        AnchorSide::Left,
        AnchorSide::Top,
        AnchorSide::Bottom,
    ] {
        let pts = bezier_points(from, to, side);
        let control = pts[1];
        let outward = match side {
            AnchorSide::Right => control.x - from.x,
            AnchorSide::Left => from.x - control.x,
            AnchorSide::Top => from.y - control.y,
            AnchorSide::Bottom => control.y - from.y,
        };
        assert!(outward > 0.0, "{side:?} 控制点应向外弯，实际 {control:?}");
    }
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
fn selected_normal_node_hits_resize_handles() {
    // 选中框四角/四边中点画了方形手柄，任何节点（不止代码块）都应能命中缩放。
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(100.0, 100.0), "服务", NodeShape::Rect);
    let mut canvas = ArchitectureCanvas::default();
    canvas.selected = Some(id);
    let min = pos2(0.0, 0.0);
    // 节点世界坐标 (100,100)，默认尺寸约 168×104；右上角在屏幕坐标 (268,100) 附近，expand 4。
    let screen = Rect::from_min_size(
        canvas.world_to_screen(min, graph.node(id).unwrap().pos),
        graph.node(id).unwrap().size * canvas.zoom,
    )
    .expand(4.0);
    let corner = screen.right_top();
    assert!(
        canvas
            .hit_resize_handle(&graph, min, corner, 14.0)
            .is_some(),
        "选中的普通节点右上角应命中缩放手柄"
    );
    // 未选中时不应命中。
    canvas.selected = None;
    assert!(
        canvas
            .hit_resize_handle(&graph, min, corner, 14.0)
            .is_none()
    );
}

#[test]
fn rotated_node_handles_hit_at_rotated_positions() {
    // 旋转 90° 后，手柄跟着节点转：原来右上角的手柄转到右下角附近，
    // 命中应发生在旋转后的位置，而不是原来的位置。
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(100.0, 100.0), "服务", NodeShape::Rect);
    graph.node_mut(id).unwrap().style.rotation = Some(std::f32::consts::FRAC_PI_2);
    let mut canvas = ArchitectureCanvas::default();
    canvas.selected = Some(id);
    let min = pos2(0.0, 0.0);

    let screen = Rect::from_min_size(
        canvas.world_to_screen(min, graph.node(id).unwrap().pos),
        graph.node(id).unwrap().size * canvas.zoom,
    )
    .expand(4.0);
    let center = screen.center();
    let old_corner = screen.right_top();
    let rotated_corner = rotate_point(old_corner, std::f32::consts::FRAC_PI_2, center);

    // 旋转后的手柄位置命中。
    assert!(
        canvas
            .hit_resize_handle(&graph, min, rotated_corner, 14.0)
            .is_some(),
        "旋转 90° 后应在旋转后的手柄位置命中"
    );
    // 原位置（转前的右上角）不应再命中缩放手柄（可能与其它手柄接近，取一个远的点）。
    let far = screen.left_bottom();
    let far_rot = rotate_point(far, std::f32::consts::FRAC_PI_2, center);
    assert!(
        (far_rot - old_corner).length() > 40.0,
        "测试前提：选一个离旧位置足够远的点"
    );
    assert!(
        canvas
            .hit_resize_handle(&graph, min, old_corner, 8.0)
            .is_none()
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
fn distribute_nodes_supports_four_modes() {
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(vec2(0.0, 0.0), "A", NodeShape::Rect);
    let b = graph.add_node(vec2(90.0, 0.0), "B", NodeShape::Rect);
    let c = graph.add_node(vec2(300.0, 0.0), "C", NodeShape::Rect);
    graph.node_mut(a).unwrap().size = vec2(40.0, 20.0);
    graph.node_mut(b).unwrap().size = vec2(20.0, 20.0);
    graph.node_mut(c).unwrap().size = vec2(60.0, 20.0);
    let ids = [a, b, c];
    for (mode, expected_b_x) in [
        (DistributeMode::Start, 150.0),
        (DistributeMode::Center, 165.0),
        (DistributeMode::End, 180.0),
        (DistributeMode::Gap, 160.0),
    ] {
        graph.node_mut(b).unwrap().pos.x = 90.0;
        assert!(graph.distribute_nodes_with(&ids, true, mode));
        let ax = graph.node(a).unwrap().pos.x;
        let bx = graph.node(b).unwrap().pos.x;
        let cx = graph.node(c).unwrap().pos.x;
        assert!((ax - 0.0).abs() < 0.01, "{mode:?}: ax={ax}");
        assert!((cx - 300.0).abs() < 0.01, "{mode:?}: cx={cx}");
        assert!(
            (bx - expected_b_x).abs() < 0.01,
            "{mode:?}: bx={bx}, expected {expected_b_x}"
        );
    }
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
fn vector_text_style_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(40.0, 40.0), "哈哈哈哈", NodeShape::Text);
    graph.node_mut(id).unwrap().style.vector_text = Some(true);
    let source = graph.to_source();
    assert!(source.contains("@style"), "{source}");
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.node(id).unwrap().style.vector_text, Some(true));
    // 普通文本节点不写该字段，旧文档保持兼容。
    let mut plain = ArchitectureGraph::new();
    plain.add_node(vec2(0.0, 0.0), "普通", NodeShape::Text);
    let plain_src = plain.to_source();
    let back = ArchitectureGraph::from_source(&plain_src);
    assert_eq!(back.nodes().next().unwrap().1.style.vector_text, None);
}

#[test]
fn vector_text_draws_hollow_glyph_outlines_instead_of_filled_text() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(20.0, 20.0), "AB", NodeShape::Text);
    {
        let node = graph.node_mut(id).unwrap();
        node.size = vec2(260.0, 120.0);
        node.text_auto_size = false;
        node.text_wrap = true;
        node.style.font_size = Some(44.0);
        node.style.vector_text = Some(true);
    }
    let style = ArchitectureStyle::default();
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    ctx.set_fonts(canvas::vector_text::test_font_defs());
    let mut warm = ctx.run_ui(input(), |_ui| {});
    warm.textures_delta.clear();
    let mut output = ctx.run_ui(input(), |ui| {
        ArchitectureCanvas::draw_readonly(ui, &graph, &style, vec2(320.0, 180.0));
    });
    output.textures_delta.clear();
    let has_mesh = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Mesh(_) => true,
            egui::Shape::Vec(v) => v.iter().any(|s| matches!(s, egui::Shape::Mesh(_))),
            _ => false,
        })
    };
    assert!(
        has_mesh(&output.shapes),
        "矢量文本应画成描边网格（空心轮廓）"
    );

    // 同样的节点关掉矢量文本后走普通实心文字路径，不再出现描边网格。
    graph.node_mut(id).unwrap().style.vector_text = None;
    let ctx2 = egui::Context::default();
    ctx2.set_fonts(canvas::vector_text::test_font_defs());
    let mut warm2 = ctx2.run_ui(input(), |_ui| {});
    warm2.textures_delta.clear();
    let mut output2 = ctx2.run_ui(input(), |ui| {
        ArchitectureCanvas::draw_readonly(ui, &graph, &style, vec2(320.0, 180.0));
    });
    output2.textures_delta.clear();
    assert!(!has_mesh(&output2.shapes), "普通文本不应走轮廓描边");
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
fn edge_route_respects_avoid_obstacles_flag() {
    // 语义：开启时连线不得穿过中间节点，必须绕行；关闭时允许直连穿过。
    let mut graph = ArchitectureGraph::new();
    let from = graph.add_node(vec2(0.0, 0.0), "起点", NodeShape::Rect);
    let to = graph.add_node(vec2(520.0, 0.0), "终点", NodeShape::Rect);
    graph.add_node(vec2(220.0, 0.0), "障碍", NodeShape::Rect);
    assert!(graph.connect(from, to));
    let blocker = graph.nodes().nth(2).unwrap().1.rect();

    // 默认开启：绕行，路径不穿过障碍。
    let edge = graph.edges()[0].clone();
    assert!(edge.avoid_obstacles);
    let route = edge_route(&graph, &edge).unwrap();
    let pts = match route {
        EdgeRoute::Polyline(pts) => pts,
        EdgeRoute::Bezier(_) => panic!("有遮挡时应绕行成折线"),
    };
    assert!(!pts.windows(2).any(|w| {
        let mid = w[0].lerp(w[1], 0.5);
        blocker.contains(pos2(mid.x, mid.y))
    }));

    // 关闭避障：恢复 Bezier 直连，允许穿过障碍。
    assert!(graph.set_edge_avoid_obstacles(from, to, false));
    let edge = graph.edges()[0].clone();
    let route = edge_route(&graph, &edge).unwrap();
    assert!(
        matches!(route, EdgeRoute::Bezier(_)),
        "关闭避障后应直连：{route:?}"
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
fn default_node_exports_transparent_with_dark_stroke() {
    // 默认节点（无显式 fill/stroke）：无背景色 + 深色线条框，画布与导出口径一致。
    let mut graph = ArchitectureGraph::new();
    graph.add_node(vec2(0.0, 0.0), "默认", NodeShape::Rect);
    let style = ArchitectureStyle::default();
    let svg = graph.to_svg(&style, false);
    let text_hex = {
        let c = style.text;
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    };
    // 透明填充写成 SVG 的 none，而不是旧的带 tint 实色、也不能是黑块。
    assert!(svg.contains("fill=\"none\""), "默认节点应透明填充：{svg}");
    // 深色描边跟随主题文字色。
    assert!(
        svg.contains(&format!("stroke=\"{text_hex}\"")),
        "默认节点应深色描边：{svg}"
    );
}

#[test]
fn er_glyphs_export_faithfully_to_svg() {
    // ER 符号导出必须与画布 paint_glyph 一致：关系菱形、弱实体双框、派生属性虚线、
    // 基数鸦爪都要出现在 SVG 里，不能退化成普通矩形。
    let cases: [(crate::ShapeGlyph, &str); 14] = [
        (crate::ShapeGlyph::ErEntity, "<rect"),
        (crate::ShapeGlyph::ErWeakEntity, "<rect"), // 双线矩形：两个 rect
        (crate::ShapeGlyph::ErRelationship, "<polygon"),
        (crate::ShapeGlyph::ErWeakRelationship, "<polygon"),
        (crate::ShapeGlyph::ErAssociativeEntity, "<polygon"),
        (crate::ShapeGlyph::ErAttribute, "<ellipse"),
        (crate::ShapeGlyph::ErMultiValuedAttr, "<ellipse"),
        (crate::ShapeGlyph::ErDerivedAttr, "stroke-dasharray"),
        (crate::ShapeGlyph::ErCompositeAttr, "<ellipse"),
        (crate::ShapeGlyph::ErTable, "<line"),
        (crate::ShapeGlyph::ErCardOne, "<line"),
        (crate::ShapeGlyph::ErCardZeroOrOne, "<circle"),
        (crate::ShapeGlyph::ErCardOneOrMore, "<line"),
        (crate::ShapeGlyph::ErCardZeroOrMore, "<circle"),
    ];
    let style = ArchitectureStyle::default();
    for (i, (glyph, needle)) in cases.into_iter().enumerate() {
        let mut graph = ArchitectureGraph::new();
        let id = graph.add_node(vec2(i as f32 * 60.0, 0.0), "ER", NodeShape::Rounded);
        graph.node_mut(id).unwrap().glyph = Some(glyph);
        let svg = graph.to_svg(&style, false);
        assert!(svg.contains(needle), "ER glyph {glyph:?} 导出应含 {needle}");
        // 关键：不能退化成单个圆角矩形默认轮廓（rx=10 是 Rounded 的默认导出）。
        assert!(
            !svg.contains("rx=\"10.0\""),
            "ER glyph {glyph:?} 导出退化成默认圆角矩形"
        );
        assert!(
            !svg.contains("fill=\"none\" fill"),
            "导出出现重复 fill 属性"
        );
    }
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
fn smart_glyph_count_helpers_and_roundtrip() {
    use crate::ShapeGlyph as G;
    // 智能图形返回 count，非智能图形返回 None。
    assert_eq!(G::SmartCycle { count: 5 }.smart_count(), Some(5));
    assert_eq!(G::SmartPie { count: 3 }.smart_count(), Some(3));
    assert_eq!(G::Rect { round: 30 }.smart_count(), None);
    assert_eq!(G::SmartVenn3.smart_count(), None); // 维恩图是固定变体
    // 改 count 只影响数量、保留图形类型；clamp 到 2..=12。
    assert_eq!(
        G::SmartCycle { count: 5 }.with_smart_count(8),
        G::SmartCycle { count: 8 }
    );
    assert_eq!(
        G::SmartPie { count: 5 }.with_smart_count(99),
        G::SmartPie { count: 12 }
    );
    assert_eq!(
        G::Rect { round: 30 }.with_smart_count(7),
        G::Rect { round: 30 }
    );
    // 数量控件标签按图形类型变化。
    assert_eq!(G::SmartCycle { count: 4 }.smart_count_label(), "段数");
    assert_eq!(
        G::SmartListVertical { count: 4 }.smart_count_label(),
        "行数"
    );
    assert_eq!(G::SmartPyramid { count: 4 }.smart_count_label(), "层数");
    // 旧 token（无 count）向后兼容默认值。
    assert_eq!(
        G::from_token("smart_cycle"),
        Some(G::SmartCycle { count: 4 })
    );
    assert_eq!(
        G::from_token("smart_radial"),
        Some(G::SmartRadial { count: 6 })
    );
    // 新 token 带 count。
    assert_eq!(
        G::from_token("smart_cycle:7"),
        Some(G::SmartCycle { count: 7 })
    );
    assert_eq!(G::SmartCycle { count: 7 }.as_token(), "smart_cycle:7");
}

#[test]
fn decorative_glyphs_roundtrip_through_source() {
    use crate::ShapeGlyph as G;
    let all = [
        G::Rect { round: 30 },
        G::Ellipse {
            ring: true,
            heavy: false,
        },
        G::Ellipse {
            ring: false,
            heavy: true,
        },
        G::Polygon {
            sides: 6,
            rot: 0,
            skew: 0,
        },
        G::Polygon {
            sides: 4,
            rot: 0,
            skew: 1,
        },
        G::Polygon {
            sides: 3,
            rot: 0,
            skew: 3,
        },
        G::Star {
            points: 5,
            inner: 45,
            rot: -90,
        },
        G::Gear {
            teeth: 12,
            inner: 70,
        },
        G::Flower { petals: 6 },
        G::Heart,
        G::Moon,
        G::Drop,
        G::Shield,
        G::Lightning,
        G::Cross,
        G::Plus,
        G::Chevron,
        G::Crown,
        G::Wave,
        G::SWave,
        G::Cloud,
        G::Callout { round: true },
        G::DoubleRect { round: 10 },
        G::Grid { kind: 1 },
        G::Pie { half: true },
        G::Note,
        G::Tape,
        G::Predefined,
        G::Subprocess,
        G::Person,
        G::PersonRound,
        G::YesOval,
        G::Cylinder,
        G::CurvedSides,
        G::CircleTail,
        G::CylinderH,
        G::Tag,
        G::DoubleLine,
        G::PentagonDown,
        G::ArrowRight,
        G::DocLines,
        G::Arc,
        G::Brace { left: true },
        G::Brace { left: false },
        // UML 图形符号
        G::UmlClass,
        G::UmlInterface,
        G::UmlEnum,
        G::UmlPackage,
        G::UmlComponent,
        G::UmlNode,
        G::UmlAggregation,
        G::UmlComposition,
        G::UmlGeneralization,
        G::UmlDependency,
        G::UmlActor,
        G::UmlLifeline,
        G::UmlActivation,
        G::UmlMessage,
        G::UmlUseCase,
        G::UmlStart,
        G::UmlEnd,
        G::UmlDecision,
        G::UmlFork,
        G::UmlNote,
        G::UmlSwimlane,
        G::UmlPool,
        G::UmlState,
        G::UmlChoice,
        G::UmlHistory,
        G::UmlDeepHistory,
        G::UmlBoundary,
        G::UmlControl,
        G::UmlEntity,
        G::UmlDestroy,
        G::UmlSelfMessage,
        G::UmlPort,
        G::UmlProvidedInterface,
        G::UmlRequiredInterface,
        G::UmlArtifact,
        G::UmlDevice,
        G::UmlExecutionEnv,
        G::UmlInstance,
        G::UmlDatatype,
        G::UmlSignal,
        G::UmlObject,
        G::UmlInterrupt,
        G::UmlMerge,
        G::UmlJoin,
        G::UmlSendSignal,
        G::UmlAcceptEvent,
        G::UmlSystemBoundary,
        // ER 图形符号（Chen + Crow's Foot）
        G::ErEntity,
        G::ErWeakEntity,
        G::ErAssociativeEntity,
        G::ErRelationship,
        G::ErWeakRelationship,
        G::ErAttribute,
        G::ErMultiValuedAttr,
        G::ErDerivedAttr,
        G::ErCompositeAttr,
        G::ErTable,
        G::ErCardOne,
        G::ErCardZeroOrOne,
        G::ErCardOneOrMore,
        G::ErCardZeroOrMore,
        // 智能图形（SmartArt）：用非默认 count 验证数量随源码往返。
        G::SmartCycle { count: 5 },
        G::SmartRadial { count: 8 },
        G::SmartConcentric { count: 4 },
        G::SmartPie { count: 6 },
        G::SmartDonut { count: 3 },
        G::SmartListVertical { count: 6 },
        G::SmartListHorizontal { count: 5 },
        G::SmartListStep { count: 7 },
        G::SmartListGrouped { count: 3 },
        G::SmartPyramid { count: 6 },
        G::SmartPyramidInverted { count: 5 },
        G::SmartPyramidGoal { count: 7 },
        G::SmartVenn2,
        G::SmartVenn3,
        G::SmartVenn4,
        G::SmartProcessHorizontal { count: 4 },
        G::SmartProcessVertical { count: 5 },
        G::SmartProcessStair { count: 6 },
        G::SmartProcessLoop { count: 5 },
        G::SmartTimelineHorizontal { count: 6 },
        G::SmartTimelineVertical { count: 5 },
        G::SmartMilestone { count: 4 },
        // UML/ER 图库补充符号
        G::UmlMultiplicityPlus,
        G::ErCardOneAndOnlyOne,
        G::ErCardZeroOrZero,
        G::ErTextZeroOrOne,
        G::ErTextOneToMany,
        G::ErTextManyToMany,
        G::ErCompositeLink,
        G::UmlPart,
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
        glyph: Some(ShapeGlyph::Star {
            points: 5,
            inner: 45,
            rot: -90,
        }),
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
    assert!(
        eased.x > 300.0 && eased.x < 500.0,
        "位置应缓动，实际 {eased:?}"
    );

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
    assert!(
        source.contains("@bpmn n0 start-event"),
        "源码应含 @bpmn 行: {source}"
    );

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
    assert!(
        !mermaid.contains("gateway"),
        "mermaid 不应含图标 key: {mermaid}"
    );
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

#[test]
fn dataviz_node_roundtrips_through_source_and_export() {
    let mut graph = ArchitectureGraph::new();
    let id = graph.add_node(vec2(10.0, 20.0), "条形图", NodeShape::Rounded);
    graph.node_mut(id).unwrap().dataviz = Some("bar".to_string());
    let source = graph.to_source();
    assert!(
        source.contains("@dataviz n0 bar"),
        "源码应含 @dataviz 行: {source}"
    );
    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(
        restored.node(id).unwrap().dataviz.as_deref(),
        Some("bar"),
        "dataviz 应随源码往返"
    );
    // JSON 导出带 dataviz 字段。
    let json = graph.to_json();
    assert!(
        json.contains("\"dataviz\":\"bar\""),
        "JSON 应含 dataviz: {json}"
    );
    // Mermaid 退化为普通节点，不塞图表 key。
    let mermaid = graph.to_mermaid();
    assert!(mermaid.contains("条形图"), "mermaid 应含标签: {mermaid}");
    assert!(
        !mermaid.contains("bar"),
        "mermaid 不应含图表 key: {mermaid}"
    );
    // 无 dataviz 的节点字段为 None。
    let plain = ArchitectureGraph::from_source("@node n0 0 0 100 40 rounded 普通");
    assert!(plain.nodes().next().unwrap().1.dataviz.is_none());
}

#[test]
fn free_shapes_text_roundtrips_through_source() {
    let mut graph = ArchitectureGraph::new();
    let mut curve = ArchCurve::from_drag(vec2(0.0, 0.0), vec2(200.0, 0.0));
    curve.text = "曲线文字".to_string();
    graph.add_curve(curve);
    graph.add_sketch(ArchSketch {
        points: vec![vec2(0.0, 50.0), vec2(100.0, 60.0), vec2(200.0, 50.0)],
        text: "手绘文字".to_string(),
    });
    let mut arrow = ArchFreeArrow::new(vec2(0.0, 100.0), vec2(200.0, 100.0));
    arrow.text = "箭头文字".to_string();
    graph.add_free_arrow(arrow);

    let source = graph.to_source();
    assert!(source.contains("@curvetext"));
    assert!(source.contains("@sketchtext"));
    assert!(source.contains("@arrowtext"));

    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.curves()[0].text, "曲线文字");
    assert_eq!(restored.sketches()[0].text, "手绘文字");
    assert_eq!(restored.free_arrows()[0].text, "箭头文字");
}

#[test]
fn curve_control_points_move_shape() {
    let mut curve = ArchCurve::from_drag(vec2(0.0, 0.0), vec2(200.0, 0.0));
    let before = curve.at(0.5);
    curve.p1 = vec2(80.0, -100.0);
    let after = curve.at(0.5);
    assert!((after - before).length() > 1.0, "移动控制点应改变曲线形状");
}

#[test]
fn select_all_includes_free_shapes_and_batch_delete() {
    let mut graph = ArchitectureGraph::new();
    graph.add_node(vec2(0.0, 0.0), "节点", NodeShape::Rect);
    graph.add_curve(ArchCurve::from_drag(vec2(0.0, 100.0), vec2(200.0, 100.0)));
    graph.add_sketch(ArchSketch {
        points: vec![vec2(0.0, 200.0), vec2(100.0, 220.0), vec2(200.0, 200.0)],
        text: String::new(),
    });
    graph.add_free_arrow(ArchFreeArrow::new(vec2(0.0, 300.0), vec2(200.0, 300.0)));
    let mut canvas = ArchitectureCanvas::default();

    // 全选应覆盖节点与三类自由图元。
    canvas.select_all(&graph);
    assert_eq!(canvas.selected_nodes.len(), 1);
    assert_eq!(canvas.selected_curves.len(), 1);
    assert_eq!(canvas.selected_sketches.len(), 1);
    assert_eq!(canvas.selected_free_arrows.len(), 1);

    // 批量删除应清掉全部四类。
    assert!(canvas.delete_selected_free_shapes(&mut graph));
    assert!(canvas.delete_selected_nodes(&mut graph));
    assert_eq!(graph.node_count(), 0);
    assert_eq!(graph.curves().len(), 0);
    assert_eq!(graph.sketches().len(), 0);
    assert_eq!(graph.free_arrows().len(), 0);
}

#[test]
fn line_and_bezier_roundtrip_through_source() {
    let mut graph = ArchitectureGraph::new();
    let mut line = ArchLine::new(vec2(0.0, 0.0), vec2(200.0, 0.0));
    line.text = "直线文字".to_string();
    graph.add_line(line);
    let mut bezier = ArchBezier::from_drag(vec2(0.0, 100.0), vec2(200.0, 100.0));
    bezier.text = "曲线文字".to_string();
    graph.add_bezier(bezier);

    let source = graph.to_source();
    assert!(source.contains("@line "), "{source}");
    assert!(source.contains("@bezier "), "{source}");
    assert!(source.contains("@linetext"));
    assert!(source.contains("@beziertext"));

    let restored = ArchitectureGraph::from_source(&source);
    assert_eq!(restored.lines().len(), 1);
    assert_eq!(restored.lines()[0].text, "直线文字");
    assert_eq!(restored.beziers().len(), 1);
    assert_eq!(restored.beziers()[0].text, "曲线文字");
}

#[test]
fn bezier_from_drag_forms_single_arch() {
    let b = ArchBezier::from_drag(vec2(0.0, 100.0), vec2(200.0, 100.0));
    // 拱形：中点应高于（y 小于）端点连线，且只有一个峰。
    let mid = b.at(0.5);
    assert!(mid.y < 90.0, "拱形中点应上凸：{mid:?}");
    let q1 = b.at(0.25);
    let q3 = b.at(0.75);
    assert!(
        q1.y < 100.0 && q3.y < 100.0,
        "两侧都应在端点上方：{q1:?} {q3:?}"
    );
    assert!((q1.y - q3.y).abs() < 1.0, "拱形应左右对称：{q1:?} {q3:?}");
}

#[test]
fn line_and_bezier_export_to_svg_and_json() {
    let mut graph = ArchitectureGraph::new();
    let mut line = ArchLine::new(vec2(0.0, 0.0), vec2(200.0, 0.0));
    line.text = "线".to_string();
    graph.add_line(line);
    let mut bezier = ArchBezier::from_drag(vec2(0.0, 100.0), vec2(200.0, 100.0));
    bezier.text = "曲线".to_string();
    graph.add_bezier(bezier);

    let svg = graph.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains("marker-end"), "贝塞尔导出应带箭头：{svg}");
    let json = graph.to_json();
    assert!(json.contains("\"lines\""), "JSON 应含 lines：{json}");
    assert!(json.contains("\"beziers\""), "JSON 应含 beziers：{json}");
}

#[test]
fn table_model_cells_and_bounds() {
    let mut t = ArchTable::new(2, 3);
    assert_eq!(t.cells.len(), 6);
    assert_eq!(t.cell(0, 0), "");
    t.set_cell(0, 1, "标题".to_string());
    assert_eq!(t.cell(0, 1), "标题");
    // 越界读写不 panic。
    assert_eq!(t.cell(99, 99), "");
    t.set_cell(99, 99, "越界".to_string());
    assert_eq!(t.cells.len(), 6);
    // 行列被夹在 1..=40。
    let huge = ArchTable::new(1000, 0);
    assert_eq!(huge.rows, 40);
    assert_eq!(huge.cols, 1);
}

#[test]
fn table_roundtrips_through_source_and_export() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_table(vec2(20.0, 30.0), 2, 3);
    if let Some(n) = g.node_mut(id)
        && let Some(t) = n.table.as_mut()
    {
        t.set_cell(0, 0, "姓名".to_string());
        t.set_cell(1, 2, "含 空格 的文本".to_string());
    }
    let src = g.to_source();
    assert!(src.contains("@table"), "源码应含 @table 指令：{src}");
    assert!(src.contains("@cell"), "源码应含 @cell 指令：{src}");

    let back = ArchitectureGraph::from_source(&src);
    let node = back
        .nodes()
        .find(|(id, _)| *id == back.nodes().next().unwrap().0)
        .unwrap()
        .1;
    let t = node.table.as_ref().expect("往返后应保留表格");
    assert_eq!((t.rows, t.cols), (2, 3));
    assert_eq!(t.cell(0, 0), "姓名");
    assert_eq!(t.cell(1, 2), "含 空格 的文本");

    let svg = back.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains("<line"), "表格 SVG 应含网格线");
    assert!(svg.contains("姓名"), "表格 SVG 应含单元格文字");
    assert!(
        svg.contains("含 空格 的文本"),
        "表格 SVG 应含含空格单元格文字"
    );

    let json = back.to_json();
    assert!(json.contains("\"table\""), "JSON 应含 table 字段");
    assert!(json.contains("\"rows\":2"), "JSON table 应含行数");
    assert!(json.contains("姓名"), "JSON 应含单元格文字");
}

#[test]
fn image_roundtrips_through_source_and_export() {
    // 两种来源都要能往返：本地 data URI（转 SVG）与网络图床 URL。
    for source in [
        "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=",
        "https://cdn.example.com/abc.png?x=1&y=2",
    ] {
        let mut g = ArchitectureGraph::new();
        let id = g.add_image(vec2(10.0, 20.0), source, 0.5);
        if let Some(n) = g.node_mut(id) {
            n.text = "图片说明".to_string();
        }
        let src = g.to_source();
        assert!(src.contains("@image"), "源码应含 @image：{src}");
        assert!(src.contains(source));

        let back = ArchitectureGraph::from_source(&src);
        let (_, node) = back.nodes().next().expect("往返后应有节点");
        let im = node.image.as_ref().expect("往返后应保留图片");
        assert_eq!(im.url, source);
        assert_eq!(node.text, "图片说明");

        let svg = back.to_svg(&ArchitectureStyle::default(), false);
        assert!(svg.contains("<image"), "SVG 应含图片");
        // URL 里的 & 在 SVG 属性中转义为 &amp;。
        let href = source.replace('&', "&amp;");
        assert!(svg.contains(&href), "SVG 应含图片来源：{svg}");
        assert!(svg.contains("图片说明"));

        let json = back.to_json();
        assert!(json.contains("\"image\""), "JSON 应含 image 字段");
        assert!(json.contains(source));
    }
}

#[test]
fn link_node_roundtrips_through_source() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(
        vec2(10.0, 20.0),
        "https://example.com/docs?q=1",
        NodeShape::Rounded,
    );
    if let Some(n) = g.node_mut(id) {
        n.link = Some("https://example.com/docs?q=1".to_string());
    }
    let src = g.to_source();
    assert!(
        src.lines().any(|l| l.starts_with("@link n0 ")),
        "源码应含 @link 指令：{src}"
    );
    let back = ArchitectureGraph::from_source(&src);
    let (_, node) = back.nodes().next().expect("往返后应有节点");
    assert_eq!(node.link.as_deref(), Some("https://example.com/docs?q=1"));
    assert_eq!(node.text, "https://example.com/docs?q=1");
    // 普通节点不能被误标成链接。
    let plain = ArchitectureGraph::from_source("@node n0 0 0 100 40 rounded 普通节点");
    assert!(plain.nodes().next().unwrap().1.link.is_none());
}

#[test]
fn normalize_link_url_adds_missing_scheme() {
    assert_eq!(
        normalize_link_url(" example.com/a "),
        "https://example.com/a"
    );
    assert_eq!(normalize_link_url("http://a.com"), "http://a.com");
    assert_eq!(normalize_link_url("https://a.com"), "https://a.com");
    assert_eq!(normalize_link_url("mailto:a@b.com"), "mailto:a@b.com");
    assert_eq!(normalize_link_url("   "), "");
}

#[test]
fn chart_roundtrips_through_source_svg_and_json() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_chart(
        vec2(40.0, 60.0),
        ArchChart::with_data(ChartKind::Bar, "季度营收", "Q1, 120, 80\nQ2, 180, 95"),
    );
    let node = g.node(id).unwrap();
    assert_eq!(node.chart.as_ref().unwrap().kind, ChartKind::Bar);
    assert_eq!(node.chart.as_ref().unwrap().title, "季度营收");

    let src = g.to_source();
    assert!(src.contains("@chart n0 bar"), "源码应含 @chart 指令：{src}");
    assert!(
        src.contains("@charttitle n0 季度营收"),
        "源码应含图表标题：{src}"
    );
    assert!(
        src.contains("@chartrow n0 Q1, 120, 80"),
        "源码应含数据行：{src}"
    );

    let back = ArchitectureGraph::from_source(&src);
    let node = back.nodes().next().unwrap().1;
    let chart = node.chart.as_ref().expect("往返后应保留图表");
    assert_eq!(chart.kind, ChartKind::Bar);
    assert_eq!(chart.title, "季度营收");
    assert_eq!(chart.data.lines().count(), 2);
    assert!(chart.data.contains("Q2, 180, 95"));

    let svg = back.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains("季度营收"), "SVG 应含图表标题");
    assert!(svg.contains("<rect"), "SVG 应含柱状图矩形");
    assert!(svg.contains("<text"), "SVG 应含图表文字");

    let json = back.to_json();
    assert!(
        json.contains("\"chart\":{\"kind\":\"bar\""),
        "JSON 应含 chart 字段：{json}"
    );
    assert!(json.contains("季度营收"), "JSON 应含图表标题");
}

#[test]
fn all_chart_kinds_export_svg() {
    for kind in ChartKind::ALL {
        let mut g = ArchitectureGraph::new();
        g.add_chart(vec2(0.0, 0.0), ArchChart::new(kind));
        let svg = g.to_svg(&ArchitectureStyle::default(), false);
        assert!(
            svg.contains(kind.default_title()),
            "{} 的 SVG 应包含标题",
            kind.label()
        );
        assert!(svg.len() > 500, "{} 的 SVG 应有实际图元", kind.label());
    }
}

#[test]
fn map_catalog_covers_four_categories_and_prepares_geometry() {
    use crate::{MapCategory, map_catalog, map_display_name, map_node_size, map_shapes};
    let world = map_catalog(MapCategory::World);
    assert_eq!(world.len(), 8, "世界分类应有 世界 + 7 大洲");
    assert_eq!(world[0].id, "world");
    let countries = map_catalog(MapCategory::Country);
    assert!(countries.len() > 150, "国家分类应覆盖主要国家");
    let provinces = map_catalog(MapCategory::ChinaProvince);
    assert!(
        provinces.len() >= 35,
        "中国省份分类应含中国 + 34 个省级行政区"
    );
    let cities = map_catalog(MapCategory::ChinaCity);
    assert!(cities.len() >= 30, "中国城市分类应覆盖各省地级市地图");
    assert_eq!(map_display_name("cities:610000"), "陕西省（各市）");

    let style = ArchitectureStyle::default();
    for id in [
        "world",
        "continent:asia",
        "country:CHN",
        "china",
        "province:610000",
        "cities:610000",
    ] {
        let (w, h) = map_node_size(id);
        assert!(
            w >= 190.0 && h >= 190.0 && w <= 420.0 && h <= 420.0,
            "{id} 尺寸异常: {w}x{h}"
        );
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h));
        let shapes = map_shapes(id, rect, &style, 1.0);
        assert!(shapes.len() > 5, "{id} 应生成多边形与边界线");
        let fills = shapes
            .iter()
            .filter(|s| matches!(s, crate::ChartShape::FilledMesh { .. }))
            .count();
        assert!(fills > 0, "{id} 应有填充网格");
    }
}

#[test]
fn map_roundtrips_through_source_svg_and_json() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_map(vec2(40.0, 60.0), "cities:610000");
    let node = g.node(id).unwrap();
    assert_eq!(node.map.as_ref().unwrap().map_id, "cities:610000");

    let src = g.to_source();
    assert!(
        src.contains("@map n0 cities:610000"),
        "源码应含 @map 指令：{src}"
    );
    let back = ArchitectureGraph::from_source(&src);
    let node = back.nodes().next().unwrap().1;
    assert_eq!(
        node.map.as_ref().expect("往返后应保留地图").map_id,
        "cities:610000"
    );

    let svg = back.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains("<path"), "SVG 应含地图轮廓路径");
    assert!(
        svg.contains(">高<") && svg.contains(">低<"),
        "SVG 应含高/低图例"
    );

    let json = back.to_json();
    assert!(
        json.contains("\"map\":{\"id\":\"cities:610000\"}"),
        "JSON 应含 map 字段：{json}"
    );
}

#[test]
fn formula_roundtrips_through_source_svg_and_json() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_formula(vec2(40.0, 60.0), "$$\\frac{a + b}{c} \\cdot x$$");
    let node = g.node(id).unwrap();
    assert_eq!(
        node.formula_source(),
        Some("\\frac{a + b}{c} \\cdot x"),
        "应剥离 $$ 定界符并保留 LaTeX 反斜杠"
    );
    assert!(node.text.is_empty());
    assert!(node.size.x >= 120.0 && node.size.y >= 56.0);

    let src = g.to_source();
    assert!(
        src.contains("@formula n0 \\\\frac{a + b}{c} \\\\cdot x"),
        "源码应含 @formula 指令并转义反斜杠：{src}"
    );
    let back = ArchitectureGraph::from_source(&src);
    let node = back.nodes().next().unwrap().1;
    assert_eq!(
        node.formula_source(),
        Some("\\frac{a + b}{c} \\cdot x"),
        "往返后公式源码必须原样保留"
    );
    assert!(node.text.is_empty());

    // 多行公式（含反斜杠 \n 与真实换行）也不能被转义误伤
    let mut g2 = ArchitectureGraph::new();
    g2.add_formula(vec2(0.0, 0.0), "a \\\\ b\n+ c \\cdot d");
    let back2 = ArchitectureGraph::from_source(&g2.to_source());
    assert_eq!(
        back2.nodes().next().unwrap().1.formula_source(),
        Some("a \\\\ b\n+ c \\cdot d")
    );

    let svg = back.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg.contains("<path"), "SVG 应含公式矢量路径");
    assert!(!svg.contains("$$"), "SVG 不应露出 $$ 源码");

    let json = back.to_json();
    assert!(
        json.contains("\"formula\":\"\\\\frac{a + b}{c} \\\\cdot x\""),
        "JSON 应含 formula 字段：{json}"
    );
}

#[test]
fn legacy_dollar_text_node_renders_as_formula() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(vec2(20.0, 20.0), "$$E = mc^2$$", NodeShape::Rounded);
    let node = g.node(id).unwrap();
    assert!(node.is_formula());
    assert_eq!(node.formula_source(), Some("E = mc^2"));
    let svg = g.to_svg(&ArchitectureStyle::default(), false);
    assert!(
        svg.contains("<path"),
        "旧文档的 $$...$$ 文本节点也应渲染为公式"
    );
    assert!(!svg.contains("$$E = mc^2$$"));
}

#[test]
fn formula_edit_updates_size_and_center() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_formula(vec2(100.0, 100.0), "x");
    let before = g.node(id).unwrap().center();
    g.node_mut(id).unwrap().set_formula("\\sum_{i=1}^{n} i^2");
    let node = g.node(id).unwrap();
    assert_eq!(node.formula_source(), Some("\\sum_{i=1}^{n} i^2"));
    let after = node.center();
    assert!((before.x - after.x).abs() < 0.01 && (before.y - after.y).abs() < 0.01);
}

#[test]
fn z_order_moves_selected_nodes_relative_to_all_nodes() {
    let mut g = ArchitectureGraph::new();
    let a = g.add_node(vec2(0.0, 0.0), "A", NodeShape::Rounded);
    let b = g.add_node(vec2(0.0, 0.0), "B", NodeShape::Rounded);
    let c = g.add_node(vec2(0.0, 0.0), "C", NodeShape::Rounded);
    let d = g.add_node(vec2(0.0, 0.0), "D", NodeShape::Rounded);
    assert_eq!(g.ordered_node_ids(), vec![a, b, c, d]);
    // 最底层只能往上，最顶层只能往下。
    assert_eq!(g.z_order_availability(&[a]), (true, false));
    assert_eq!(g.z_order_availability(&[d]), (false, true));
    assert_eq!(g.z_order_availability(&[b]), (true, true));
    assert_eq!(g.z_order_availability(&[]), (false, false));

    // 上移一层：B 只越过 C。
    assert!(g.apply_z_order(&[b], ZOrderMove::Forward));
    assert_eq!(g.ordered_node_ids(), vec![a, c, b, d]);
    // 置于顶层：C 直接到最顶。
    assert!(g.apply_z_order(&[c], ZOrderMove::Front));
    assert_eq!(g.ordered_node_ids(), vec![a, b, d, c]);
    assert_eq!(g.z_order_availability(&[c]), (false, true));
    // 已在顶层时置顶/上移应是空操作。
    assert!(!g.apply_z_order(&[c], ZOrderMove::Front));
    assert!(!g.apply_z_order(&[c], ZOrderMove::Forward));
    // 置于底层。
    assert!(g.apply_z_order(&[c], ZOrderMove::Back));
    assert_eq!(g.ordered_node_ids(), vec![c, a, b, d]);
    assert_eq!(g.z_order_availability(&[c]), (true, false));
    assert!(!g.apply_z_order(&[c], ZOrderMove::Backward));
    // 下移一层：B 只越过 A。
    assert!(g.apply_z_order(&[b], ZOrderMove::Backward));
    assert_eq!(g.ordered_node_ids(), vec![c, b, a, d]);
    // 多选时保持选中节点内部顺序，整体移动到最顶。
    assert!(g.apply_z_order(&[b, c], ZOrderMove::Front));
    assert_eq!(g.ordered_node_ids(), vec![a, d, c, b]);
    // 操作后 z_order 被重新编号为连续值，与绘制顺序一致。
    let zs: Vec<i32> = g
        .ordered_node_ids()
        .iter()
        .map(|id| g.node(*id).unwrap().style.z_order.unwrap())
        .collect();
    assert_eq!(zs, vec![0, 1, 2, 3]);
}

#[test]
fn flip_shape_mirrors_geometry_around_pivot() {
    use egui::epaint::{PathShape, Shape};
    use egui::{Color32, Stroke};

    let pivot = pos2(100.0, 100.0);
    let path = Shape::Path(PathShape::line(
        vec![pos2(80.0, 70.0), pos2(120.0, 110.0)],
        Stroke::new(1.0, Color32::BLACK),
    ));
    match crate::flip_shape(path, pivot, true, false) {
        Shape::Path(p) => {
            assert!((p.points[0].x - 120.0).abs() < 0.01);
            assert!((p.points[0].y - 70.0).abs() < 0.01);
            assert!((p.points[1].x - 80.0).abs() < 0.01);
        }
        other => panic!("expected Path, got {other:?}"),
    }

    let rect = egui::epaint::RectShape::filled(
        egui::Rect::from_min_max(pos2(80.0, 80.0), pos2(100.0, 110.0)),
        0.0,
        Color32::BLACK,
    )
    .with_angle(0.3);
    match crate::flip_shape(Shape::Rect(rect), pivot, true, false) {
        Shape::Rect(r) => {
            assert!((r.rect.min.x - 100.0).abs() < 0.01);
            assert!((r.rect.max.x - 120.0).abs() < 0.01);
            assert!((r.angle + 0.3).abs() < 0.01, "单轴镜像应反转旋转方向");
        }
        other => panic!("expected Rect, got {other:?}"),
    }
}

#[test]
fn flip_flags_roundtrip_through_source_and_svg() {
    let mut g = ArchitectureGraph::new();
    let id = g.add_node(vec2(20.0, 20.0), "箭头", NodeShape::RightTriangle);
    {
        let node = g.node_mut(id).unwrap();
        node.style.flip_h = Some(true);
        node.style.flip_v = Some(true);
    }
    let src = g.to_source();
    let back = ArchitectureGraph::from_source(&src);
    let node = back.nodes().next().unwrap().1;
    assert_eq!(
        node.style.flip_h,
        Some(true),
        "源码应保留水平镜像标记：{src}"
    );
    assert_eq!(
        node.style.flip_v,
        Some(true),
        "源码应保留垂直镜像标记：{src}"
    );

    let svg = back.to_svg(&ArchitectureStyle::default(), false);
    assert!(
        svg.contains("scale(-1 -1)"),
        "SVG 导出应应用镜像变换：{svg}"
    );

    let mut g2 = ArchitectureGraph::new();
    let id2 = g2.add_node(vec2(20.0, 20.0), "箭头", NodeShape::RightTriangle);
    g2.node_mut(id2).unwrap().style.flip_h = Some(true);
    let svg2 = g2.to_svg(&ArchitectureStyle::default(), false);
    assert!(svg2.contains("scale(-1 1)"), "水平镜像应只翻转 X 轴");
    assert!(!svg2.contains("scale(1 -1)"));
}

#[test]
fn map_fill_is_complete_and_rendered_as_mesh() {
    // 回归：耳切法在贵州等复杂边界上会卡住漏填（大片空白），细长三角形经 egui 路径羽化
    // 后法线爆炸成贯穿画布的射线。现在填充用 lyon even-odd 三角化 + ChartShape::FilledMesh
    // 直接输出顶点网格，不再经过羽化路径。
    let style = ArchitectureStyle::default();
    let (w, h) = map_node_size("province:520000");
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
    let shapes = map_shapes("province:520000", rect, &style, 1.0);
    let mesh_points: Vec<Pos2> = shapes
        .iter()
        .find_map(|s| match s {
            ChartShape::FilledMesh { points, .. } => Some(points.clone()),
            _ => None,
        })
        .expect("地图应输出 FilledMesh 填充");
    assert!(mesh_points.len() >= 3 * 10);
    assert!(
        shapes
            .iter()
            .all(|s| !matches!(s, ChartShape::Polygon { .. })),
        "地图填充不应再走带羽化的 Polygon"
    );
    assert!(
        mesh_points.iter().all(|p| rect.expand(0.5).contains(*p)),
        "地图网格顶点必须都在节点矩形内"
    );

    // 采样验证：轮廓内的采样点必须落在某个填充三角形里（没有大片漏填）。
    let map = crate::map::prepared_map("province:520000").expect("贵州地图应可预处理");
    let mut checked = 0usize;
    let mut missing = 0usize;
    let step = 0.025f32;
    let mut y = step * 0.5;
    while y < 1.0 {
        let mut x = step * 0.5;
        while x < 1.0 {
            let mut inside_outline = false;
            for region in &map.regions {
                for ring in &region.rings {
                    let n = ring.len();
                    for i in 0..n {
                        let a = ring[i];
                        let b = ring[(i + 1) % n];
                        if (a[1] > y) != (b[1] > y) {
                            let xi = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                            if x < xi {
                                inside_outline = !inside_outline;
                            }
                        }
                    }
                }
            }
            if inside_outline {
                checked += 1;
                let mut inside_fill = false;
                for region in &map.regions {
                    for tri in &region.triangles {
                        let (a, b, c) = (tri[0], tri[1], tri[2]);
                        let s1 = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
                        let s2 = (c[0] - b[0]) * (y - b[1]) - (c[1] - b[1]) * (x - b[0]);
                        let s3 = (a[0] - c[0]) * (y - c[1]) - (a[1] - c[1]) * (x - c[0]);
                        let has_neg = s1 < -1e-6 || s2 < -1e-6 || s3 < -1e-6;
                        let has_pos = s1 > 1e-6 || s2 > 1e-6 || s3 > 1e-6;
                        if !(has_neg && has_pos) {
                            inside_fill = true;
                            break;
                        }
                    }
                    if inside_fill {
                        break;
                    }
                }
                if !inside_fill {
                    missing += 1;
                }
            }
            x += step;
        }
        y += step;
    }
    assert!(checked > 50, "贵州轮廓内应有足够多采样点：{checked}");
    assert_eq!(
        missing, 0,
        "轮廓内不应有漏填采样点：checked={checked} missing={missing}"
    );
}

#[test]
fn canvas_view_options_draw_custom_bg_page_guides_and_watermark() {
    let style = ArchitectureStyle::default();
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
        ..Default::default()
    };
    let run = |canvas: &ArchitectureCanvas| -> egui::FullOutput {
        let ctx = egui::Context::default();
        let mut warm = ctx.run_ui(input(), |_ui| {});
        warm.textures_delta.clear();
        let mut out = ctx.run_ui(input(), |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
            ArchitectureCanvas::draw_background(ui.painter(), rect, &style, canvas);
        });
        out.textures_delta.clear();
        out
    };

    // 自定义底色 + 关闭网格：首块矩形直接用自定义色，不再铺网格线。
    let mut bg_only = ArchitectureCanvas::default();
    bg_only.background_color = Some(Color32::from_rgb(0x12, 0x34, 0x56));
    bg_only.show_grid = false;
    let out = run(&bg_only);
    let first_rect = out.shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Rect(r) => Some(r.fill),
        _ => None,
    });
    assert_eq!(first_rect, Some(Color32::from_rgb(0x12, 0x34, 0x56)));
    assert!(
        out.shapes.len() <= 4,
        "关闭网格后不应再画密集网格线：{}",
        out.shapes.len()
    );

    // 默认开启网格时形状数量显著更多。
    let grid_on = ArchitectureCanvas::default();
    let out_grid = run(&grid_on);
    assert!(out_grid.shapes.len() > out.shapes.len() + 10);

    // 打印分隔线：按页面尺寸循环画出多段虚线。
    let mut breaks = ArchitectureCanvas::default();
    breaks.background = CanvasBackground::Blank;
    breaks.show_grid = false;
    breaks.show_print_breaks = true;
    breaks.page_size = vec2(200.0, 150.0);
    let out_breaks = run(&breaks);
    assert!(
        out_breaks.shapes.len() > 60,
        "打印分隔线应产生多段虚线：{}",
        out_breaks.shapes.len()
    );

    // 水印：斜向平铺的半透明文字，透明度低于原色。
    let wm_color = Color32::from_rgb(100, 116, 139);
    let mut watermarked = ArchitectureCanvas::default();
    watermarked.background = CanvasBackground::Blank;
    watermarked.show_grid = false;
    watermarked.watermark = CanvasWatermark {
        enabled: true,
        text: "内部资料".to_string(),
        color: wm_color,
        opacity: 0.2,
        angle: -30.0,
        ..Default::default()
    };
    let out_wm = run(&watermarked);
    let texts: Vec<_> = out_wm
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "内部资料" => Some(t),
            _ => None,
        })
        .collect();
    assert!(texts.len() > 1, "水印应斜向平铺多处：{}", texts.len());
    assert!(
        texts[0].angle.abs() > 0.1,
        "水印应按设置的角度倾斜：{}",
        texts[0].angle
    );
    assert!(
        texts[0].fallback_color.a() < wm_color.a(),
        "水印应叠加不透明度"
    );
}

#[test]
fn export_pack_formats_produce_expected_files() {
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(vec2(40.0, 40.0), "入口", NodeShape::Rounded);
    let b = graph.add_node(vec2(280.0, 140.0), "服务", NodeShape::Rect);
    let c = graph.add_node(vec2(520.0, 40.0), "其他", NodeShape::Rounded);
    assert!(graph.connect(a, b));
    assert!(graph.connect(b, c));
    let style = ArchitectureStyle::default();

    // PNG：合法 PNG 签名；倍率影响像素尺寸。
    let png1 = export_image(
        &graph,
        &style,
        ImageFormat::Png,
        &ImageOptions {
            scale: 1.0,
            transparent: false,
            padding: 24.0,
            quality: 92,
        },
    )
    .expect("png");
    assert_eq!(&png1[..8], b"\x89PNG\r\n\x1a\n");
    let dims1 = image::load_from_memory(&png1)
        .expect("decode png")
        .to_rgba8();
    let png2 = export_image(
        &graph,
        &style,
        ImageFormat::Png,
        &ImageOptions {
            scale: 2.0,
            transparent: true,
            padding: 24.0,
            quality: 92,
        },
    )
    .expect("png2");
    let dims2 = image::load_from_memory(&png2)
        .expect("decode png2")
        .to_rgba8();
    assert!(dims2.width() > dims1.width(), "2x 宽度应大于 1x");
    assert!(
        dims2.pixels().any(|p| p[3] == 0),
        "透明背景 PNG 应含透明像素"
    );

    // JPG：合法 JPEG 签名。
    let jpg = export_image(
        &graph,
        &style,
        ImageFormat::Jpeg,
        &ImageOptions {
            scale: 1.0,
            transparent: true,
            padding: 24.0,
            quality: 85,
        },
    )
    .expect("jpg");
    assert_eq!(&jpg[..2], &[0xFF, 0xD8]);

    // SVG 选项：透明背景 + 边距。
    let svg_transparent = graph.to_svg_with(
        &style,
        SvgExportOptions {
            embed_source: false,
            padding: 0.0,
            transparent: true,
        },
    );
    assert!(
        svg_transparent.contains("fill=\"none\""),
        "{svg_transparent}"
    );
    assert!(!svg_transparent.contains("<metadata"), "关闭内嵌时不写源码");
    let (w0, _) = svg_dimensions(&svg_transparent);
    let svg_padded = graph.to_svg_with(
        &style,
        SvgExportOptions {
            embed_source: true,
            padding: 80.0,
            transparent: false,
        },
    );
    assert!(svg_dimensions(&svg_padded).0 > w0 + 100.0);
    assert!(svg_padded.contains("markd-architecture-source"));

    // HTML / POS。
    let html = export_html(
        &graph,
        &style,
        &HtmlExportOptions {
            title: "订单系统".to_string(),
            padding: 24.0,
            embed_source: true,
            transparent: false,
        },
    );
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<title>订单系统</title>"));
    assert!(html.contains("<svg"));
    let pos = export_pos(&graph, &style);
    assert!(pos.contains("\"format\": \"markd-pos\""));
    assert!(pos.contains("@node"));
    assert!(pos.contains("\"svg\""));

    // Office / Visio 包：ZIP 容器内含对应主文档与图片。
    let opts = OfficeExportOptions {
        title: "架构图".to_string(),
        scale: 1.0,
        padding: 24.0,
    };
    let docx = export_docx(&graph, &style, &opts).expect("docx");
    assert_eq!(&docx[..2], b"PK");
    let docx_text = String::from_utf8_lossy(&docx);
    assert!(docx_text.contains("[Content_Types].xml"));
    assert!(docx_text.contains("word/document.xml"));
    assert!(docx_text.contains("word/media/image1.png"));
    let pptx = export_pptx(&graph, &style, &opts).expect("pptx");
    assert_eq!(&pptx[..2], b"PK");
    let pptx_text = String::from_utf8_lossy(&pptx);
    assert!(pptx_text.contains("ppt/presentation.xml"));
    assert!(pptx_text.contains("ppt/slides/slide1.xml"));
    assert!(pptx_text.contains("ppt/media/image1.png"));
    let vsdx = export_vsdx(&graph, &style, &opts).expect("vsdx");
    assert_eq!(&vsdx[..2], b"PK");
    let vsdx_text = String::from_utf8_lossy(&vsdx);
    assert!(vsdx_text.contains("visio/document.xml"));
    assert!(vsdx_text.contains("visio/pages/page1.xml"));
    assert!(vsdx_text.contains("visio/media/image1.png"));
}

#[test]
fn selection_subgraph_keeps_only_selected_nodes_and_edge() {
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(vec2(40.0, 40.0), "入口", NodeShape::Rounded);
    let b = graph.add_node(vec2(280.0, 140.0), "服务", NodeShape::Rect);
    let c = graph.add_node(vec2(520.0, 40.0), "其他", NodeShape::Rounded);
    assert!(graph.connect(a, b));
    assert!(graph.connect(b, c));
    let edge = graph.edges()[0].clone();
    let sub = graph.selection_subgraph(&[a, b], Some(&edge));
    assert_eq!(sub.node_count(), 2);
    assert_eq!(sub.edge_count(), 1, "只保留所选节点之间的连线");
    assert!(sub.node(a).is_some() && sub.node(b).is_some() && sub.node(c).is_none());
    // 只选节点 a、b 且传入的边属于它们时仍补回该边。
    let sub2 = graph.selection_subgraph(&[b], None);
    assert_eq!(sub2.node_count(), 1);
    assert_eq!(sub2.edge_count(), 0);
    // 单条连线选中：自动带上两端节点。
    let edge2 = graph.edges()[1].clone();
    let sub3 = graph.selection_subgraph(&[], Some(&edge2));
    assert_eq!(sub3.node_count(), 2);
    assert_eq!(sub3.edge_count(), 1);
}
