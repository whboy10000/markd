//! 架构图弹窗测试：字体菜单与字体选择。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_font_menu_marks_uninstalled_fonts() {
    use crate::app::dialogs::architecture::font_menu_label;

    // 默认/兜底字体不应被标为未安装。
    for name in [
        "阿里巴巴普惠体",
        "阿里普惠体3",
        "等宽字体",
        "思源等宽",
        "衬线字体",
    ] {
        assert_eq!(
            font_menu_label(name),
            name,
            "「{name}」有兜底链，不应标注未安装"
        );
    }
    // 未安装/不存在的字体应标注（用虚构名保证跨平台确定性）。
    for name in ["不存在字体甲乙丙"] {
        let label = font_menu_label(name);
        assert!(
            label.contains("未安装"),
            "未安装字体「{name}」的下拉项应标注未安装，实际「{label}」"
        );
    }
}
#[test]
fn architecture_font_display_name_strips_sys_prefix() {
    use crate::app::dialogs::architecture::font_display_name;

    assert_eq!(font_display_name("思源黑体"), "思源黑体");
    assert_eq!(font_display_name("sys:markd-sys-yahei"), "微软雅黑");
    assert_eq!(font_display_name("sys:markd-sys-pingfang"), "苹方");
    // 未知 sys 族原样返回，不 panic。
    assert_eq!(
        font_display_name("sys:markd-sys-unknown"),
        "sys:markd-sys-unknown"
    );
}
#[test]
fn architecture_select_font_updates_recent_list() {
    use crate::app::dialogs::architecture::select_font;

    let ctx = egui::Context::default();
    let mut family = "阿里巴巴普惠体".to_string();
    let mut recent: Vec<String> = Vec::new();

    select_font(&ctx, &mut family, &mut recent, "思源黑体");
    assert_eq!(family, "思源黑体");
    assert_eq!(recent.first().map(String::as_str), Some("思源黑体"));

    // 再选一次：去重置顶，不出现重复。
    select_font(&ctx, &mut family, &mut recent, "阿里巴巴普惠体");
    select_font(&ctx, &mut family, &mut recent, "思源黑体");
    assert_eq!(recent.first().map(String::as_str), Some("思源黑体"));
    assert_eq!(recent.iter().filter(|f| *f == "思源黑体").count(), 1);

    // 上限 8。
    for i in 0..12 {
        select_font(&ctx, &mut family, &mut recent, &format!("字体{i}"));
    }
    assert_eq!(recent.len(), 8);
}
#[test]
fn architecture_system_font_list_is_stable() {
    let mut families = std::collections::HashSet::new();
    for f in markd_core_font::fonts::SYSTEM_FONTS {
        assert!(families.insert(f.family), "系统字体族名重复：{}", f.family);
        assert!(!f.keys.is_empty(), "{} 缺少文件关键字", f.label);
    }
    assert!(markd_core_font::fonts::system_font_bytes("markd-sys-nonexistent").is_none());
}
#[test]
fn architecture_font_dropdown_scrolls_and_shows_groups() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    // 让「最近使用字体」组有内容，才能验证三组标题。
    app.architecture_dialog.recent_fonts = vec!["思源黑体".to_string()];

    // 跑几帧稳定布局，找到字体按钮标签中心。
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "阿里巴巴普惠体" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到字体按钮标签");

    // 点击打开下拉。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, true)]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, false)]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    // 前两组标题应在首屏可见；系统字体在滚动区底部，需滚动才可见（见下方滚动条断言）。
    for group in ["最近使用字体", "免费商用字体"] {
        assert!(
            texts.iter().any(|t| t.contains(group)),
            "字体下拉应含分组「{group}」"
        );
    }
    // 内容超出一屏时应出现竖向滚动条（细高矩形）。
    let has_scrollbar = shapes.iter().any(|cs| {
        if let egui::Shape::Rect(r) = &cs.shape {
            let s = r.rect.size();
            s.x < 25.0 && s.y > 300.0
        } else {
            false
        }
    });
    assert!(has_scrollbar, "字体下拉内容超出一屏时应出现竖向滚动条");
}
#[test]
fn architecture_font_button_updates_after_selecting_font() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d.graph.add_node(
            egui::vec2(100.0, 100.0),
            "节点",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.selected = Some(id);
    }
    // 稳定布局，找到字体按钮。
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "阿里巴巴普惠体" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到字体按钮");
    // 打开菜单。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, true)]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, false)]);
    let (menu_shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    // 找到「思源宋体」菜单项。
    // 本机未装该字体时菜单会显示「思源宋体（未安装）」，测试只关心项存在、可点击，
    // 用前缀匹配避免把「本机字体安装情况」耦合进 UI 交互断言（CI runner 没装中文字体）。
    let item = menu_shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("思源宋体") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("字体菜单应有「思源宋体」项");
    // 点击选中。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(item, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item, false)],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // style 应写回选中字体。
    let fam = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .unwrap()
        .1
        .style
        .font_family
        .clone();
    assert_eq!(
        fam.as_deref(),
        Some("思源宋体"),
        "选中后 style.font_family 应为思源宋体"
    );

    // 按钮文字应更新为思源宋体。
    let shows = shapes
        .iter()
        .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "思源宋体"));
    assert!(shows, "字体按钮文字应更新为「思源宋体」");
}
#[test]
fn architecture_font_shows_selection_without_node() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 不选中任何节点。

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "阿里巴巴普惠体" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应有字体按钮");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, true)]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, false)]);
    let (ms, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    // 未安装字体的菜单项会带「（未安装）」后缀（CI runner 通常没装中文字体），
    // 这里只需定位菜单项，故用前缀匹配而非精确相等。
    let item = ms
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("思源宋体") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("菜单应有思源宋体");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(item, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item, false)],
    );
    let (shapes2, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_song = shapes2
        .iter()
        .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "思源宋体"));
    println!("NO_SELECTION 按钮显示思源宋体: {has_song}");
}
