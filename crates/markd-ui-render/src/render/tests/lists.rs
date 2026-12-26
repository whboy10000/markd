use super::*;

/// 子列表标记要和父列表不同：最多四级，无序变形状，有序变编号样式。
#[test]
fn nested_list_markers_differ_by_level() {
    // 层级换算（默认 2 空格一层），超过四级统一归入第四级。
    assert_eq!(list_level(0), 0);
    assert_eq!(list_level(1), 1);
    assert_eq!(list_level(2), 1);
    assert_eq!(list_level(3), 2);
    assert_eq!(list_level(4), 2);
    assert_eq!(list_level(5), 3);
    assert_eq!(list_level(6), 3);
    assert_eq!(list_level(8), 3);
    assert_eq!(list_level(40), 3);
    // 四级视觉缩进一致：每级 22px，封顶 66px。
    assert_eq!(list_indent_px(0), 0.0);
    assert_eq!(list_indent_px(2), 22.0);
    assert_eq!(list_indent_px(4), 44.0);
    assert_eq!(list_indent_px(6), 66.0);
    assert_eq!(list_indent_px(30), 66.0);

    // 顶层保留源数字与后缀
    assert_eq!(ordered_list_marker("1.", 0), "1.");
    assert_eq!(ordered_list_marker("2)", 0), "2)");
    // 二级：小写字母；三级：小写罗马数字；四级：圆括号数字。
    assert_eq!(ordered_list_marker("1.", 1), "a.");
    assert_eq!(ordered_list_marker("2)", 1), "b)");
    assert_eq!(ordered_list_marker("3.", 2), "iii.");
    assert_eq!(ordered_list_marker("2)", 2), "ii)");
    assert_eq!(ordered_list_marker("1.", 3), "(1)");
    assert_eq!(ordered_list_marker("4)", 3), "(4)");
    // 超过四级不再循环，保持四级样式。
    assert_eq!(ordered_list_marker("1.", 4), "(1)");
    // 超过 26 的字母
    assert_eq!(ordered_list_marker("27.", 1), "aa.");
}

/// 无序列表的标记四级各不相同且占位一致：
/// 实心圆 → 空心圆环 → 菱形 → 圆角短横。
#[test]
fn unordered_bullet_shape_changes_with_level() {
    let color = Color32::from_rgb(1, 2, 3);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 300.0));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                for level in 0..6 {
                    draw_list_bullet(ui, level, color, 10.0);
                    ui.add_space(16.0);
                }
            });
        },
    );
    out.textures_delta.clear();
    let mut filled_circles = 0;
    let mut hollow_circles = 0;
    let mut diamonds = 0;
    let mut dashes = 0;
    for cs in &out.shapes {
        match &cs.shape {
            egui::Shape::Circle(c) if c.fill == color => filled_circles += 1,
            egui::Shape::Circle(c) if c.stroke.width > 0.0 && c.stroke.color == color => {
                hollow_circles += 1
            }
            egui::Shape::Path(p) if p.fill == color && p.points.len() == 4 => diamonds += 1,
            egui::Shape::Rect(r) if r.fill == color => dashes += 1,
            _ => {}
        }
    }
    // 6 个层级：一级实心圆、二级空心圆环、三级菱形、四~六级沿用圆角短横。
    assert_eq!(filled_circles, 1, "一级应是实心圆");
    assert_eq!(hollow_circles, 1, "二级应是空心圆环");
    assert_eq!(diamonds, 1, "三级应是菱形");
    assert_eq!(dashes, 3, "四级及更高层级应保持圆角短横");
}

/// 有序列表弹窗里的每个预设样式都必须按层级生成对应编号文字。
#[test]
fn ordered_list_presets_format_each_level() {
    let cases: &[(&str, [&str; 3])] = &[
        ("1.:cn", ["一.", "一.", "一."]),
        ("1.:cn-paren", ["(一)", "(一)", "(一)"]),
        ("1.:ar-paren", ["(1)", "(1)", "(1)"]),
        ("1.:circled", ["①", "①", "①"]),
        ("1.:alpha-upper", ["A.", "A.", "A."]),
        ("1.:alpha-lower", ["a.", "a.", "a."]),
        ("1.:multi-cn", ["一.", "(一)", "1."]),
        ("1.:multi-cn-mix", ["一.", "1.", "(1)"]),
        ("1.:multi-paren", ["(一)", "1.", "(1)"]),
        ("1.:chapter", ["第一章", "一、", "1."]),
        ("1.:decimal", ["1.", "1.1.", "1.1.1."]),
        ("1.:decimal-noend", ["1.", "1.1", "1.1.1"]),
        ("1.:clauses", ["第一章", "第一节", "第一条"]),
        ("1.:mix", ["一.", "1.", "1.1."]),
        ("1.:multi-decimal", ["1.1", "1.1.1", "1.1.1.1"]),
        ("1.:cn-dun-multi", ["一、", "1.", "(1)"]),
    ];
    for (marker, want) in cases {
        for level in 0..3 {
            assert_eq!(
                ordered_list_marker(marker, level),
                want[level],
                "marker={marker} level={level}"
            );
        }
    }
    // 右括号数字是传统标记，不写样式后缀。
    assert_eq!(ordered_list_marker("1)", 0), "1)");
    // 序号跟随源数字，并支持超过 20 的带圈编号。
    assert_eq!(ordered_list_marker("2.:cn", 0), "二.");
    assert_eq!(ordered_list_marker("21.:circled", 0), "㉑");
    assert_eq!(ordered_list_marker("27.:alpha-lower", 0), "aa.");
}

/// 列表标记的绘制 helper 必须按传入颜色和标称尺寸画：
/// 颜色不丢失，直径缩小时实际画出的标记也跟着变小。
#[test]
fn bullet_uses_requested_color_and_size() {
    let color = Color32::from_rgb(12, 34, 56);
    for (d, want_radius) in [(6.0_f32, 3.0_f32), (12.0_f32, 6.0_f32)] {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(120.0, 80.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    draw_list_bullet(ui, 0, color, d);
                });
            },
        );
        out.textures_delta.clear();
        let circle = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Circle(c) if c.fill == color => Some(*c),
            _ => None,
        });
        let circle = circle.unwrap_or_else(|| panic!("d={d} 应画出配置颜色的实心圆点"));
        assert!(
            (circle.radius - want_radius).abs() < 0.01,
            "d={d} 圆点半径应为 {want_radius}，实际 {}",
            circle.radius
        );
    }
}
