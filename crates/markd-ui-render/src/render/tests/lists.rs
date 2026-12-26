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
    // 默认无序列表的标记左缘：一级 0，之后按参考页每级 22px 递增（21/43/65）。
    assert_eq!(list_indent_px(0), 0.0);
    assert_eq!(list_indent_px(2), 21.0);
    assert_eq!(list_indent_px(4), 43.0);
    assert_eq!(list_indent_px(6), 65.0);
    assert_eq!(list_indent_px(30), 65.0);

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
    // 参考网页的 data-list 样式只作用于顶层容器，嵌套列表固定回到 a. / i. / (1)。
    let cases: &[(&str, &str)] = &[
        ("1.:cn", "一."),
        ("1.:cn-paren", "(一)"),
        ("1.:ar-paren", "(1)"),
        ("1.:circled", "①"),
        ("1.:alpha-upper", "A."),
        ("1.:alpha-lower", "a."),
        ("1.:multi-cn", "一."),
        ("1.:multi-cn-mix", "一."),
        ("1.:multi-paren", "(一)"),
        ("1.:chapter", "第一章"),
        ("1.:decimal", "1."),
        ("1.:decimal-noend", "1."),
        ("1.:clauses", "第一章"),
        ("1.:mix", "一."),
        ("1.:multi-decimal", "1.1"),
        ("1.:cn-dun-multi", "一、"),
    ];
    for (marker, top) in cases {
        assert_eq!(
            ordered_list_marker(marker, 0),
            *top,
            "marker={marker} level=0"
        );
        assert_eq!(
            ordered_list_marker(marker, 1),
            "a.",
            "marker={marker} level=1"
        );
        assert_eq!(
            ordered_list_marker(marker, 2),
            "i.",
            "marker={marker} level=2"
        );
        assert_eq!(
            ordered_list_marker(marker, 3),
            "(1)",
            "marker={marker} level=3"
        );
    }
    // 右括号数字是传统标记，不写样式后缀。
    assert_eq!(ordered_list_marker("1)", 0), "1)");
    // 序号跟随源数字，并支持超过 20 的带圈编号。
    assert_eq!(ordered_list_marker("2.:cn", 0), "二.");
    assert_eq!(ordered_list_marker("21.:circled", 0), "㉑");
    assert_eq!(ordered_list_marker("27.:alpha-lower", 0), "aa.");
}

/// 四级列表的标记槽与正文缩进必须对齐参考网页的 `--list-indent`
/// 与嵌套 22px 体系；用户缩放时行高也不受标记大小影响。
#[test]
fn list_marker_plans_match_reference_web_layout() {
    let theme = Theme::get(ThemeKind::Light);
    let top = list_marker_plan(&theme, 0, "-", None);
    assert_eq!((top.level, top.marker_left, top.slot_w), (0, 0.0, 21.0));
    assert_eq!(top.line_height, theme.body * theme.paragraph.lh.max(1.0));
    let l2 = list_marker_plan(&theme, 2, "-", None);
    assert_eq!((l2.level, l2.marker_left, l2.slot_w), (1, 21.0, 22.0));
    let l3 = list_marker_plan(&theme, 4, "-", None);
    assert_eq!((l3.marker_left, l3.slot_w), (43.0, 22.0));
    let l4 = list_marker_plan(&theme, 6, "-", None);
    assert_eq!((l4.marker_left, l4.slot_w), (65.0, 22.0));

    let ordered = list_marker_plan(&theme, 0, "1.", None);
    assert_eq!(ordered.slot_w, 26.0);
    let cn = list_marker_plan(&theme, 0, "1.:cn", None);
    assert_eq!(cn.slot_w, 45.0);
    let cn_paren = list_marker_plan(&theme, 0, "1.:cn-paren", None);
    assert_eq!(cn_paren.slot_w, 60.0);
    let task = list_marker_plan(&theme, 0, "- [ ]", Some(false));
    assert_eq!(task.slot_w, 32.0);
    let none = list_marker_plan(&theme, 0, "-:none", None);
    assert_eq!(none.slot_w, 8.0, "参考页「无」样式只保留 8px 缩进");

    let mut scaled = theme.clone();
    scaled.list_marker_scale = 1.8;
    let scaled_plan = list_marker_plan(&scaled, 0, "-", None);
    assert_eq!(scaled_plan.slot_w, 21.0, "标记缩放大小时文本列不移位");
}

/// 未自定义颜色时按层级取参考网页的紫 / 浅紫体系，自定义后统一覆盖。
#[test]
fn list_marker_colors_follow_reference_palette() {
    let theme = Theme::get(ThemeKind::Light);
    assert_eq!(
        list_level_color(&theme, 0, false, ""),
        Color32::from_rgb(99, 102, 241)
    );
    assert_eq!(
        list_level_color(&theme, 1, false, ""),
        Color32::from_rgb(139, 92, 246)
    );
    assert_eq!(
        list_level_color(&theme, 2, false, ""),
        Color32::from_rgb(139, 92, 246)
    );
    assert_eq!(
        list_level_color(&theme, 3, false, ""),
        Color32::from_rgb(119, 125, 207)
    );
    assert_eq!(
        list_level_color(&theme, 0, true, ""),
        Color32::from_rgb(99, 102, 241)
    );
    assert_eq!(
        list_level_color(&theme, 1, true, ""),
        Color32::from_rgb(139, 92, 246)
    );
    assert_eq!(
        list_level_color(&theme, 0, false, "star"),
        Color32::from_rgb(245, 158, 11)
    );
    assert_eq!(
        list_level_color(&theme, 0, false, "heart"),
        Color32::from_rgb(244, 63, 94)
    );

    let mut custom = theme.clone();
    custom.apply_list_style(&crate::theme::ListStyle {
        marker_scale: 100.0,
        marker_color: Some([10, 20, 30]),
    });
    for level in 0..4 {
        assert_eq!(
            list_level_color(&custom, level, false, "star"),
            Color32::from_rgb(10, 20, 30)
        );
        assert_eq!(
            list_level_color(&custom, level, true, ""),
            Color32::from_rgb(10, 20, 30)
        );
    }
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
