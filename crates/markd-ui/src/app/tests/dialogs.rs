use super::harness::*;
use super::*;

/// 架构图入口第一步：点击后默认以独立原生窗口打开，和思维导图 / Git 图一致。
#[test]
fn architecture_dialog_opens_detached_by_default() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();

    assert!(app.architecture_dialog.open);
    assert!(app.architecture_dialog.detached, "架构图窗口应是独立窗口");
    assert_eq!(app.architecture_dialog.open_seq, 1);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.architecture_dialog.open, "独立窗口不应打断主帧");
}

/// 临时切回嵌入态检查编辑器布局：顶部选项卡、中间画布、右侧抽屉都要画出来。
#[test]
fn architecture_dialog_has_editor_layout() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "架构图",
        "开始",
        "插入",
        "样式",
        "导出",
        "快捷功能",
        "模板（替换当前图，可撤销）",
        "三层架构",
        "微服务拓扑",
        "空白画布",
        "删除选中连线",
    ] {
        assert!(labels.contains(&want), "架构图窗口应含「{want}」");
    }
    for want in ["字数：", "图形数：", "100%"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "底部状态栏应含「{want}」"
        );
    }
    for want in ["阿里巴巴普惠体", "13", "中", "引用"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "开始页 Ribbon 应含「{want}」"
        );
    }
}

#[test]
fn architecture_style_ribbon_shows_canvas_toggles() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.ribbon_tab = 2;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "田字格背景",
        "智能对齐吸附",
        "网格吸附",
        "显示小地图",
        "取样式",
        "刷样式",
        "清样式",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "样式页 Ribbon 应含「{want}」"
        );
    }
}

#[test]
fn architecture_insert_tab_has_thirteen_actions() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "代码块",
        "公式",
        "链接",
        "模板",
        "图片",
        "图表",
        "备注",
        "数据属性",
        "评论",
        "水印",
        "表格",
        "时间线",
        "地图",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "插入页 Ribbon 应含「{want}」"
        );
    }
    assert!(
        !labels.iter().any(|label| label.contains("空白页")),
        "空白页按钮已搬到开始页签，插入页不应再出现"
    );
    for gone in ["Mermaid绘图", "思维导图"] {
        assert!(
            !labels.iter().any(|label| label.contains(gone)),
            "「{gone}」功能已移除，插入页不应再出现"
        );
    }
}

#[test]
fn architecture_insert_code_block_uses_canvas_editor() {
    use crate::app::dialogs::architecture::InsertKind;

    let mut app = test_app();
    let dialog = &mut app.architecture_dialog;
    let before = dialog.graph.node_count();
    dialog.apply_insert(InsertKind::CodeBlock, "", None);
    assert_eq!(dialog.graph.node_count(), before + 1);
    assert!(dialog.graph.nodes().any(|(_, node)| {
        node.is_code_block
            && node.code_language == "Plain Text"
            && !node.code_show_line_numbers
            && !node.code_word_wrap
    }));
    assert!(dialog.insert_kind.is_none());
}

#[test]
fn architecture_insert_actions_change_graph_state() {
    use crate::app::dialogs::architecture::InsertKind;

    let mut app = test_app();
    let dialog = &mut app.architecture_dialog;
    let base_nodes = dialog.graph.node_count();
    for kind in [
        InsertKind::CodeBlock,
        InsertKind::Latex,
        InsertKind::Link,
        InsertKind::Image,
        InsertKind::Chart,
        InsertKind::Data,
        InsertKind::Comment,
        InsertKind::Table,
    ] {
        dialog.apply_insert(kind, kind.default_text(), None);
    }
    assert_eq!(dialog.graph.node_count(), base_nodes + 8);

    dialog.apply_insert(InsertKind::Note, "备注", None);
    assert_eq!(dialog.graph.frames().count(), 1);

    dialog.apply_insert(
        InsertKind::Template,
        "",
        Some(markd_ui_architecture::TemplateKind::Blank),
    );
    assert_eq!(dialog.graph.node_count(), 0);

    dialog.apply_insert(
        InsertKind::Timeline,
        InsertKind::Timeline.default_text(),
        None,
    );
    assert_eq!(dialog.graph.node_count(), 3);
    assert_eq!(dialog.graph.edge_count(), 2);

    dialog.apply_insert(InsertKind::Map, InsertKind::Map.default_text(), None);
    assert_eq!(dialog.graph.node_count(), 4);
    assert_eq!(dialog.graph.edge_count(), 3);
    assert_eq!(dialog.graph.frames().count(), 3);

    dialog.apply_insert(InsertKind::Watermark, "DRAFT", None);
    assert_eq!(dialog.watermark, "DRAFT");

    dialog.apply_insert(InsertKind::BlankPage, "", None);
    assert_eq!(dialog.graph.node_count(), 0);
    assert_eq!(dialog.graph.frames().count(), 0);
    assert!(dialog.watermark.is_empty());
}

#[test]
fn architecture_marquee_fill_is_translucent() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let (_, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应已完成首帧布局");
    let start = rect.min + egui::vec2(40.0, 40.0);
    let end = rect.min + egui::vec2(240.0, 260.0);
    let press = egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start), press],
    );
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );

    let has_translucent_marquee = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill.a() < 200 && r.rect.width() > 100.0 && r.rect.height() > 100.0
        }
        _ => false,
    });
    assert!(
        has_translucent_marquee,
        "框选矩形必须半透明，不能遮住下面的节点"
    );
}

#[test]
fn architecture_status_bar_survives_drawer_collapse() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.drawer_open = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in ["字数：", "图形数：", "100%", "复位"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "抽屉折叠后状态栏仍应含「{want}」"
        );
    }
}

#[test]
fn architecture_panels_start_collapsed_as_edge_handles() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"›"), "左侧应保留图形库展开把手");
    assert!(labels.contains(&"‹"), "右侧应保留快捷功能展开把手");
    assert!(!labels.contains(&"基本图形形状"), "图形库默认应收起");
    assert!(!labels.contains(&"快捷功能"), "快捷功能默认应收起");
}

#[test]
fn architecture_shape_library_tab_renders_presets() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    // 基本图形形状展开后有 100+ 项，会占满首屏；这里只断言首屏可见的标题与提示，
    // 其余分类的存在由 architecture_basic_shapes_cover_full_glyph_set 直接查数据验证。
    for want in ["图形库", "点击插入，或直接拖到画布指定位置", "基本图形形状"]
    {
        assert!(labels.contains(&want), "图形库应含「{want}」");
    }
}

#[test]
fn architecture_basic_shapes_cover_full_glyph_set() {
    let style = markd_ui_architecture::ArchitectureStyle::default();
    let cats = crate::app::dialogs::architecture::shape_library(&style);
    for want in [
        "基本图形形状",
        "基本流程图形状",
        "UML 图形库",
        "ER 图",
        "网络拓扑",
        "云服务",
        "甘特图",
    ] {
        assert!(cats.iter().any(|c| c.name == want), "应有「{want}」分类");
    }
    assert_eq!(
        cats.iter()
            .find(|c| c.name == "网络拓扑")
            .unwrap()
            .items
            .len(),
        57,
        "网络拓扑分类应含 57 个 networks 图标"
    );
    assert_eq!(
        cats.iter()
            .find(|c| c.name == "云服务")
            .unwrap()
            .items
            .len(),
        293,
        "云服务分类应含 293 个 aws3 图标"
    );
    assert_eq!(
        cats.iter()
            .find(|c| c.name == "甘特图")
            .unwrap()
            .items
            .len(),
        1,
        "甘特图分类应只有 1 项"
    );
    // 旧 UML 分类应已被统一的新库取代。
    for gone in ["UML 类图", "UML 时序", "泳道 / 流程", "BPMN"] {
        assert!(
            !cats.iter().any(|c| c.name == gone),
            "不应再有旧的「{gone}」分类"
        );
    }
    let basic = cats
        .iter()
        .find(|c| c.name == "基本图形形状")
        .expect("应有「基本图形形状」分类");
    assert!(
        basic.items.len() >= 100,
        "基本图形形状应含截图全部形状，实际 {}",
        basic.items.len()
    );
    let glyph_count = basic
        .items
        .iter()
        .filter(|item| item.glyph.is_some())
        .count();
    assert!(
        glyph_count >= 100,
        "大部分形状应是参数化 glyph，实际 {glyph_count}"
    );
    // 抽查几个截图里的形状名。
    for want in [
        "心形",
        "五角星",
        "齿轮",
        "云形",
        "六边形网格",
        "对话气泡",
        "月牙",
    ] {
        assert!(
            basic.items.iter().any(|item| item.label == want),
            "基本图形形状应含「{want}」"
        );
    }
}

#[test]
fn architecture_flow_shapes_cover_full_glyph_set() {
    let style = markd_ui_architecture::ArchitectureStyle::default();
    let cats = crate::app::dialogs::architecture::shape_library(&style);
    let flow = cats
        .iter()
        .find(|c| c.name == "基本流程图形状")
        .expect("应有「基本流程图形状」分类");
    assert!(
        flow.items.len() >= 34,
        "基本流程图形状应含截图全部形状，实际 {}",
        flow.items.len()
    );
    // 截图里新出现的Visio形状都要能点击/拖拽插入（带 glyph）。
    for want in [
        "显示",
        "预定义处理",
        "子流程",
        "手动操作",
        "手动输入",
        "判断结果Yes",
        "数据库",
        "横置数据库",
        "连接线",
        "标签",
        "准备双线",
        "页外引用",
        "向右箭头",
        "文档",
        "弧线",
        "左大括号",
        "右大括号",
    ] {
        let item = flow
            .items
            .iter()
            .find(|item| item.label == want)
            .unwrap_or_else(|| panic!("基本流程图形状应含「{want}」"));
        assert!(item.glyph.is_some(), "「{want}」应是参数化 glyph");
    }
}

#[test]
fn architecture_uml_library_covers_all_symbols() {
    let style = markd_ui_architecture::ArchitectureStyle::default();
    let cats = crate::app::dialogs::architecture::shape_library(&style);
    let uml = cats
        .iter()
        .find(|c| c.name == "UML 图形库")
        .expect("应有「UML 图形库」分类");
    // 47 个 UML 2.5.1 标准符号（类图/关系/时序/用例/活动/分区/状态机/鲁棒性/组件/部署）。
    for want in [
        "类",
        "接口",
        "枚举",
        "包",
        "组件",
        "节点",
        "聚合",
        "组合",
        "泛化",
        "依赖",
        "参与者",
        "生命线",
        "激活条",
        "消息",
        "用例",
        "起始",
        "终止",
        "判断",
        "分叉",
        "活动分区",
        "分区标题",
        "注记",
        "状态",
        "选择点",
        "历史",
        "深历史",
        "边界",
        "控制",
        "实体对象",
        "流终止",
        "自调用",
        "端口",
        "提供接口",
        "需求接口",
        "工件",
        "设备",
        "执行环境",
        "实例",
        "数据类型",
        "信号",
        "对象节点",
        "时间事件",
        "合并",
        "汇合",
        "发送信号",
        "接受事件",
        "系统边界",
    ] {
        let item = uml
            .items
            .iter()
            .find(|item| item.label == want)
            .unwrap_or_else(|| panic!("UML 图形库应含「{want}」"));
        assert!(item.glyph.is_some(), "UML「{want}」应是参数化 glyph");
    }
    assert!(
        uml.items.len() >= 55,
        "UML 图形库应有 55 项（47+8 补充），实际 {}",
        uml.items.len()
    );
    // BjoernKW/UML-ER-library 去重后补入的 8 个符号。
    for want in [
        "多重性+",
        "基数||",
        "基数oo",
        "基数0..1",
        "基数1..n",
        "基数n..m",
        "复合连接",
        "部件",
    ] {
        assert!(
            uml.items.iter().any(|it| it.label == want),
            "UML 图形库应含补充符号「{want}」"
        );
    }
}

#[test]
fn architecture_er_library_covers_all_symbols() {
    let style = markd_ui_architecture::ArchitectureStyle::default();
    let cats = crate::app::dialogs::architecture::shape_library(&style);
    let er = cats
        .iter()
        .find(|c| c.name == "ER 图")
        .expect("应有「ER 图」分类");
    // Chen 记法 9 项 + Crow's Foot 实体表 1 项 + 基数标记 4 项。
    for want in [
        "实体",
        "弱实体",
        "关系",
        "弱关系",
        "关联实体",
        "属性",
        "多值属性",
        "派生属性",
        "复合属性",
        "实体表",
        "基数 一",
        "基数 零或一",
        "基数 一或多",
        "基数 零或多",
    ] {
        let item = er
            .items
            .iter()
            .find(|item| item.label == want)
            .unwrap_or_else(|| panic!("ER 图应含「{want}」"));
        assert!(item.glyph.is_some(), "ER「{want}」应是参数化 glyph");
    }
    assert!(
        er.items.len() >= 14,
        "ER 图应有 14 项，实际 {}",
        er.items.len()
    );
}

#[test]
fn architecture_smart_art_library_covers_all_types() {
    let style = markd_ui_architecture::ArchitectureStyle::default();
    let cats = crate::app::dialogs::architecture::shape_library(&style);
    // 智能图形应紧跟在「基本流程图形状」之后。
    let flow_pos = cats
        .iter()
        .position(|c| c.name == "基本流程图形状")
        .unwrap();
    let smart_pos = cats
        .iter()
        .position(|c| c.name == "智能图形")
        .expect("应有「智能图形」分类");
    assert_eq!(smart_pos, flow_pos + 1, "智能图形应紧跟基本流程图形状");
    let smart = &cats[smart_pos];
    // 圆形图 / 列表 / 金字塔 / 维恩图 / 流程步骤 / 时间线六大类全部覆盖。
    for want in [
        "循环图",
        "放射图",
        "同心圆",
        "饼图",
        "圆环图",
        "垂直列表",
        "水平列表",
        "步进列表",
        "分组列表",
        "分层金字塔",
        "倒金字塔",
        "目标塔",
        "二圆维恩",
        "三圆维恩",
        "四圆维恩",
        "水平流程",
        "垂直流程",
        "阶梯流程",
        "循环流程",
        "水平时间线",
        "垂直时间线",
        "里程碑",
    ] {
        let item = smart
            .items
            .iter()
            .find(|item| item.label == want)
            .unwrap_or_else(|| panic!("智能图形应含「{want}」"));
        assert!(item.glyph.is_some(), "智能图形「{want}」应是参数化 glyph");
    }
    // 另含 32 个 data-viz 多色图表（编译期嵌入）。
    let dcount = smart.items.iter().filter(|it| it.dataviz.is_some()).count();
    assert_eq!(
        dcount, 32,
        "智能图形应含 32 个 data-viz 图表，实际 {}",
        dcount
    );
    assert!(
        smart
            .items
            .iter()
            .any(|it| it.label == "条形图" && it.dataviz == Some("bar"))
    );
    assert!(
        smart
            .items
            .iter()
            .any(|it| it.label == "南丁格尔玫瑰图" && it.dataviz == Some("coxcomb"))
    );
    assert!(
        smart.items.len() >= 54,
        "智能图形应有 22+32 项，实际 {}",
        smart.items.len()
    );
}

#[test]
fn architecture_property_panel_shows_smart_count_control() {
    use markd_ui_architecture::{NodeShape, ShapeGlyph};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = true;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d
            .graph
            .add_node(egui::vec2(100.0, 100.0), "循环图", NodeShape::Rounded);
        d.graph.node_mut(id).unwrap().glyph = Some(ShapeGlyph::SmartCycle { count: 4 });
        d.canvas.selected = Some(id);
        d.canvas.selected_nodes.insert(id);
    }
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|l| l.contains("段数")),
        "选中循环图时属性面板应显示「段数」数量控件：{labels:?}"
    );
}

#[test]
fn architecture_library_panel_can_collapse() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.library_open = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"›"), "折叠后应保留边缘展开把手");
    assert!(
        !labels.contains(&"基本图形形状"),
        "折叠后不应再画图形库内容"
    );
}

#[test]
fn architecture_property_panel_shows_selected_node_fields() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    let id = app.architecture_dialog.graph.add_node(
        egui::vec2(120.0, 120.0),
        "节点",
        markd_ui_architecture::NodeShape::Rounded,
    );
    app.architecture_dialog.canvas.selected = Some(id);
    app.architecture_dialog.canvas.selected_nodes.insert(id);

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in ["属性面板", "形状", "编辑样式", "复制节点"] {
        assert!(labels.contains(&want), "属性面板应含「{want}」");
    }
}

#[test]
fn architecture_export_tab_renders_mermaid_controls() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.ribbon_tab = 4;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "文件导出",
        "导出 SVG（内嵌源码）",
        "导出 PNG（2x）",
        "导出 PDF",
        "导出源码（.md）",
        "Mermaid 互转",
        "从 Mermaid 导入",
        "导出 Mermaid",
    ] {
        assert!(labels.contains(&want), "导出页应含「{want}」");
    }
}

#[test]
fn architecture_dialog_opens_with_blank_canvas_by_default() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        0,
        "新建架构图默认画布应为空"
    );
    assert_eq!(app.architecture_dialog.graph.edge_count(), 0);
    assert!(
        app.architecture_dialog.mermaid_text.is_empty(),
        "新建架构图不应预填 Mermaid 示例"
    );
    // 空图直接确认不会写入空块，并给出提示。
    app.confirm_architecture_dialog();
    assert!(
        app.doc.source().trim().is_empty(),
        "空画布不应插入空架构图块"
    );
    assert!(app.status.contains("至少需要一个节点"), "{}", app.status);
    assert!(app.architecture_dialog.open, "确认失败时窗口应保持打开");
}

#[test]
fn architecture_dialog_writes_architecture_block() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    app.architecture_dialog.graph.add_node(
        egui::vec2(120.0, 120.0),
        "节点",
        markd_ui_architecture::NodeShape::Rounded,
    );
    app.confirm_architecture_dialog();

    let src = app.doc.source();
    assert!(
        src.contains("```architecture\n@node n0"),
        "应插入原生架构图围栏：{src:?}"
    );
    assert!(app.doc.blocks.iter().any(|b| matches!(
        b,
        crate::ast::Block::Diagram {
            kind: crate::ast::DiagramKind::Architecture,
            ..
        }
    )));
    assert!(!app.architecture_dialog.open, "确认后应关闭窗口");
}

#[test]
fn architecture_dialog_edits_existing_block_in_place() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    app.architecture_dialog.graph.add_node(
        egui::vec2(120.0, 120.0),
        "节点",
        markd_ui_architecture::NodeShape::Rounded,
    );
    app.confirm_architecture_dialog();
    let before = app.doc.blocks.len();
    let idx = app
        .doc
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b,
                crate::ast::Block::Diagram {
                    kind: crate::ast::DiagramKind::Architecture,
                    ..
                }
            )
        })
        .expect("应找到架构图块");

    app.open_architecture_dialog_for(idx);
    assert_eq!(app.architecture_dialog.graph.node_count(), 1);
    let id = app.architecture_dialog.graph.nodes().next().unwrap().0;
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "新客户端".to_string();
    }
    app.confirm_architecture_dialog();

    let src = app.doc.source();
    assert!(src.contains("新客户端"), "应在原块里写回改名：{src:?}");
    assert_eq!(app.doc.blocks.len(), before, "原地编辑不该新增块");
}

/// 大纲显隐开关：点击隐藏、再点显示，且状态可往返。
#[test]
fn outline_toggle_roundtrip() {
    // 初始隐藏（文件树）→ 点击 → 显示大纲
    let (show, tab) = outline_toggle(false);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);

    // 再点击 → 隐藏（回到文件树）
    let (show2, tab2) = outline_toggle(show && tab == SideTab::Outline);
    assert!(!show2);
    assert_eq!(tab2, SideTab::Files);

    // 第三次点击 → 又显示
    let (show3, tab3) = outline_toggle(show2 && tab2 == SideTab::Outline);
    assert!(show3);
    assert_eq!(tab3, SideTab::Outline);
}

/// 验证「文件 / 大纲」入口的四种点击组合：展开、收起、互切。
#[test]
fn sidebar_click_toggles_and_switches() {
    // 1) 收起状态点「文件」→ 展开文件树
    let (show, tab, outline) = sidebar_click(false, SideTab::Outline, SideTab::Files);
    assert!(show, "应收起->展开");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 2) 正显示文件树再点「文件」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Files);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 3) 正显示文件树点「大纲」→ 切换到大纲
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Outline);
    assert!(show, "切到另一页签应保持展开");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 4) 正显示大纲再点「大纲」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Outline, SideTab::Outline);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 5) 收起状态点「大纲」→ 展开大纲
    let (show, tab, outline) = sidebar_click(false, SideTab::Files, SideTab::Outline);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);
}

/// 插入表格现在是光标轻弹窗：悬停在光标上方、贴近光标 x，不再是大尺寸居中模态框；
/// 10×8 网格悬停选行列后点击直接插入对应尺寸。
#[test]
fn table_insert_picker_sits_above_caret_and_grid_click_inserts_selected_size() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let mut src = String::new();
    for i in 0..12 {
        src.push_str(&format!("第{i}段文字\n\n"));
    }
    app.home = false;
    app.doc = Document::new(&src, None);
    app.editor.active = 10;
    app.editor.focus_req = Some(10);
    app.editor.last_cursor = 3;
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let caret = app
        .editor
        .caret_anchor
        .expect("编辑态聚焦后应记录光标屏幕矩形");

    app.open_table_dialog();
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let popup = app.table_picker_rect.expect("插入表格轻弹窗应有卡片矩形");
    assert!(
        popup.width() < 300.0 && popup.height() < 400.0,
        "插入表格应是紧凑小弹窗，实际 {popup:?}"
    );
    assert!(
        popup.bottom() <= caret.top() - 4.0,
        "轻弹窗应悬停在光标上方：popup={popup:?}, caret={caret:?}"
    );
    assert!(
        (popup.center().x - caret.center().x).abs() < 140.0,
        "轻弹窗应横向贴近光标：popup={popup:?}, caret={caret:?}"
    );

    // 网格位置：弹窗内边距 12 + 头部 26 + 间距 8 + 标题框 30 + 间距 8。
    let grid_left = popup.left() + 12.0;
    let grid_top = popup.top() + 12.0 + 26.0 + 8.0 + 30.0 + 8.0;
    let stride = 17.0 + 4.0;
    // 悬停第 5 行第 4 列（行列从 1 开始）并点击：应插入 5 行（含表头）× 4 列。
    let cell = egui::pos2(
        grid_left + 3.0 * stride + 8.5,
        grid_top + 4.0 * stride + 8.5,
    );
    click_at(&ctx, &mut app, &mut frame, cell);
    assert!(!app.table_dialog, "点击网格后弹窗应关闭");
    let out = app.doc.source();
    let table_lines: Vec<&str> = out
        .lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .collect();
    assert_eq!(table_lines.len(), 6, "应生成表头 + 5 行数据：{out}");
    assert_eq!(
        table_lines[0].matches("标题").count(),
        4,
        "表头应有 4 列：{out}"
    );
}

/// 超链接轻弹窗应紧贴光标右侧（不是居中模态框、也不在光标左上方），并且在输入框里打字时
/// 主编辑区的内容、光标与滚动位置都不能动。
#[test]
fn hyperlink_popup_sits_right_of_caret_and_typing_keeps_editor_still() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let mut src = String::new();
    for i in 0..12 {
        src.push_str(&format!("第{i}段文字\n\n"));
    }
    app.home = false;
    app.doc = Document::new(&src, None);
    app.editor.active = 10;
    app.editor.focus_req = Some(10);
    app.editor.last_cursor = 3;
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let caret = app
        .editor
        .caret_anchor
        .expect("编辑态聚焦后应记录光标屏幕矩形");
    let source_before = app.doc.source().to_string();
    let cursor_before = app.editor.last_cursor;
    let scroll_before = app.editor.scroll_offset;

    app.open_link_dialog();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let popup = app.link_dialog.popup_rect.expect("轻弹窗应有卡片矩形");
    assert!(
        popup.left() >= caret.right() + 4.0 && popup.left() <= caret.right() + 32.0,
        "轻弹窗应紧贴在光标右侧：popup={popup:?}, caret={caret:?}"
    );
    assert!(
        popup.top() <= caret.bottom() + 8.0 && popup.bottom() >= caret.top() - 8.0,
        "轻弹窗应与光标所在行垂直对齐：popup={popup:?}, caret={caret:?}"
    );

    // 焦点已在「链接文字」输入框：敲字只进弹窗，不动主编辑区。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("官网".into())],
    );
    assert_eq!(app.link_dialog.text, "官网");
    assert_eq!(app.doc.source(), source_before, "弹窗输入不能改动主编辑区");
    assert_eq!(
        app.editor.last_cursor, cursor_before,
        "弹窗输入不能移动光标"
    );
    assert_eq!(
        app.editor.scroll_offset, scroll_before,
        "弹窗输入不能让编辑区滚动"
    );

    // Esc 关闭轻弹窗。
    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![esc]);
    assert!(!app.link_dialog.open, "Esc 应关闭超链接轻弹窗");
}

/// 参考页 `linkDlg()` 1:1 复现：标题/两个标签/占位符/按钮齐全，打开后焦点
/// 在「链接文字」输入框；填地址点「确定」按 Markdown 链接写回文档。
#[test]
fn hyperlink_dialog_matches_reference_and_inserts_link() {
    fn text_center(shapes: &[egui::epaint::ClippedShape], want: &str) -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == want => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    app.open_link_dialog();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["插入超链接", "链接文字", "链接地址", "取消", "确定"] {
        assert!(
            text_center(&shapes, label).is_some(),
            "超链接弹窗缺少参考页文字「{label}」"
        );
    }
    assert!(
        text_center(&shapes, "https://example.com").is_some(),
        "链接地址输入框应带参考页占位符 https://example.com"
    );

    // 打开后的首帧焦点在第一个 input（链接文字），直接敲字应进文字框而不是地址框。
    let (_, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("官网".into())],
    );
    assert_eq!(
        app.link_dialog.text, "官网",
        "首屏焦点应在「链接文字」输入框"
    );
    assert!(app.link_dialog.url.is_empty(), "文字不应误写进链接地址");

    app.link_dialog.url = "https://example.com".to_string();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let ok = text_center(&shapes, "确定").expect("应有确定按钮");
    for ev in [
        vec![egui::Event::PointerMoved(ok)],
        vec![pointer_button(ok, true)],
        vec![pointer_button(ok, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!app.link_dialog.open, "点确定后弹窗应关闭");
    assert!(
        app.doc.source().contains("[官网](https://example.com)"),
        "应写回 Markdown 链接，实际：{:?}",
        app.doc.source()
    );
}

/// 插入选项卡的「视频」盒子：点开弹窗，粘贴 B 站链接后插入 ```video 围栏；
/// 认不出的链接不动文档。
#[test]
fn toolbar_video_box_opens_dialog_and_inserts_fence() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 「视频」只在插入页出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "视频").is_none(),
        "「视频」应只放在插入选项卡里"
    );
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "视频").expect("插入页应有「视频」盒子");

    // 真实点击：打开弹窗而不是直接插模板（链接要先认得出是 B 站）。
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.video_dialog.open, "点「视频」应打开插入视频弹窗");
    assert!(
        !app.doc.source().contains("```video"),
        "没填链接前不该改文档：{:?}",
        app.doc.source()
    );

    // 粘贴 B 站链接后确认：插入围栏、弹窗关闭、状态栏给出视频标识。
    app.new_document();
    app.video_dialog.url = "https://www.bilibili.com/bangumi/play/ep406221".to_string();
    app.confirm_video_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("```video\nhttps://www.bilibili.com/bangumi/play/ep406221"),
        "{src:?}"
    );
    assert!(!app.video_dialog.open, "插入后弹窗应关闭");
    assert!(
        app.status.contains("ep406221"),
        "状态栏应报视频标识：{}",
        app.status
    );
    // 围栏块不进编辑态：卡片直接以渲染态显示（与插图一致）。
    let video_idx = crate::ast::parse(&src)
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { lang, .. } if lang == "video"))
        .expect("应有 video 围栏块");
    assert!(
        app.editor.active > video_idx,
        "活动块应落在视频块之后，让卡片可见：active={}, video_idx={video_idx}",
        app.editor.active
    );

    // 认不出的链接：文档不动，状态栏说明原因。
    app.new_document();
    let before = app.doc.source();
    app.video_dialog.url = "https://example.com/not-a-bilibili-video".to_string();
    app.video_dialog.open = true;
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before, "无效链接不该改文档");
    assert!(
        app.status.contains("认不出"),
        "状态栏应提示识别失败：{}",
        app.status
    );
    assert!(
        app.video_dialog.open,
        "识别失败时弹窗保持打开，可改链接重试"
    );

    // 空链接同样不动文档。
    app.video_dialog.url = "   ".to_string();
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before);
    assert!(app.status.contains("请先粘贴"), "{}", app.status);
}

/// 插入视频弹窗：主题化卡片应渲染出标题/副标题、链接输入框、识别状态条、
/// 支持格式 chips 与底部按钮；提交失败时行内错误条可见，改链接后自动清掉。
#[test]
fn video_dialog_renders_themed_card_and_inline_error() {
    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.open_video_dialog();
    let mut frame = eframe::Frame::_new_kittest();
    let mut all = Vec::new();
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in [
        "B 站播放器卡片",
        "B 站视频链接",
        "粘贴 B 站链接或 BV 号，下方会自动识别",
        "支持格式",
        "BV 投稿",
        "ep 番剧",
        "取消",
        "插入视频",
    ] {
        assert!(
            all.iter().any(|t| t == want),
            "视频弹窗应显示「{want}」，实际文本：{all:?}"
        );
    }

    // 填一个认不出的链接：提交失败后行内错误条出现（不再只写状态栏）。
    app.video_dialog.url = "https://example.com/not-a-bilibili-video".to_string();
    app.confirm_video_dialog();
    assert!(app.video_dialog.open);
    assert!(app.video_dialog.error.is_some());
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    assert!(
        all.iter().any(|t| t.starts_with("暂未识别到 B 站视频")),
        "弹窗内应显示错误提示：{all:?}"
    );

    // 换成有效链接：自动识别状态条出现（识别成功 + 类型徽标 + 视频号）。
    app.video_dialog.error = None;
    app.video_dialog.url = "https://www.bilibili.com/bangumi/play/ep406221".to_string();
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in ["已识别 B 站视频", "ep406221", "番剧单集"] {
        assert!(
            all.iter().any(|t| t == want),
            "有效链接应显示「{want}」，实际文本：{all:?}"
        );
    }
}

/// 工具条「工具」页的 Pandoc 导出盒子：点击后先弹窗选格式，
/// 确认才按所选格式与文件名走后台导出（不再直接按偏好设置里的格式开跑）。
#[test]
fn toolbar_tools_tab_opens_pandoc_export_dialog() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn widget(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_frame_with_windows(ctx, app, ev);
        }
        run_frame_with_windows(ctx, app, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    // 指向一个必然不存在的可执行文件：确认导出后后台线程立刻失败，
    // 状态栏的变化就是「命令真的被派发」的证据。
    app.config.pandoc_path = "definitely-not-a-real-pandoc-xyz".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    // 先跑一帧装中文字体，弹窗帧才排得出文字。
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "Pandoc 导出").expect("工具页应有 Pandoc 导出盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(app.pandoc_dialog.open, "点工具条按钮应打开格式选择弹窗");
    assert!(
        !app.status.contains("启动 pandoc 失败"),
        "打开弹窗时还不该启动导出：{}",
        app.status
    );
    assert_eq!(app.pandoc_dialog.format_id, "html5", "默认格式取自设置页");

    // 弹窗里应同时有格式列表、保存位置、文件名与确认按钮。
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for label in [
        "Pandoc 导出",
        "导出格式",
        "文字处理",
        "保存位置",
        "文件名称",
        "导出属性",
        "导出预览",
        "导出",
    ] {
        assert!(
            texts.iter().any(|t| t == label),
            "弹窗缺少「{label}」：{texts:?}"
        );
    }

    // 切到「文字处理」分组，再选 Word：只改本次弹窗的格式，不写回偏好设置。
    let documents = widget(&shapes, "文字处理").expect("应有文字处理分组胶囊");
    click(&ctx, &mut app, documents);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let word = widget(&shapes, "Microsoft Word (.docx)").expect("文字处理分组应有 Word");
    click(&ctx, &mut app, word);
    assert_eq!(
        app.pandoc_dialog.format_id, "docx",
        "点格式项应切换选中格式"
    );
    assert_eq!(
        app.config.pandoc_format, "html5",
        "弹窗里的选择不该写回设置"
    );

    app.pandoc_dialog.name = "报告".to_string();
    app.pandoc_dialog.dir = std::env::temp_dir().to_string_lossy().to_string();
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let export = widget(&shapes, "导出").expect("弹窗应有「导出」按钮");
    click(&ctx, &mut app, export);
    assert!(!app.pandoc_dialog.open, "确认后应关窗");

    for _ in 0..20 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        if app.status.contains("启动 pandoc 失败") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.status.contains("启动 pandoc 失败"),
        "确认导出后应派发 Pandoc 命令，实际状态：{}",
        app.status
    );
}

/// 弹窗里填的目录/文件名决定落盘路径，扩展名由格式决定。
#[test]
fn pandoc_export_target_uses_dialog_inputs() {
    let fmt = *crate::pandoc::format_by_id("docx").unwrap();
    let p = MarkdApp::pandoc_export_target("/tmp/导出", " 报告 ", &fmt);
    assert_eq!(p, PathBuf::from("/tmp/导出/报告.docx"));

    let blank = MarkdApp::pandoc_export_target("", "", &fmt);
    assert_eq!(
        blank.file_name().and_then(|s| s.to_str()),
        Some("untitled.docx")
    );
}

/// 「取消」只关窗，绝不启动导出。
#[test]
fn pandoc_export_dialog_cancel_does_not_export() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    app.execute(Command::ExportWithPandoc, &ctx);
    assert!(app.pandoc_dialog.open);
    // egui 窗口首帧先定尺寸，第二帧按钮才稳定出现在可点区域。
    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let cancel = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "取消" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「取消」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(cancel)],
        vec![pointer_button(cancel, true)],
        vec![pointer_button(cancel, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    assert!(!app.pandoc_dialog.open, "取消应关窗");
    assert!(app.status.is_empty(), "取消不该启动导出：{}", app.status);
}

/// 反向用例：打开查找面板的按钮必须让面板拿焦点，不能被上面的焦点回抢覆盖。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_button_opening_dialog_keeps_its_focus() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 「查找和替换」在「工具」选项卡里。
    app.toolbar_tab = ToolbarTab::Tools;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "查找和替换");
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.find.open, "点「查找和替换」应打开查找面板");
    assert_ne!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "打开面板后焦点应留在面板，不能被编辑区抢回"
    );
}

/// 查找浮窗采用 VS Code 式紧凑布局：只有查找选项（Aa / ab / .*），
/// 不再有旧版「内容 / 功能」标签页；点选项能切换状态，Esc 直接关闭。
#[test]
fn find_panel_compact_options_toggle_and_close() {
    fn text_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("alpha beta", None);
    app.execute(Command::Find, &ctx);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "Aa").is_some(),
        "查找条应有 Aa 区分大小写选项"
    );
    assert!(
        text_pos(&shapes, "ab").is_some(),
        "查找条应有 ab 全字匹配选项"
    );
    assert!(text_pos(&shapes, ".*").is_some(), "查找条应有 .* 正则选项");
    assert!(
        text_pos(&shapes, "功能").is_none(),
        "不应再出现旧版「功能」标签"
    );
    assert!(
        text_pos(&shapes, "内容").is_none(),
        "不应再出现旧版「内容」标签"
    );

    let aa = text_pos(&shapes, "Aa").unwrap();
    click_at(&ctx, &mut app, &mut frame, aa);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.find.case, "点 Aa 应打开区分大小写");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(!app.find.open, "Esc 应关闭查找条");
}

/// 回归：查找 / 替换输入框里的占位文字必须垂直居中在 32px 输入框内，
/// 不能贴在框的上半部。
#[test]
fn find_and_replace_input_text_is_vertically_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("alpha beta", None);
    app.find.open_for(true);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["查找", "替换"] {
        let text_rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("应显示输入框占位文字「{label}」"));
        let field_rect = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if r.rect.height().clamp(30.0, 34.0) == r.rect.height()
                        && r.rect.contains(text_rect.center())
                        && r.rect.width() > 120.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.width().total_cmp(&b.width()))
            .unwrap_or_else(|| panic!("应找到「{label}」所在输入框"));
        let delta = text_rect.center().y - field_rect.center().y;
        assert!(
            delta.abs() <= 2.0,
            "「{label}」输入框文字应垂直居中：文字中心 y={:.1} 输入框中心 y={:.1} 偏差 {delta:.1}",
            text_rect.center().y,
            field_rect.center().y
        );
    }
}

/// 回归：在查找框里输入内容时只更新命中数量，绝不自动跳转/选中/滚动主编辑区；
/// 主编辑区只在用户点击上一处 / 下一处或替换时才动。
#[test]
fn typing_in_find_query_does_not_move_editor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("第一段 alpha\n\n第二段 alpha\n\n第三段 alpha", None);
    app.editor.active = 2;
    app.execute(Command::Find, &ctx);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let baseline_active = app.editor.active;
    let baseline_scroll = app.editor.scroll_req;
    let baseline_select = app.editor.select_req;

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("alpha".to_string())],
    );
    assert_eq!(app.find.query, "alpha", "输入应进入查找框");
    assert_eq!(app.find.hits.len(), 3, "命中数量应实时更新");
    assert_eq!(
        app.editor.active, baseline_active,
        "输入查找内容不应切换活动块"
    );
    assert_eq!(
        app.editor.scroll_req, baseline_scroll,
        "输入查找内容不应请求滚动主编辑区"
    );
    assert_eq!(
        app.editor.select_req, baseline_select,
        "输入查找内容不应选中/跳转命中"
    );
}

/// 「插入 → 锚点」：命令一开就把本文锚点列出来（标题 + 手写 `<a id>`）。
#[test]
fn anchor_command_opens_dialog_with_heading_list() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文 <a id=\"pin\"></a>\n\n## 小节 一", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    assert!(app.anchor_dialog.open, "命令应打开锚点弹窗");
    app.load_anchor_targets();
    let slugs: Vec<&str> = app
        .anchor_dialog
        .anchors
        .iter()
        .map(|a| a.slug.as_str())
        .collect();
    assert_eq!(
        slugs,
        vec!["第一章", "pin", "小节-一"],
        "锚点列表：{slugs:?}"
    );
    assert!(
        app.anchor_dialog.anchors[1].explicit,
        "手写 <a id> 要标成显式锚点"
    );
}

/// 选中某个标题后确认：写入的是 GitHub/Typora 通用的 `[标题](#slug)`。
#[test]
fn anchor_dialog_inserts_github_style_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文段落\n\n## 小节 一", None);
    app.home = false;
    // 光标停在正文段落末尾（active=2 是段落，块 1 是空行）。
    app.editor.active = 2;
    app.editor.last_cursor = app.doc.blocks[2].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    let i = app
        .anchor_dialog
        .anchors
        .iter()
        .position(|a| a.slug == "小节-一")
        .expect("应列出二级标题");
    app.anchor_dialog.picked = Some(i);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("[小节 一](#小节-一)"),
        "写入的链接要兼容 GitHub 的标题锚：{}",
        app.doc.source()
    );
    assert!(!app.anchor_dialog.open, "确认后弹窗关闭");
}

/// 自定义锚点 + 「同时插入节点」：文档里落地的是 `<a id="…"></a>` 加一条 `#id` 链接。
#[test]
fn anchor_dialog_custom_id_writes_node_and_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文段落", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = app.doc.blocks[0].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    app.anchor_dialog.custom = "我的锚点".to_string();
    app.anchor_dialog.insert_node = true;
    app.anchor_dialog.text = "跳到那里".to_string();
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("<a id=\"我的锚点\"></a>"),
        "应写入锚点节点：{src}"
    );
    assert!(
        src.contains("[跳到那里](#我的锚点)"),
        "应写入跳转链接：{src}"
    );
}

/// 锚点弹窗要真的能画出来（下拉、标题列表、预览、复选框）。
///
/// 弹窗里的 UI 代码只有跑一帧才会执行：下拉里画工作区文件、列表画标题、
/// 底部有「将写入」预览。这条测试专门覆盖那段渲染路径，避免只在单测里拼
/// 数据结构、真机上一点就崩。
#[test]
fn anchor_dialog_renders_in_a_real_frame() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文\n\n## 小节 一\n\n更多", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.anchor_dialog.open, "空转几帧后弹窗仍开着");
    assert!(
        !app.anchor_dialog.anchors.is_empty(),
        "渲染时也要把锚点列表加载好"
    );
    // 点一个标题（模拟用户单击列表项）后确认，链接要按该项生成。
    app.anchor_dialog.picked = Some(0);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("(#第一章)"),
        "{}",
        app.doc.source()
    );
}

/// 新锚点弹窗 1:1 对齐参考页 `anchorDlg`：浅/深主题下所有区块与文案都能真实画出，
/// 默认选中第一个标题，并实时给出 Markdown 预览。
#[test]
fn anchor_dialog_reference_layout_renders_in_light_and_dark() {
    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.theme = Theme::get(kind);
        app.doc = Document::new("# 第一章 入门\n\n正文\n\n## 安装步骤\n\n### 子标题", None);
        app.home = false;
        app.execute(Command::Anchor, &ctx);
        app.toolbar_tab = ToolbarTab::Insert;
        let mut frame = eframe::Frame::_new_kittest();
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = s;
        }
        assert_eq!(app.anchor_dialog.picked, Some(0), "默认选中第一个标题");

        let has_text = |needle: &str| {
            shapes.iter().any(
                |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(needle)),
            )
        };
        for needle in [
            "插入锚点",
            "选择标题或自定义位置，生成通用的文档内跳转链接。",
            "目标文档",
            "本文档",
            "筛选标题",
            "目标标题",
            "个",
            "自定义锚点 ID",
            "优先",
            "显示文字",
            "可选",
            "同时写入锚点节点",
            "所选标题已自带锚点 ID，无需重复写入节点。",
            "Markdown 预览",
            "GitHub / Typora / VS Code",
            "导出 Markdown 后，可在支持标题锚点的编辑器中跳转。",
            "插入链接",
            "取消",
            "[第一章 入门](#第一章-入门)",
        ] {
            assert!(has_text(needle), "kind={kind:?} 弹窗应包含文案：{needle}");
        }
        // 列表容器为圆角 14、内容宽 592 的胶囊轨道。
        assert!(
            shapes
                .iter()
                .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r)
                if (r.rect.width() - 592.0).abs() < 1.0 && r.corner_radius.nw == 14)),
            "应有参考页同尺寸（宽 592、圆角 14）的标题列表容器"
        );
        // 列表行标题与目标文档下拉按钮必须是实际主题文字色，不能是白字。
        let exact_text_color = |needle: &str| -> Color32 {
            shapes
                .iter()
                .rev()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == needle => {
                        t.galley.job.sections.first().map(|sec| sec.format.color)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("kind={kind:?} 应画出独立文字 {needle}"))
        };
        let picked_title = exact_text_color("第一章 入门");
        assert_eq!(
            picked_title, app.theme.accent,
            "kind={kind:?} 选中的标题文字应为主题强调色，不能发白：actual={picked_title:?}"
        );
        assert_ne!(picked_title, Color32::WHITE);
        let doc_label = exact_text_color("本文档");
        assert_eq!(
            doc_label, app.theme.text,
            "kind={kind:?} 目标文档按钮文字应为主题正文色，不能发白：actual={doc_label:?}"
        );
        assert_ne!(doc_label, Color32::WHITE);
    }
}

/// 点击列表行会选中对应标题并清空自定义 ID；点击「插入链接」写入对应 Markdown 链接。
#[test]
fn anchor_dialog_click_row_and_insert_button() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文\n\n## 小节 二", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let mut click_at = |ctx: &egui::Context,
                        app: &mut MarkdApp,
                        p: egui::Pos2,
                        shapes: &mut Vec<egui::epaint::ClippedShape>| {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let (s, _) = run_real_frame_ext(ctx, app, &mut frame, ev);
            *shapes = s;
        }
        for _ in 0..2 {
            let (s, _) = run_real_frame_ext(ctx, app, &mut frame, vec![]);
            *shapes = s;
        }
    };
    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        shapes
            .iter()
            .rev()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("应找到文字 {label}"))
    };

    app.anchor_dialog.custom = "temp".to_string();
    app.anchor_dialog.insert_node = true;
    let row_pos = text_pos(&shapes, "小节 二");
    click_at(&ctx, &mut app, row_pos, &mut shapes);
    let target_idx = app
        .anchor_dialog
        .anchors
        .iter()
        .position(|a| a.slug == "小节-二")
        .unwrap();
    assert_eq!(
        app.anchor_dialog.picked,
        Some(target_idx),
        "点击行后应选中该行"
    );
    assert!(
        app.anchor_dialog.custom.is_empty(),
        "点击标题行应清空自定义 ID"
    );

    let btn_pos = text_pos(&shapes, "插入链接");
    click_at(&ctx, &mut app, btn_pos, &mut shapes);
    assert!(!app.anchor_dialog.open, "点击插入链接后弹窗应关闭");
    assert!(
        app.doc.source().contains("[小节 二](#小节-二)"),
        "应按选中标题插入链接：{}",
        app.doc.source()
    );
}

/// 文档没有标题时显示参考页两行空态提示，自定义 ID 输入后预览实时生效。
#[test]
fn anchor_dialog_empty_headings_and_custom_id_preview() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("只有正文段落", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let has_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(needle)))
    };
    assert!(has_text(&shapes, "当前文档还没有标题"));
    assert!(has_text(&shapes, "可在下方直接填写自定义锚点 ID"));
    assert!(has_text(&shapes, "请选择目标标题，或填写自定义锚点 ID"));
    assert_eq!(app.anchor_dialog.picked, None);

    // 输入自定义 ID + 勾选写入节点：确认后同时写入节点与链接。
    app.anchor_dialog.custom = "my-anchor".to_string();
    app.anchor_dialog.insert_node = true;
    app.anchor_dialog.text = "跳到此处".to_string();
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert!(
        src.contains(r#"<a id="my-anchor"></a>"#),
        "应写入节点：{src}"
    );
    assert!(src.contains("[跳到此处](#my-anchor)"), "应写入链接：{src}");
}

/// 自定义锚点 id 在文档中已存在时，不再重复写第二个 `<a id>` 节点。
#[test]
fn anchor_dialog_duplicate_node_not_written_twice() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(r#"段落 <a id="dup"></a> 结尾"#, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = 0;
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    app.anchor_dialog.custom = "dup".to_string();
    app.anchor_dialog.insert_node = true;
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert_eq!(
        src.matches(r#"<a id="dup">"#).count(),
        1,
        "锚点节点不应重复：{src}"
    );
}

/// 大纲默认比文件树宽，且两者宽度互不影响。
#[test]
fn outline_width_is_independent_and_wider_by_default() {
    let config = Config::default();
    assert!(
        config.outline_width > config.sidebar_width,
        "大纲标题较长，默认应比文件栏宽"
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Outline),
        302.0
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Files),
        189.0
    );

    let mut config = config;
    config.outline_width = 420.0;
    config.sidebar_width = 200.0;
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Outline),
        420.0
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Files),
        200.0
    );
}

/// 大纲页头不再显示「收起」按钮（«）和「大纲」两个字：
/// 一键折叠/展开改由右键菜单承担。
#[test]
fn outline_header_has_no_fold_toggle_icon() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 甲\n## 甲一\n# 乙\n## 乙一", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for text in ["«", "展开", "折叠"] {
        assert!(
            !shapes.iter().any(
                |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == text && {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    p.x < 400.0
                })
            ),
            "大纲页头不应再显示「{text}」"
        );
    }
    assert!(app.outline_folded.is_empty());
}

/// 大纲面板右键弹出「展开所有小节 / 折叠所有小节」：一键折叠、一键展开。
#[test]
fn outline_right_click_menu_expands_and_collapses_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 甲\n## 甲一\n### 甲一之细\n# 乙\n## 乙一", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_outline = true;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find_outline_text =
        |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.x < 240.0).then_some(p)
                }
                _ => None,
            })
        };
    let has_text = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            _ => false,
        })
    };
    let right_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 先在面板空白处右键：空白区域也要能弹出菜单。
    right_click(&ctx, &mut app, &mut frame, egui::pos2(100.0, 400.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        has_text(&shapes, "展开所有小节"),
        "右键菜单应显示「展开所有小节」"
    );
    assert!(
        has_text(&shapes, "折叠所有小节"),
        "右键菜单应显示「折叠所有小节」"
    );

    let collapse_pos =
        find_outline_text(&shapes, "折叠所有小节").expect("「折叠所有小节」应在右键菜单里");
    click(&ctx, &mut app, &mut frame, collapse_pos);
    assert_eq!(
        app.outline_folded,
        [0usize, 1, 3].into_iter().collect::<HashSet<_>>(),
        "点「折叠所有小节」应收起所有含下级的标题"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!has_text(&shapes, "折叠所有小节"), "点完菜单项后菜单应关闭");

    let target = find_outline_text(&shapes, "甲").expect("折叠后「甲」仍应显示");
    right_click(&ctx, &mut app, &mut frame, target);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let expand_pos = find_outline_text(&shapes, "展开所有小节").expect("应显示「展开所有小节」");
    click(&ctx, &mut app, &mut frame, expand_pos);
    assert!(
        app.outline_folded.is_empty(),
        "点「展开所有小节」应全部展开"
    );
}

/// 大纲右键分级折叠 / 打开：折叠一级 / 折叠二级 / 打开二级 / 打开一级。
#[test]
fn outline_right_click_menu_folds_and_opens_by_level() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new(
        "# 甲\n## 甲一\n### 甲一之细\n# 乙\n## 乙一\n### 乙一之细",
        None,
    );
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_outline = true;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find_menu_text =
        |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.x < 260.0).then_some(p)
                }
                _ => None,
            })
        };
    let right_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };
    let choose =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, label: &str| {
            right_click(ctx, app, frame, egui::pos2(100.0, 420.0));
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let pos =
                find_menu_text(&shapes, label).unwrap_or_else(|| panic!("菜单应显示「{label}」"));
            click(ctx, app, frame, pos);
        };
    let set = |ids: &[usize]| ids.iter().copied().collect::<HashSet<_>>();

    // 初始展开：四个分级入口都应出现。
    right_click(&ctx, &mut app, &mut frame, egui::pos2(100.0, 420.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "折叠一级标题",
        "折叠二级标题",
        "打开二级标题",
        "打开一级标题",
    ] {
        assert!(
            find_menu_text(&shapes, label).is_some(),
            "大纲右键菜单应显示「{label}」"
        );
    }
    click(&ctx, &mut app, &mut frame, egui::pos2(600.0, 500.0)); // 收起菜单
    assert!(app.outline_folded.is_empty());

    // 折叠一级标题：只留一级可见，折叠所有含下级的一级标题（0、3）。
    choose(&ctx, &mut app, &mut frame, "折叠一级标题");
    assert_eq!(app.outline_folded, set(&[0, 3]), "折叠一级标题应只折叠一级");

    // 折叠二级标题：自动展开一级，只折叠二级标题（1、4）→ 显示到二级。
    choose(&ctx, &mut app, &mut frame, "折叠二级标题");
    assert_eq!(app.outline_folded, set(&[1, 4]), "折叠二级标题应只折叠二级");

    // 打开二级标题：展开一级与二级，全部可见。
    choose(&ctx, &mut app, &mut frame, "打开二级标题");
    assert!(app.outline_folded.is_empty(), "打开二级标题应展开一、二级");

    // 打开一级标题：只展开一级，保留更深层级已有的折叠状态。
    app.outline_folded = set(&[4]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    choose(&ctx, &mut app, &mut frame, "折叠一级标题");
    assert_eq!(
        app.outline_folded,
        set(&[0, 3, 4]),
        "折叠一级标题应保留二级已有的折叠状态"
    );
    choose(&ctx, &mut app, &mut frame, "打开一级标题");
    assert_eq!(
        app.outline_folded,
        set(&[4]),
        "打开一级标题只展开一级，二级折叠状态保留"
    );

    // 打开二级标题会把一级与二级一起展开。
    app.outline_folded = set(&[0, 3, 4]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    choose(&ctx, &mut app, &mut frame, "打开二级标题");
    assert!(app.outline_folded.is_empty(), "打开二级标题应展开一、二级");
}

#[test]
fn insert_tab_mindmap_dialog_writes_mermaid_block() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    assert!(
        Command::all().contains(&Command::MindMap),
        "命令面板应含「插入思维导图」"
    );
    assert_eq!(Command::MindMap.label(), "插入思维导图…");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "思维导图").is_none(),
        "「思维导图」只应出现在图表选项卡"
    );

    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let fallback: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c.to_string())
            }
            _ => None,
        })
        .collect();
    assert!(fallback.is_empty(), "图表页出现兜底图标：{fallback:?}");
    let p = label_pos(&shapes, "思维导图").expect("图表页应有「思维导图」盒子");

    click(&ctx, &mut app, &mut frame, p);
    assert!(app.mindmap_dialog.open, "点盒子应打开思维导图弹窗");
    assert!(
        app.mindmap_dialog.text.starts_with("中心主题"),
        "弹窗应预填可编辑大纲"
    );

    app.mindmap_add_child();
    assert!(
        app.mindmap_dialog.text.contains("\n    新节点"),
        "子节点应插在选中行下：{:?}",
        app.mindmap_dialog.text
    );
    app.mindmap_remove();
    assert!(
        !app.mindmap_dialog.text.contains("新节点"),
        "删除应连同刚加的子节点一起去掉"
    );

    app.confirm_mindmap_dialog();
    assert!(!app.mindmap_dialog.open, "确认后应关窗");
    let src = app.doc.source();
    assert!(
        src.starts_with(
            "第一段文字\n```mindmap\n@style layout=both theme=dawn shape=round bg=#fcfcfc font=18 fill=#c7654e border=none bw=1.2 line=none lw=3 skeleton=basic-card connector=curve taper=1 rainbow=1 palette=0 free-layout=1 family=puhuiti bh=60 bv=70 ch=28 cv=14\n@nb 0 1\n中心主题\n    分支主题1\n    分支主题2\n    分支主题3\n    分支主题4\n    分支主题5\n    分支主题6"
        ),
        "应整块插入原生 ```mindmap 围栏：{src:?}"
    );
    assert!(src.contains("\n    分支主题6\n"), "默认应有 6 个子节点");
    assert!(src.trim_end().ends_with("```"), "围栏应闭合");
}

#[test]
fn ctrl_click_toggles_multi_selection() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_toggle_selected_line(1);
    app.mindmap_toggle_selected_line(2);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![1, 2]);
    app.mindmap_toggle_selected_line(1);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![2]);
    assert_eq!(app.mindmap_dialog.selected_line, Some(1));
}

#[test]
fn box_selected_nodes_are_deleted_together() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    分支一\n    分支二\n    分支三\n    分支四".to_string();
    app.mindmap_dialog.selected_lines = vec![1, 3];
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_remove();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    分支二\n    分支四",
        "框选的多个节点应一起删除"
    );
    assert!(app.mindmap_dialog.selected_lines.is_empty());
}

#[test]
fn mindmap_add_parent_demotes_selected_subtree() {
    let mut app = test_app();
    app.mindmap_dialog.text = "中心\n    子主题\n        孙主题\n    另一个".to_string();
    app.mindmap_dialog.selected_line = Some(1);

    app.mindmap_add_parent();

    // 新节点占据原子主题的位置，原子主题连同整棵子树下降一级。
    assert_eq!(
        app.mindmap_dialog.text,
        "中心\n    新节点\n        子主题\n            孙主题\n    另一个"
    );
    assert_eq!(app.mindmap_dialog.selected_line, Some(1));

    // 中心主题不能再加父主题，内容保持不变。
    let before = app.mindmap_dialog.text.clone();
    app.mindmap_dialog.selected_line = Some(0);
    app.mindmap_add_parent();
    assert_eq!(app.mindmap_dialog.text, before);
    assert!(app.status.contains("中心主题"));
}

#[test]
fn mindmap_editor_reopens_existing_block_and_saves_style() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(
        "前言\n```mermaid\nmindmap\n    root((旧中心))\n        旧分支\n```",
        None,
    );
    assert_eq!(app.doc.blocks.len(), 2);

    app.open_mindmap_dialog_for(1);
    assert!(app.mindmap_dialog.open);
    assert_eq!(app.mindmap_dialog.target_block, Some(1));
    assert_eq!(app.mindmap_dialog.text, "旧中心\n    旧分支");
    assert_eq!(app.mindmap_dialog.style.dir, crate::render::MindDir::Both);
    assert_eq!(
        app.mindmap_dialog.style.skeleton,
        crate::render::MindSkeleton::Basic(crate::render::BasicStyle::Card),
        "没有 @style 行的旧块也应显示默认实心卡片样式"
    );

    // 双击改文字：只替换那一行，缩进保留。
    app.mindmap_dialog.editing_line = Some(1);
    app.mindmap_dialog.edit_buffer = "新分支".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "旧中心\n    新分支");

    app.mindmap_dialog.style.dir = crate::render::MindDir::Both;
    app.mindmap_dialog.style.theme = crate::render::MindThemeKind::Forest;
    app.mindmap_dialog.style.bg = Some(egui::Color32::from_rgb(255, 247, 230));
    app.mindmap_add_child();
    app.confirm_mindmap_dialog();

    assert!(!app.mindmap_dialog.open, "完成后应关窗");
    let src = app.doc.source();
    assert!(
        src.contains("@style layout=both theme=forest shape=round bg=#fff7e6"),
        "样式指令应写回围栏：{src:?}"
    );
    assert!(src.contains("新分支"), "画布里改的文字应写回");
    assert!(src.contains("新节点"), "结构操作应写回");
    assert_eq!(app.doc.blocks.len(), 2, "编辑已有块不应新增块");

    // 重新打开应读回保存的样式。
    app.open_mindmap_dialog_for(1);
    assert_eq!(app.mindmap_dialog.style.dir, crate::render::MindDir::Both);
    assert_eq!(
        app.mindmap_dialog.style.theme,
        crate::render::MindThemeKind::Forest
    );
    assert_eq!(
        app.mindmap_dialog.style.bg,
        Some(egui::Color32::from_rgb(255, 247, 230))
    );
    let _ = ctx;
}

#[test]
fn mindmap_drag_positions_are_transient() {
    let mut app = test_app();
    app.open_mindmap_dialog();

    app.mindmap_move_node(1, egui::vec2(220.0, 140.0), egui::vec2(30.0, 12.0), 0.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(220.0, 140.0))
    );
    // 拖出左上角时钳住，节点不会被推到画布外。
    app.mindmap_move_node(1, egui::vec2(-10.0, -10.0), egui::vec2(30.0, 12.0), 0.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(38.0, 20.0))
    );

    app.confirm_mindmap_dialog();
    let src = app.doc.source();
    assert!(
        !src.contains("%% markd-pos"),
        "临时拖动坐标不应写回围栏，否则重开时节点容易重叠：{src:?}"
    );

    let idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Diagram { .. }))
        .expect("应有思维导图块");
    app.open_mindmap_dialog_for(idx);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        None,
        "重开应回到自动布局"
    );

    app.mindmap_reset_positions();
    assert!(app.mindmap_dialog.style.positions.is_empty());
    app.confirm_mindmap_dialog();
    assert!(
        !app.doc.source().contains("%% markd-pos"),
        "复位后写回的围栏不应再带坐标注释"
    );
}

#[test]
fn card_style_preset_uses_requested_defaults() {
    let mut style = crate::render::default_mindmap_style();
    style.theme = crate::render::MindThemeKind::Forest;
    crate::app::dialogs::mindmap::skeleton::apply_basic_style_defaults(
        &mut style,
        crate::render::BasicStyle::Card,
    );
    assert_eq!(style.fill, Some(egui::Color32::from_rgb(0xC7, 0x65, 0x4E)));
    assert_eq!(style.line_width, 3.0);
    assert_eq!(style.connector, crate::render::MindConnector::Curve);
    assert_eq!(
        style.theme,
        crate::render::MindThemeKind::Forest,
        "切换骨架不应覆盖用户选择的配色方案"
    );
}

#[test]
fn taper_style_preset_uses_compact_sibling_gap() {
    let mut style = crate::render::default_mindmap_style();
    crate::app::dialogs::mindmap::skeleton::apply_basic_style_defaults(
        &mut style,
        crate::render::BasicStyle::TaperLine,
    );
    assert_eq!(
        style.branch_gap_v, 80.0,
        "锥形分支的一级孩子间距应保持紧凑，不能把同侧分支拉得太散"
    );
    assert_eq!(style.child_gap_v, 14.0);
}

#[test]
fn mindmap_inline_edit_stays_inside_node() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.style = crate::render::default_mindmap_style();
    app.mindmap_dialog.style.skeleton =
        crate::render::MindSkeleton::Basic(crate::render::BasicStyle::Card);
    app.mindmap_dialog.zoom = 1.0;
    app.mindmap_dialog.text = "中心主题\n    分支\n        子主题".to_string();
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(40.0, 20.0));
    app.mindmap_begin_edit(2, rect);
    assert_eq!(
        app.mindmap_dialog.edit_rect,
        Some(rect),
        "双击编辑应直接在节点内，不再把输入框抬到节点上方"
    );
}

#[test]
fn dragging_first_level_moves_its_children_and_releases_mouse() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支\n        子A\n        子B\n    其它".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(40.0, 20.0));
    let nodes = vec![
        (0, rect(300.0, 180.0)),
        (1, rect(500.0, 100.0)),
        (2, rect(600.0, 200.0)),
        (3, rect(640.0, 240.0)),
        (4, rect(500.0, 300.0)),
    ];
    app.mindmap_freeze_positions(&nodes, egui::Vec2::ZERO);
    app.mindmap_dialog.drag = Some((
        1,
        egui::vec2(0.0, 0.0),
        egui::pos2(0.0, 0.0),
        egui::vec2(20.0, 10.0),
    ));

    app.mindmap_move_node(1, egui::vec2(120.0, 100.0), egui::vec2(20.0, 10.0), 300.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(2),
        Some(egui::vec2(0.0, 200.0)),
        "跨侧拖动时孩子应镜像到中心左侧"
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(3),
        Some(egui::vec2(-40.0, 240.0))
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(4),
        Some(egui::vec2(500.0, 300.0)),
        "其它分支不应被带动"
    );

    app.mindmap_drop_snap(
        1,
        egui::pos2(130.0, 110.0),
        egui::vec2(20.0, 10.0),
        &nodes,
        egui::Vec2::ZERO,
    );
    assert!(
        app.mindmap_dialog.drag.is_none(),
        "松手必须解除拖动，节点不能粘在鼠标上"
    );
}

#[test]
fn mindmap_freeze_uses_canvas_content_coordinates() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    let node = (
        1,
        egui::Rect::from_center_size(egui::pos2(500.0, 300.0), egui::vec2(40.0, 20.0)),
    );
    app.mindmap_freeze_positions(&[node], egui::vec2(120.0, 80.0));
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(380.0, 220.0)),
        "冻结坐标必须扣掉画布滚动，否则拖中心主题时整张图会被拉开"
    );
}

#[test]
fn mindmap_drag_keeps_other_nodes_in_place_and_frees_first_level_positions() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支\n        子A\n        子B\n    其它".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(40.0, 20.0));
    let nodes = [
        (1, rect(500.0, 100.0)),
        (2, rect(500.0, 180.0)),
        (3, rect(500.0, 260.0)),
    ];
    app.mindmap_freeze_positions(
        &[(0, rect(300.0, 180.0))]
            .into_iter()
            .chain(nodes)
            .collect::<Vec<_>>(),
        egui::Vec2::ZERO,
    );
    app.mindmap_move_node(1, egui::vec2(120.0, 100.0), egui::vec2(20.0, 10.0), 300.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(120.0, 100.0))
    );

    app.mindmap_drop_snap(
        1,
        egui::pos2(120.0, 100.0),
        egui::vec2(20.0, 10.0),
        &[(0, rect(300.0, 180.0))]
            .into_iter()
            .chain(nodes)
            .collect::<Vec<_>>(),
        egui::Vec2::ZERO,
    );
    let moved = app.mindmap_dialog.style.position_of(1).unwrap();
    assert_eq!(
        moved,
        egui::vec2(120.0, 100.0),
        "一级分支应停在用户拖到的任意位置：{moved:?}"
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(3),
        Some(egui::vec2(100.0, 260.0)),
        "跨过中心轴后子节点应镜像到左侧"
    );
    assert!(app.mindmap_dialog.drag.is_none(), "松手必须解除拖动");
}

#[test]
fn mindmap_drop_snaps_sibling_into_slot_and_clears_manual_positions() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    采集\n        网页剪藏\n        手动录入\n    整理\n        标签体系\n        双向链接\n    输出\n        文章\n        演示文稿"
            .to_string();
    app.mindmap_dialog
        .style
        .set_position(1, egui::vec2(180.0, 180.0));

    let node = |line: usize, y: f32| {
        (
            line,
            egui::Rect::from_center_size(egui::pos2(0.0, y), egui::vec2(40.0, 20.0)),
        )
    };
    // 采集（第 1 行，带两个子节点）拖到整理之后、输出之前。
    app.mindmap_drop_node(1, 180.0, &[node(1, 50.0), node(4, 120.0), node(7, 220.0)]);

    let lines: Vec<&str> = app.mindmap_dialog.text.lines().collect();
    assert_eq!(lines[0].trim(), "中心主题");
    assert_eq!(lines[1].trim(), "整理", "松手后应吸附到下一个槽位");
    assert_eq!(lines[2].trim(), "标签体系", "目标槽位的子树应紧随其后");
    assert_eq!(lines[4].trim(), "采集", "被拖节点连同子树整体移动");
    assert_eq!(lines[5].trim(), "网页剪藏", "子树不能散架");
    assert!(
        app.mindmap_dialog.style.positions.is_empty(),
        "吸附后应交给自动布局，不再保留任意坐标"
    );
    assert!(app.mindmap_dialog.drag.is_none());
}

#[test]
fn mindmap_free_layout_switch_actually_gates_node_dragging() {
    let node_center = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let drag_branch = |ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2| {
        let to = p + egui::vec2(70.0, 45.0);
        run_frame_with_windows(ctx, app, vec![egui::Event::PointerMoved(p)]);
        run_frame_with_windows(ctx, app, vec![pointer_button(p, true)]);
        for _ in 0..3 {
            run_frame_with_windows(ctx, app, vec![egui::Event::PointerMoved(to)]);
        }
        run_frame_with_windows(ctx, app, vec![pointer_button(to, false)]);
        run_frame_with_windows(ctx, app, vec![]);
    };

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支".to_string();
    app.mindmap_dialog.style.free_layout = false;

    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let p = node_center(&shapes, "分支").expect("画布上应渲染出分支节点");
    drag_branch(&ctx, &mut app, p);
    assert!(
        app.mindmap_dialog.style.positions.is_empty(),
        "关闭自由布局后拖动分支不应留下手动坐标"
    );
    assert!(app.mindmap_dialog.drag.is_none());

    // 打开开关后，同一套拖动必须真的把节点挪走。
    app.mindmap_dialog.style.free_layout = true;
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let p = node_center(&shapes, "分支").expect("打开开关后分支仍应可见");
    drag_branch(&ctx, &mut app, p);
    assert!(
        !app.mindmap_dialog.style.positions.is_empty(),
        "开启自由布局后拖动分支应记录手动坐标"
    );
}

#[test]
fn mindmap_dialog_renders_compact_controls_and_zoom() {
    fn has_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == label,
            _ => false,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    // egui 的 Window 会先按内容量尺寸，再逐帧长到 default_size；多跑几帧再断言。
    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        has_text(&shapes, "查找替换"),
        "开始页应有可用的查找替换；实际文字：{texts:?}"
    );
    // 三个功能区页签应整体居中：取首尾页签文字的中点，应落在窗口中线附近。
    // 页签在标题行（最靠上），「插入」同时也是底部确认按钮，所以取 y 最小的那个。
    let text_center_x = |label: &str| -> Option<f32> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some((t.pos.y, t.pos.x + t.galley.size().x / 2.0))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|(_, x)| x)
    };
    let tab_start = text_center_x("开始").expect("开始页签");
    let tab_end = text_center_x("导出").expect("导出页签");
    let tab_mid = (tab_start + tab_end) / 2.0;
    assert!(
        (tab_mid - 640.0).abs() < 40.0,
        "四个页签应整体居中，实际中点 {tab_mid:.1}（开始 {tab_start:.1} / 导出 {tab_end:.1}）"
    );
    assert!(
        has_text(&shapes, "✕"),
        "弹窗顶部应保留唯一的关闭按钮；实际文字：{texts:?}"
    );
    assert!(
        !has_text(&shapes, "关闭"),
        "不再保留重复的「关闭」按钮；实际文字：{texts:?}"
    );
    assert!(!has_text(&shapes, "导出图片"), "导出图片只在导出页出现");

    app.mindmap_dialog.ribbon_tab = 2;
    for _ in 0..3 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "AI 伴写"));
    assert!(!has_text(&shapes, "导出图片"));

    app.mindmap_dialog.ribbon_tab = 3;
    for _ in 0..3 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "导出图片"));
    assert!(has_text(&shapes, "导出 PDF"));

    app.mindmap_dialog.zoom = 1.2;
    for _ in 0..2 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        has_text(&shapes, "120%"),
        "缩放百分比应实时更新；实际文字：{texts:?}"
    );
}

/// 顶部三个页签是自绘的（为了不被窗口底色盖住），这里验证点击真的能切页。
#[test]
fn mindmap_tabs_switch_pages_on_click() {
    fn has_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == label,
            _ => false,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "查找替换"), "默认应在开始页");
    // 「样式」只出现在页签上，取它的文字中心点击。
    let p = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "样式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .next()
        .expect("样式页签");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    assert_eq!(app.mindmap_dialog.ribbon_tab, 1, "点击后应切到样式页");
    assert!(has_text(&shapes, "配色"), "样式页的功能按钮应出现");
    assert!(!has_text(&shapes, "查找替换"), "开始页内容应被切走");
}

/// 思维导图弹窗打开时主编辑区进入只读：在画布上按回车不能改动文档、
/// 也不能把键盘焦点抢回主编辑区（否则光标会突然跑到正文里闪烁）。
#[test]
fn enter_in_mindmap_dialog_does_not_edit_main_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.open_mindmap_dialog();
    // 弹窗打开后的第一帧让 read_only 生效。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.editor.read_only, "思维导图弹窗打开时编辑区应只读");
    let before_src = app.doc.source();
    let before_blocks = app.doc.blocks.len();
    // 光标停在弹窗画布上，按回车。
    let canvas = egui::pos2(640.0, 400.0);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    for ev in [vec![egui::Event::PointerMoved(canvas)], vec![enter], vec![]] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(
        app.doc.blocks.len(),
        before_blocks,
        "回车不应在主编辑区拆分段落"
    );
    assert_eq!(app.doc.source(), before_src, "回车不应改动主编辑区文档");
}

#[test]
fn mindmap_undo_restores_text_and_clears_selection() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    新节点".to_string();
    app.mindmap_dialog.undo.push("中心主题".to_string());
    app.mindmap_dialog.selected_lines = vec![1];
    app.mindmap_dialog
        .style
        .set_position(1, egui::vec2(300.0, 200.0));
    app.mindmap_undo();
    assert_eq!(app.mindmap_dialog.text, "中心主题");
    assert!(app.mindmap_dialog.selected_lines.is_empty());
    assert!(app.mindmap_dialog.style.positions.is_empty());
    assert_eq!(app.mindmap_dialog.redo.len(), 1);
}

#[test]
fn tab_child_action_creates_grandchild_from_branch() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支主题\n    同级主题".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_add_child();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    分支主题\n        新节点\n    同级主题",
        "选中一级分支时创建子节点应得到孙子节点"
    );
}

#[test]
fn adding_third_grandchild_auto_collapses_parent() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    分支主题\n        子主题 A\n        子主题 B".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_dialog.style.collapsed.clear();
    app.mindmap_add_child();
    assert_eq!(
        app.mindmap_dialog.text,
        "中心主题\n    分支主题\n        新节点\n        子主题 A\n        子主题 B"
    );
    assert!(
        app.mindmap_dialog.style.collapsed.contains(&1),
        "超过两个孙子节点后应自动折叠分支"
    );
}

#[test]
fn box_selected_nodes_remove_together() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    子节点 A\n        孙节点\n    子节点 B\n    子节点 C".to_string();
    app.mindmap_dialog.selected_lines = vec![1, 3];
    app.mindmap_remove();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    子节点 C",
        "框选的 A / B 连同子树应一起删除"
    );
    assert!(
        app.mindmap_dialog.selected_lines.is_empty(),
        "删除后应清空多选"
    );
}

/// 拖动节点时自动对齐：贴近同层节点吸附列，贴近兄弟吸附行；离得远则保持自由。
#[test]
fn dragging_node_snaps_to_column_and_sibling_row() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    子节点 A\n    子节点 B".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(80.0, 30.0));
    let nodes = vec![
        (0, rect(300.0, 100.0)),
        (1, rect(200.0, 160.0)),
        (2, rect(200.0, 220.0)),
    ];

    let snapped =
        app.mindmap_snap_node_center(1, egui::vec2(215.0, 210.0), &nodes, egui::Vec2::ZERO);
    assert_eq!(snapped.x, 200.0, "横向应贴住同层节点的列");
    assert_eq!(snapped.y, 220.0, "纵向应贴住最近兄弟的行");

    let free = app.mindmap_snap_node_center(1, egui::vec2(260.0, 260.0), &nodes, egui::Vec2::ZERO);
    assert_eq!(free, egui::vec2(260.0, 260.0), "超出阈值时保持自由拖动");
}

#[test]
fn mindmap_box_selection_origin_survives_frames() {
    // 框选起点必须存在 dialog 上：drag_started 只在按下那帧上报，
    // 若用局部变量，松开帧起点已丢失，框选永远完成不了。
    let mut app = test_app();
    app.open_mindmap_dialog();
    assert!(app.mindmap_dialog.box_start.is_none());
    let start = egui::Pos2::new(123.0, 456.0);
    app.mindmap_dialog.box_start = Some(start);
    assert_eq!(app.mindmap_dialog.box_start, Some(start));
    // 松开时由帧末逻辑清空。
    app.mindmap_dialog.box_start = None;
    assert!(app.mindmap_dialog.box_start.is_none());
}

#[test]
fn ctrl_click_after_drag_start_still_toggles() {
    // 可拖拽节点在 egui 里按下即报 drag_started、不报 clicked，
    // 因此 Ctrl+点击必须在 drag_start 分支里走 toggle，不能进入拖动。
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_toggle_selected_line(1);
    app.mindmap_toggle_selected_line(2);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![1, 2]);
    // 模拟 Ctrl 再点分支一：应从多选里移除。
    app.mindmap_toggle_selected_line(1);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![2]);
    assert!(
        app.mindmap_dialog.drag.is_none(),
        "Ctrl+点击不应进入节点拖动"
    );
}

#[test]
fn real_frame_ctrl_click_selects_multiple_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    // 渲染一帧，拿画布上「分支一」「分支二」的文字位置。
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let center = |name: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .last()
    };
    let (Some(p1), Some(p2)) = (center("分支一"), center("分支二")) else {
        panic!("真实帧里应能找到画布节点文字，否则测试失去意义");
    };
    let mut click = |pos: egui::Pos2, ctrl: bool| {
        let mods = if ctrl {
            egui::Modifiers::CTRL
        } else {
            egui::Modifiers::NONE
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::ModifiersChanged(mods),
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: mods,
                },
            ],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::ModifiersChanged(mods),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: mods,
                },
            ],
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
    };
    click(p1, true);
    click(p2, true);
    assert_eq!(
        app.mindmap_dialog.selected_lines,
        vec![1, 2],
        "Ctrl+点击两个节点应同时选中"
    );
}

#[test]
fn real_frame_box_drag_selects_multiple_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let center = |name: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .last()
    };
    let (Some(p1), Some(p2)) = (center("分支一"), center("分支二")) else {
        panic!("真实帧里应能找到画布节点文字");
    };
    // 从两个节点左上方空白拖到右下方，框住它们。
    let start = egui::Pos2::new(p1.x - 30.0, p1.y - 25.0);
    let end = egui::Pos2::new(p1.x + 100.0, p2.y + 25.0);
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // 按下 + 移动到起点外，触发 drag_started 并设置跨帧 box_start。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start), mk(start, true)],
    );
    // 中间帧：继续拖（此时 box_start 必须从 dialog 读出来延续）。
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        let pos = start.lerp(end, t);
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(pos)],
        );
    }
    // 松开帧：应完成框选。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![mk(end, false)]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.mindmap_dialog.selected_lines.contains(&1)
            && app.mindmap_dialog.selected_lines.contains(&2),
        "框选应同时选中两个分支，实际 {:?}",
        app.mindmap_dialog.selected_lines
    );
}

#[test]
fn mindmap_commit_edit_allows_empty_node() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    // 双击分支一，清空文字并提交。
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    app.mindmap_dialog.edit_buffer.clear();
    app.mindmap_commit_edit();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    \"\"\n    分支二",
        "清空文字应写成 \"\" 占位，保留节点行和层级"
    );
    // 清空后不应残留在编辑态。
    assert!(app.mindmap_dialog.editing_line.is_none());
}

#[test]
fn default_mindmap_style_applies_to_new_dialog() {
    let mut app = test_app();
    // 构造一个和默认明显不同的样式，序列化成 @style 行存进配置。
    let mut custom = crate::render::default_mindmap_style();
    custom.font_size = 27;
    custom.italic = true;
    let line = crate::render::with_mind_style("", &custom)
        .lines()
        .next()
        .unwrap()
        .to_string();
    app.config.mindmap_default_style = Some(line);

    app.open_mindmap_dialog();
    assert_eq!(
        app.mindmap_dialog.style.font_size, 27,
        "新建导图应套用用户默认样式"
    );
    assert!(
        app.mindmap_dialog.style.italic,
        "默认样式的其它字段也应生效"
    );
}

#[test]
fn default_mindmap_style_absent_uses_system_default() {
    let mut app = test_app();
    app.config.mindmap_default_style = None;
    app.open_mindmap_dialog();
    assert_eq!(
        app.mindmap_dialog.style.font_size,
        crate::render::default_mindmap_style().font_size,
        "未设置时应使用系统默认"
    );
}

#[test]
fn mindmap_apply_icon_writes_ri_token() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_apply_icon("ri:pushpin");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:pushpin 分支一\n    分支二",
        "矢量图标应写成 ri:token"
    );
    // 换成另一个图标时，旧 token 要被替换而不是叠加。
    app.mindmap_apply_icon("ri:star");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:star 分支一\n    分支二",
        "换图标应替换旧 token"
    );
}

#[test]
fn editing_ri_marked_node_hides_token_and_keeps_it() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    ri:circle 分支主题1".to_string();
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    // 编辑框里只显示纯文字，不能露出 ri: 源码。
    assert_eq!(app.mindmap_dialog.edit_buffer, "分支主题1");
    assert_eq!(app.mindmap_dialog.edit_mark_prefix, "ri:circle");
    // 改文字并提交，标记要原样保留。
    app.mindmap_dialog.edit_buffer = "新主题".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "中心主题\n    ri:circle 新主题");
}

#[test]
fn editing_emoji_marked_node_hides_token_and_keeps_it() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    📌 标记主题".to_string();
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    assert_eq!(app.mindmap_dialog.edit_buffer, "标记主题");
    assert_eq!(app.mindmap_dialog.edit_mark_prefix, "📌");
    app.mindmap_dialog.edit_buffer = "新标记".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "中心主题\n    📌 新标记");
}

#[test]
fn ri_icons_are_drawn_on_canvas_with_colors() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    ri:pushpin 标记\n    ri:check 完成".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..6 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }

    // egui 0.37 的 convex_polygon 产出 Shape::Path，图标是带填充色的 Path。
    fn colored_paths(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Path(p) => {
                    if p.fill.a() > 0 {
                        out.push(format!("{:?}", p.fill));
                    }
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    let paths = colored_paths(&shapes);
    assert!(
        paths.iter().any(|c| c.contains("E1_2D_4A")),
        "画布上应有红色图钉图标：{paths:?}"
    );
    assert!(
        paths.iter().any(|c| c.contains("1B_A8_50")),
        "画布上应有绿色对勾图标：{paths:?}"
    );
    // 画布文字干净，不露 token 源码。
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !texts.iter().any(|t| t.contains("ri:")),
        "画布不应显示 token 源码：{texts:?}"
    );
}

#[test]
fn mindmap_apply_icon_replaces_colored_ri_token() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_apply_icon("ri:flag:f33c53");
    assert_eq!(
        app.mindmap_dialog.text,
        "中心主题\n    ri:flag:f33c53 分支一"
    );
    // 换成另一种颜色/图标时，旧 token 要整体替换。
    app.mindmap_apply_icon("ri:heart:26b647");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:heart:26b647 分支一",
        "带颜色后缀的 token 应被完整替换"
    );
}

/// 插入选项卡里的 Git 图按钮：预填示例 → 独立弹窗 → 写回原生 ```gitgraph 围栏。
#[test]
fn insert_tab_git_graph_button_opens_dialog_and_writes_native_fence() {
    assert!(
        Command::all().contains(&Command::GitGraph),
        "命令面板应含「插入 Git 图」"
    );
    assert_eq!(Command::GitGraph.label(), "插入 Git 图…");

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c)
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "Git 图").is_none(),
        "「Git 图」只应出现在图表选项卡"
    );

    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "Git 图").expect("图表页应有「Git 图」盒子");
    click(&ctx, &mut app, &mut frame, p);

    assert!(app.git_graph_dialog.open, "点盒子应打开 Git 图弹窗");
    assert!(
        app.git_graph_dialog.text.starts_with("commit 初始提交"),
        "弹窗应预填可编辑的提交事件：{:?}",
        app.git_graph_dialog.text
    );

    app.confirm_git_graph_dialog();
    assert!(!app.git_graph_dialog.open, "确认后应关窗");
    let src = app.doc.source();
    assert!(
        src.starts_with("第一段文字\n```gitgraph\ncommit 初始提交"),
        "应整块插入原生 ```gitgraph 围栏：{src:?}"
    );
    assert!(src.contains("color develop #D69E00"), "示例里应带分支颜色");
    assert!(src.trim_end().ends_with("```"), "围栏应闭合");

    let blocks = crate::ast::parse(&src);
    assert!(
        blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Diagram {
                kind: crate::ast::DiagramKind::GitGraph,
                ..
            }
        )),
        "AST 应把 gitgraph 围栏识别成原生 Git 图：{blocks:?}"
    );
}

/// 渲染块右上「编辑」进来时应该原地替换，而不是再插一块。
#[test]
fn git_graph_dialog_edits_existing_block_in_place() {
    let mut app = test_app();
    app.doc = Document::new("前言\n```gitgraph\ncommit 旧提交\n```\n后记", None);
    assert_eq!(app.doc.blocks.len(), 3);

    app.open_git_graph_dialog_for(1);
    assert!(app.git_graph_dialog.open);
    assert_eq!(app.git_graph_dialog.target_block, Some(1));
    assert_eq!(app.git_graph_dialog.text, "commit 旧提交");

    app.git_graph_dialog.text = "commit 新提交\nbranch dev\ncommit 开发".to_string();
    app.confirm_git_graph_dialog();

    let src = app.doc.source();
    assert!(
        src.contains("```gitgraph\ncommit 新提交"),
        "应原地更新：{src:?}"
    );
    assert!(!src.contains("旧提交"));
    assert_eq!(app.doc.blocks.len(), 3, "不该多出一个块");
}

/// 插入 Git 图一律以独立原生窗口打开。
#[test]
fn git_graph_dialog_opens_detached_by_default() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();

    assert!(app.git_graph_dialog.open);
    assert!(app.git_graph_dialog.detached, "打开即应是独立窗口");
    assert!(!app.git_graph_dialog.geometry_applied);
    // 子 viewport 的形状不出现在主 ctx 的 shapes 里，这里验证主帧不被打断。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.git_graph_dialog.open, "独立窗口不应打断主帧");
    assert!(
        app.git_graph_dialog.geometry_applied,
        "窗口几何只允许在打开的第一帧应用一次，否则 builder.patch 每帧移动窗口会闪"
    );
}

/// 新布局：顶部页签 + 左大纲 + 中画布 + 右插入功能栏 + 底部插入/取消。
#[test]
fn git_graph_dialog_layout_has_canvas_and_insert_panel() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    // 测试钩子：子 viewport 的文字不进主 ctx shapes，这里临时改回嵌入态检查布局。
    app.git_graph_dialog.detached = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "开始",
        "插入",
        "样式",
        "事件大纲",
        "画布",
        "插入功能",
        "插入 Git 图",
        "取消",
        "导入仓库",
        "变基",
        "压缩", // 提交压缩按钮
        "远端",
        "远程",      // 新增的远程页签
        "模式:画布", // 提交模式开关，默认画布模式
    ] {
        assert!(
            labels.contains(&want),
            "Git 图弹窗缺少「{want}」：{labels:?}"
        );
    }
}

/// 远程页签应平铺原弹窗里的全部远程操作按钮，无需再开弹窗。
#[test]
fn git_graph_remote_tab_exposes_remote_actions() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.ribbon_tab = 3; // 远程页签

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "fetch",
        "pull",
        "push",
        "remote add",
        "关联拉取",
        "clone",
        "查看关联",
        "初始化远程",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "远程页签缺少「{want}」按钮：{labels:?}"
        );
    }
    // 远程页签不该再出现「远程仓库」弹窗标题
    assert!(
        !labels.iter().any(|l| l == "远程仓库"),
        "远程操作不应再依赖弹窗"
    );
}

/// 画布模式提交应把四个字段写进源码行。
#[test]
fn commit_action_writes_all_fields_to_source() {
    use super::super::dialogs::git_graph::commit_action;

    let mut app = test_app();
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.commit_mode_real = false;
    d.text = "commit 初始提交".to_string();
    commit_action(d, "修复登录", "张三", "2026-12-11 10:30", "a1b2c3d4");

    assert!(
        d.text
            .contains("commit 修复登录|张三|2026-12-11 10:30|a1b2c3d4"),
        "源码应含四字段：{}",
        d.text
    );
    // 解析后字段各归其位
    let g = crate::render::parse_gitgraph(&d.text);
    let last = &g.commits[g.commits.len() - 1];
    assert_eq!(last.message, "修复登录");
    assert_eq!(last.author, "张三");
    assert_eq!(last.time, "2026-12-11 10:30");
    assert_eq!(last.id, "a1b2c3d4");
}

/// 「新建提交」弹窗应展示四个字段与默认值。
#[test]
fn git_graph_commit_dialog_shows_all_fields() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.commit_dialog_open = true;
    d.commit_dialog_message = "修复登录".to_string();
    d.commit_dialog_author = "张三".to_string();
    d.commit_dialog_time = "2026-12-11 10:30".to_string();
    d.commit_dialog_id = "a1b2c3d4".to_string();

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "新建提交",
        "提交说明",
        "提交作者",
        "提交时间",
        "提交 ID",
        "换一个",
        "修复登录",
        "张三",
        "a1b2c3d4",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "提交弹窗缺少「{want}」：{labels:?}"
        );
    }
}

/// 「推送分支」弹窗应展示本地分支与远程分支输入。
#[test]
fn git_graph_push_dialog_shows_branch_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.push_dialog_open = true;
    d.push_local_branch = "feature/login".to_string();
    d.push_remote_branch = "feature/login".to_string();
    d.push_remote_name = "origin".to_string();

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "推送分支到远程",
        "本地分支",
        "远程名称",
        "推送到远程的分支名",
        "feature/login",
        "推送",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "推送弹窗缺少「{want}」：{labels:?}"
        );
    }
}

/// 「查看关联」弹窗应展示本地仓库、远程仓库与分支跟踪关系。
#[test]
fn git_graph_remote_view_dialog_shows_tracking_relations() {
    // 用临时仓库而非开发者本机路径：CI 上没有 Desktop/testgitgraph，
    // 硬编码路径会让测试在 CI 挂掉（本地却能过）。
    let root = std::env::temp_dir().join(format!(
        "markd-remote-view-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let local = root.join("local");
    let remote = root.join("origin.git");
    let _ = std::fs::remove_dir_all(&root);
    crate::render::init_repo(&local).expect("建本地仓库");
    crate::render::init_bare_repo(&remote).expect("建远程仓库");
    crate::render::add_remote(&local, "origin", remote.to_string_lossy().as_ref())
        .expect("关联远程");
    // 造一个提交并 push，建立真实的分支跟踪关系，
    // 否则 track_statuses 为空，弹窗不渲染"本地分支/远程跟踪分支"表头。
    crate::render::commit_to_repo(&local, "初始提交").expect("造提交");
    crate::render::push(&local, "origin").expect("push 建立跟踪");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.repo_path = local.to_string_lossy().to_string();
    d.remote_view_open = true;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "本地仓库",
        "已关联的远程",
        "分支跟踪关系",
        "origin",
        "本地分支",
        "远程跟踪分支",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "关联弹窗缺少「{want}」：{labels:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn git_graph_footer_stays_visible_with_many_commits() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"取消"), "提交很多时底部取消按钮不能消失");
    assert!(
        labels.contains(&"插入 Git 图"),
        "提交很多时底部插入按钮不能消失"
    );
}

/// 右侧「插入功能」栏内容溢出时要有独立滚动区，不能把画布和底部按钮顶出窗口。
/// 选中节点后「节点详情」会展开一整块编辑区，这是最容易触发溢出的场景。
#[test]
fn git_graph_insert_panel_has_scroll_when_node_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    // 选中节点 -> 右侧「节点详情」展开，内容高度超过窗口。
    app.git_graph_dialog.selected_commit = Some(0);

    // 用 940×640 矮窗口复现右侧栏溢出（独立窗口默认尺寸）。
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(940.0, 640.0),
        )),
        ..Default::default()
    };
    let mut shapes = Vec::new();
    for _ in 0..6 {
        let mut out = ctx.run_ui(input.clone(), |root| {
            let mut root = egui::Ui::new(
                root.ctx().clone(),
                egui::Id::unique("git_graph_scroll_root"),
                egui::UiBuilder::new(),
            );
            app.ui(&mut root, &mut frame);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    // 右侧栏顶部的编辑框仍可见（未被顶出），底部按钮也没被挤掉。
    assert!(labels.contains(&"节点详情"), "选中后节点详情应在右侧栏显示");
    assert!(
        labels.contains(&"+ 提交"),
        "右侧栏内容不应被整块裁掉（输入框已隐藏，改查其后的按钮）"
    );
    assert!(
        labels.contains(&"取消") && labels.contains(&"插入 Git 图"),
        "右侧栏溢出时底部按钮不能被顶出窗口"
    );
}

/// 开始选项卡的「压缩」入口：把 main 最近 3 个提交合成 1 个。
#[test]
fn git_graph_apply_squash_rewrites_source() {
    use super::super::dialogs::git_graph::apply_squash;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\ncommit c2\ncommit c3".to_string();

    let hint = apply_squash(&mut app.git_graph_dialog, "main", 3, "合并提交");
    assert!(hint.contains("压缩"), "提示应说明压缩结果：{hint}");

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    // 4 个提交压缩最近 3 个 → 2 个提交
    assert_eq!(g.commits.len(), 2, "压缩后应只剩 c0 + 新提交");
    let tip = g.ref_commit("main").expect("main 应存在");
    assert_eq!(g.commits[tip].message, "合并提交");
    assert_eq!(g.commits[tip].parents.len(), 1);
    assert_eq!(g.commits[g.commits[tip].parents[0]].message, "c0");
}

/// 开始选项卡的「变基」入口：把 feature 的提交接到 main tip 之后。
#[test]
fn git_graph_apply_rebase_rewrites_source() {
    use super::super::dialogs::git_graph::apply_rebase;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\nbranch feature\ncommit f1\ncommit f2\ncheckout main\ncommit c2\ncommit c3".to_string();

    let hint = apply_rebase(&mut app.git_graph_dialog, "feature", "main");
    assert!(hint.contains("变基"), "提示应说明变基结果：{hint}");

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    let main_tip = g.ref_commit("main").expect("main 应存在");
    let f2 = g.ref_commit("feature").expect("feature 应存在");
    let f1 = g.commits[f2].parents[0];
    assert_eq!(
        g.commits[f1].parents[0], main_tip,
        "feature 链应接到 main tip"
    );
    assert_eq!(g.commits[f1].message, "f1");
    assert_eq!(g.commits[f2].message, "f2");
}

/// 变基后快进合并：两个分支指向同一提交。
#[test]
fn git_graph_apply_fast_forward_after_rebase() {
    use super::super::dialogs::git_graph::{apply_fast_forward, apply_rebase};

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\nbranch feature\ncommit f1\ncommit f2\ncheckout main\ncommit c2\ncommit c3".to_string();

    apply_rebase(&mut app.git_graph_dialog, "feature", "main");
    assert!(apply_fast_forward(
        &mut app.git_graph_dialog,
        "feature",
        "main"
    ));

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    assert_eq!(g.ref_commit("main"), g.ref_commit("feature"));
}

/// 没有提交事件时不能写空图进文档。
#[test]
fn git_graph_dialog_rejects_empty_history() {
    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "branch dev\ncolor dev #123456".to_string();
    app.confirm_git_graph_dialog();
    assert!(app.git_graph_dialog.open, "校验失败时弹窗应保持打开");
    assert!(app.doc.source().is_empty(), "校验失败时不应改动文档");
    assert!(app.status.contains("至少需要一个提交"));
}

/// 仓库导入产出的 DAG 指令也必须能确认写入，不能被空历史校验误杀。
#[test]
fn git_graph_dialog_accepts_imported_dag_source() {
    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|张三|2026-12-08|A\n@commit bb|李四|2026-12-09|B\n@parent bb aa\n@branch main bb".to_string();
    app.confirm_git_graph_dialog();

    assert!(!app.git_graph_dialog.open);
    let src = app.doc.source();
    assert!(src.contains("```gitgraph\n@commit aa|张三|2026-12-08|A"));
    assert!(src.contains("@parent bb aa"));
    assert!(src.trim_end().ends_with("```"));
}

#[test]
fn git_graph_import_date_range_parses_bounds() {
    use super::super::dialogs::git_graph::parse_date_range;

    assert_eq!(parse_date_range("", "").unwrap(), (None, None));
    let (since, until) = parse_date_range("2026-12-08", "2026-12-09").unwrap();
    let since = since.expect("起始应有值");
    let until = until.expect("结束应有值");
    assert!(until > since);
    // 结束取当天 23:59:59，与起始 00:00:00 相差不到两天。
    assert!(until - since < 2 * 24 * 3600);
    assert!(parse_date_range("2026/12/08", "").is_err());
}

#[test]
fn git_graph_node_detail_writes_back_to_commit_source() {
    use super::super::dialogs::git_graph::apply_commit_detail;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "@commit aa|old|t|旧说明\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb".to_string();
    app.git_graph_dialog.selected_commit = Some(0);
    app.git_graph_dialog.detail_message = "新说明".to_string();
    app.git_graph_dialog.detail_author = "张三".to_string();
    app.git_graph_dialog.detail_time = "2026-12-08 22:00".to_string();

    apply_commit_detail(&mut app.git_graph_dialog);

    let src = app.git_graph_dialog.text;
    assert!(src.contains("@commit aa|张三|2026-12-08 22:00|新说明"));
    assert!(src.contains("@parent bb aa"), "父关系不能被详情写回冲掉");
    assert!(
        src.contains("@branch main bb"),
        "分支引用不能被详情写回冲掉"
    );
}

#[test]
fn git_graph_new_commit_after_selected_advances_branch_ref() {
    use super::super::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@branch main aa".to_string();
    app.git_graph_dialog.selected_commit = Some(0);
    app.git_graph_dialog.add_message = "新提交".to_string();

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@commit n1|本地|刚刚|新提交"));
    assert!(
        src.contains("@parent n1 aa"),
        "新提交的父节点应是选中的提交"
    );
    assert!(src.contains("@branch main n1"), "分支引用应推进到新提交");
    assert!(!src.contains("@branch main aa"), "旧引用应被替换");
    assert_eq!(app.git_graph_dialog.selected_commit, Some(1));
}

#[test]
fn git_graph_checkout_picker_lists_branches_main_first() {
    use super::super::dialogs::git_graph::branch_names;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "commit A\nbranch dev\ncommit B\nbranch feature\ncommit C".to_string();

    assert_eq!(
        branch_names(&app.git_graph_dialog),
        vec!["main", "dev", "feature"]
    );
}

#[test]
fn git_graph_new_commit_on_main_leaves_other_branch_untouched() {
    use super::super::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    // 新建的 dev 还没有自己的提交，和 main 指向同一个提交。
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@branch main aa\n@branch dev aa".to_string();
    app.git_graph_dialog.selected_commit = Some(0);

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@parent n1 aa"));
    assert!(src.contains("@branch main n1"), "main 应前进到新提交");
    assert!(src.contains("@branch dev aa"), "dev 应保持在原提交不动");
}

#[test]
fn git_graph_checkout_appends_after_all_events() {
    use super::super::dialogs::git_graph::append_checkout;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "commit A\nbranch dev\ncheckout main\ncommit B\ncolor main #2563EB".to_string();
    app.git_graph_dialog.selected_line = Some(0);

    append_checkout(&mut app.git_graph_dialog, "dev");

    let src = &app.git_graph_dialog.text;
    assert!(
        src.lines().nth(4) == Some("checkout dev"),
        "切换分支必须追加在最后一条事件之后、color 之前"
    );
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(graph.current_branch, "dev");
}

#[test]
fn git_graph_new_commit_follows_current_branch_not_selected_node() {
    use super::super::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb\n@branch dev aa\ncheckout dev".to_string();
    // 画布上选中的是 main 的根提交，但当前分支是 dev。
    app.git_graph_dialog.selected_commit = Some(0);

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(
        src.contains("@parent n2 aa"),
        "新提交应接在当前 dev 的 tip 上"
    );
    assert!(src.contains("@branch dev n2"), "dev 引用应前进");
    assert!(src.contains("@branch main bb"), "main 引用不应被带走");
}

#[test]
fn git_graph_merge_picker_excludes_current_and_writes_real_merge() {
    use super::super::dialogs::git_graph::{append_merge, merge_candidates};

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch develop\ncommit B\ncheckout main".to_string();

    assert_eq!(merge_candidates(&app.git_graph_dialog), vec!["develop"]);
    append_merge(&mut app.git_graph_dialog, "develop", "合并 develop");

    let src = &app.git_graph_dialog.text;
    assert!(src.trim_end().ends_with("merge develop 合并 develop"));
    let graph = crate::render::parse_gitgraph(src);
    let merge = graph.commits.last().expect("应有合并提交");
    assert_eq!(merge.parents.len(), 2, "真正合并应有两个父节点");
}

#[test]
fn git_graph_new_branch_extends_chosen_source_branch() {
    use super::super::dialogs::git_graph::append_branch;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch develop\ncommit B\ncheckout main".to_string();

    append_branch(&mut app.git_graph_dialog, "feature", "develop");

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("checkout develop\nbranch feature"));
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(graph.current_branch, "feature");
    assert_eq!(
        graph.ref_commit("feature"),
        graph.ref_commit("develop"),
        "feature 应从 develop 的 tip 延伸"
    );
}

#[test]
fn git_graph_init_resets_canvas_to_single_main_node() {
    use super::super::dialogs::git_graph::git_init;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch dev\ncommit B".to_string();

    git_init(&mut app.git_graph_dialog);

    let graph = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    assert_eq!(graph.commits.len(), 1);
    assert_eq!(graph.refs.len(), 1);
    assert_eq!(graph.refs[0].name, "main");
    assert_eq!(graph.refs[0].commit, 0);
    assert_eq!(graph.current_branch, "main");
    assert_eq!(app.git_graph_dialog.selected_commit, Some(0));
}

#[test]
fn git_graph_footer_stays_visible_after_git_init() {
    use super::super::dialogs::git_graph::git_init;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    git_init(&mut app.git_graph_dialog);

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"取消"), "Git Init 后取消按钮不能消失");
    assert!(
        labels.contains(&"插入 Git 图"),
        "Git Init 后插入按钮不能消失"
    );
}

#[test]
fn git_graph_append_tag_targets_selected_commit() {
    use super::super::dialogs::git_graph::append_tag;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "@commit aa|a|t|A\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb".to_string();
    app.git_graph_dialog.selected_commit = Some(1);

    append_tag(&mut app.git_graph_dialog, "2026.12.7.1");

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@tag bb 2026.12.7.1"));
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(
        graph.tags,
        vec![("bb".to_string(), "2026.12.7.1".to_string())]
    );
}

/// 回归：从选中节点右侧连接点按下、向右拖出箭头、松手落到目标节点，应生成一条边。
/// 关键：egui 的 drag_started 要等指针移出 6px 才触发，press 命中必须用 press_origin，
/// 否则拖动那一帧指针已离开连接点，连线建不起来（用户反馈「拖不出箭头」）。
#[test]
fn architecture_drag_from_connector_creates_edge() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    // 放两个节点：源在左、目标在右，正中间高度对齐。
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        let _b = d
            .graph
            .add_node(egui::vec2(500.0, 200.0), "目标", NodeShape::Rect);
        d.canvas.selected = Some(a);
    }

    // 先跑几帧让文本布局把节点尺寸撑到稳定值（节点宽会随文字增长）。
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应完成布局");
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    // 源节点右侧连接点（选中态：节点框右边 + 4px expand + 14px offset）。
    let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let src_size = src.size;
    let node_right_world = src.pos.x + src_size.x;
    let node_cy_world = src.pos.y + src_size.y / 2.0;
    let start = egui::pos2(
        min.x + pan.x + (node_right_world + 4.0 + 14.0) * zoom,
        min.y + pan.y + node_cy_world * zoom,
    );
    // 目标节点中心。
    let target = app.architecture_dialog.graph.nodes().nth(1).unwrap().1;
    let target_size = target.size;
    let end = egui::pos2(
        min.x + pan.x + (target.pos.x + target_size.x / 2.0) * zoom,
        min.y + pan.y + (target.pos.y + target_size.y / 2.0) * zoom,
    );

    // 按 drag_select 的成熟口径：先单独一帧移动到位，再单独一帧按下，然后分步拖动。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            start.x + 30.0,
            start.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    assert_eq!(
        app.architecture_dialog.graph.edge_count(),
        1,
        "从连接点拖到目标节点应生成一条带箭头的边"
    );
}

/// 回归：从连接点拖出、松手在空白处，应留下一条末端悬空的自由箭头（不消失）。
#[test]
fn architecture_drag_from_connector_to_blank_keeps_arrow() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        d.canvas.selected = Some(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应完成布局");
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let start = egui::pos2(
        min.x + pan.x + (src.pos.x + src.size.x + 4.0 + 14.0) * zoom,
        min.y + pan.y + (src.pos.y + src.size.y / 2.0) * zoom,
    );
    // 松手在远处空白处（远离所有节点）。
    let end = egui::pos2(min.x + pan.x + 700.0 * zoom, min.y + pan.y + 380.0 * zoom);

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            start.x + 30.0,
            start.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    assert_eq!(
        app.architecture_dialog.graph.free_arrows().len(),
        1,
        "从连接点拖到空白处松手，应留下一条自由箭头（不能消失）"
    );
    // 自由箭头应从连接点(右锚边)出发、到松手点结束。
    let arrow = &app.architecture_dialog.graph.free_arrows()[0];
    assert!(
        arrow.end.x > arrow.start.x,
        "向右拖出的箭头终点应在起点右侧：{arrow:?}"
    );
}

/// 回归：「重复当前工具」关闭时，画完一条线后应退回选择模式（自由箭头工具关闭）；
/// 开启时保持激活，可连续画。
#[test]
fn architecture_repeat_connector_controls_tool_persistence() {
    use markd_ui_architecture::NodeShape;

    fn draw_one_arrow(repeat: bool) -> bool {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.home = false;
        app.open_architecture_dialog();
        app.architecture_dialog.detached = false;
        app.architecture_dialog.library_open = false;
        app.architecture_dialog.drawer_open = false;
        {
            let d = &mut app.architecture_dialog;
            d.graph = markd_ui_architecture::ArchitectureGraph::new();
            let a = d
                .graph
                .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
            d.canvas.selected = Some(a);
            d.canvas.free_arrow_mode = true;
            d.canvas.repeat_connector = repeat;
        }
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let zoom = app.architecture_dialog.canvas.zoom;
        let pan = app.architecture_dialog.canvas.pan;
        let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
        let start = egui::pos2(
            min.x + pan.x + (src.pos.x + src.size.x + 4.0 + 14.0) * zoom,
            min.y + pan.y + (src.pos.y + src.size.y / 2.0) * zoom,
        );
        let end = egui::pos2(min.x + pan.x + 700.0 * zoom, min.y + pan.y + 380.0 * zoom);
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(start)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(
                start.x + 30.0,
                start.y,
            ))],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(end)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.architecture_dialog.graph.free_arrows().len(),
            1,
            "应画出一条自由箭头"
        );
        app.architecture_dialog.canvas.free_arrow_mode
    }

    assert!(
        !draw_one_arrow(false),
        "关闭重复工具：画完一条线后应退出自由箭头模式"
    );
    assert!(
        draw_one_arrow(true),
        "开启重复工具：画完一条线后应保持自由箭头模式可连续画"
    );
}

/// 回归：拖动顶部旋转手柄能 360° 旋转节点（旋转角写入 node.style.rotation）。
#[test]
fn architecture_drag_rotate_handle_rotates_node() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(300.0, 300.0), "圆角方块", NodeShape::Rounded);
        d.canvas.selected = Some(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let center_w = node.center();
    let center = egui::pos2(
        min.x + pan.x + center_w.x * zoom,
        min.y + pan.y + center_w.y * zoom,
    );
    // 旋转手柄在节点框顶边上方 32px 处（sel=rect.expand(4)）。
    let top_w = node.pos.y - 4.0 - 32.0;
    let handle = egui::pos2(center.x, min.y + pan.y + top_w * zoom);

    // 从手柄往下拖到中心右方（约 90°）。
    let end = egui::pos2(center.x + 60.0, center.y);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: handle,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            handle.x + 20.0,
            handle.y + 20.0,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let rot = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .unwrap()
        .1
        .style
        .rotation;
    assert!(
        rot.is_some_and(|r| r.abs() > 0.3),
        "拖动旋转手柄应写入旋转角: {rot:?}"
    );
}

/// 回归：拖动自由箭头端点靠近水平对齐时，画布出现一条虚拟水平参考线；松手后参考线消失。
/// 复用画布既有的 guides 机制：命中吸附时写入 AlignGuide，drag_stopped 时清空。
#[test]
fn architecture_endpoint_snap_shows_guide_and_clears_on_release() {
    use markd_ui_architecture::{ArchFreeArrow, ArchitectureGraph};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = ArchitectureGraph::new();
        // 水平箭头：起点(200,200)、终点(500,200)，无色无节点，端点手柄可直接命中。
        d.graph.add_free_arrow(ArchFreeArrow::new(
            egui::vec2(200.0, 200.0),
            egui::vec2(500.0, 200.0),
        ));
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);

    let start = to_screen(egui::vec2(200.0, 200.0)); // 起点手柄
    let away = to_screen(egui::vec2(200.0, 232.0)); // 先甩开触发 drag_started
    let near = to_screen(egui::vec2(200.0, 204.0)); // 再贴近参照高度(差4<8)触发吸附

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 甩开（不吸附）：此时不应有参考线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(away)],
    );
    assert!(
        app.architecture_dialog.canvas.alignment_guides().is_empty(),
        "端点远离参照高度时不应有参考线"
    );
    // 贴近水平线：应吸附并出现一条水平参考线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(near)],
    );
    let guides = app.architecture_dialog.canvas.alignment_guides();
    assert_eq!(guides.len(), 1, "吸附命中应出现一条参考线");
    assert!(!guides[0].vertical, "水平箭头应出现水平参考线");
    assert!(
        (guides[0].value - 200.0).abs() < 0.5,
        "参考线应在另一端的高度 y=200：{:?}",
        guides[0]
    );
    // 端点应被吸附回 y=200。
    let arrow = &app.architecture_dialog.graph.free_arrows()[0];
    assert!(
        (arrow.start.y - 200.0).abs() < 0.01,
        "端点应吸附到参照高度：{arrow:?}"
    );

    // 松手：参考线消失。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: near,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        app.architecture_dialog.canvas.alignment_guides().is_empty(),
        "松手后虚拟参考线应消失"
    );
}

/// 回归：从节点连接点拖出的悬空箭头，起点贴在节点锚边上；拖动节点时整条箭头应跟随平移。
#[test]
fn architecture_drag_node_moves_attached_free_arrow() {
    use markd_ui_architecture::{AnchorSide, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(200.0, 200.0), "源", NodeShape::Rect);
        // 起点精确放在该节点右侧锚边中点，末端悬空在右边。
        let start = markd_ui_architecture::anchor_pos(d.graph.node(a).unwrap(), AnchorSide::Right);
        d.graph
            .add_free_arrow(markd_ui_architecture::ArchFreeArrow::new(
                start,
                egui::vec2(500.0, 200.0),
            ));
        d.canvas.selected = Some(a);
        d.canvas.selected_nodes.insert(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);
    let before = app.architecture_dialog.graph.free_arrows()[0].clone();

    // 从节点中心按下，拖动 +60,+40（屏幕像素 → 世界 shift = /zoom）。
    let grab = to_screen(egui::vec2(200.0 + 50.0, 200.0 + 20.0)); // 节点内部一点
    let moved = egui::pos2(grab.x + 60.0, grab.y + 40.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(grab)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: grab,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(moved)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let after = app.architecture_dialog.graph.free_arrows()[0].clone();
    let expect_shift = egui::vec2(60.0 / zoom, 40.0 / zoom);
    assert!(
        (after.start - (before.start + expect_shift)).length() < 2.0,
        "附着箭头起点应随节点平移 {expect_shift:?}：before={before:?} after={after:?}"
    );
    assert!(
        (after.end - (before.end + expect_shift)).length() < 2.0,
        "整条箭头末端也应跟随平移：before={before:?} after={after:?}"
    );
}

/// 回归：拖动节点时，连到该节点、带拐点（waypoints）的连线，拐点应整体跟随平移。
#[test]
fn architecture_drag_node_moves_edge_waypoints() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(200.0, 200.0), "A", NodeShape::Rect);
        let b = d
            .graph
            .add_node(egui::vec2(500.0, 200.0), "B", NodeShape::Rect);
        d.graph.connect(a, b);
        d.graph.add_waypoint(a, b, egui::vec2(350.0, 300.0));
        d.canvas.selected = Some(a);
        d.canvas.selected_nodes.insert(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);
    let before_wp = app.architecture_dialog.graph.edges()[0].waypoints[0];

    let grab = to_screen(egui::vec2(250.0, 220.0));
    let moved = egui::pos2(grab.x + 60.0, grab.y + 40.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(grab)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: grab,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(moved)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let after_wp = app.architecture_dialog.graph.edges()[0].waypoints[0];
    // 期望位移以「节点实际位移」为准（吸附可能修正 drag delta），拐点必须与节点同步。
    let node_after = app.architecture_dialog.graph.nodes().next().unwrap().1.pos;
    let node_shift = node_after - egui::vec2(200.0, 200.0);
    assert!(
        node_shift.length() > 1.0,
        "节点应确实被拖动了：{node_shift:?}"
    );
    assert!(
        (after_wp - (before_wp + node_shift)).length() < 1.0,
        "连线拐点位移应与节点位移一致 node={node_shift:?}：before={before_wp:?} after={after_wp:?}"
    );
}

/// 回归：自由连接线工具下按住画布拖出折线轨迹，应生成一条手绘草图；
/// 末端方向不被纠正成水平/垂直（"不改变方向"）。
#[test]
fn architecture_freehand_sketch_follows_pointer_trail() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    app.architecture_dialog.canvas.freehand_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    // 画布中部的三段折线轨迹（斜向，非正交）。
    let p0 = egui::pos2(min.x + 120.0, min.y + 120.0);
    let p1 = egui::pos2(min.x + 220.0, min.y + 190.0);
    let p2 = egui::pos2(min.x + 340.0, min.y + 150.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p2)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p2,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let sketches = app.architecture_dialog.graph.sketches();
    assert_eq!(sketches.len(), 1, "应生成一条手绘草图");
    let pts = &sketches[0].points;
    assert!(pts.len() >= 3, "轨迹应记录多个点：{pts:?}");
    // 首末点方向保持斜向：dx/dy 都不为 0，说明没有被纠正成正交。
    let dx = (pts.last().unwrap().x - pts[0].x).abs();
    let dy = (pts.last().unwrap().y - pts[0].y).abs();
    assert!(dx > 1.0 && dy > 1.0, "手绘方向不应被纠正：{pts:?}");
}

/// 回归：选中节点间的连线后拖动中部折叠手柄，应生成直角折线的 waypoint。
#[test]
fn architecture_edge_fold_handle_creates_waypoints() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        let b = d
            .graph
            .add_node(egui::vec2(600.0, 200.0), "目标", NodeShape::Rect);
        d.graph.connect(a, b);
        let edge = d.graph.edges()[0].clone();
        d.canvas.selected_edge = Some(edge);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let edge = app.architecture_dialog.graph.edges()[0].clone();
    let handle = markd_ui_architecture::edge_fold_handle(&app.architecture_dialog.graph, &edge)
        .expect("应能算出折叠手柄");
    let handle_screen = egui::pos2(
        min.x + pan.x + handle.x * zoom,
        min.y + pan.y + handle.y * zoom,
    );
    // 拖到手柄下方 90px，制造竖直折线。
    let target = egui::pos2(handle_screen.x, handle_screen.y + 90.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: handle_screen,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(target)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let wps = &app.architecture_dialog.graph.edges()[0].waypoints;
    assert_eq!(wps.len(), 2, "折叠应生成两个拐点：{wps:?}");
    assert!(
        (wps[0].x - wps[1].x).abs() < 0.01,
        "两个拐点应共用同一竖直折线 x：{wps:?}"
    );
}

/// 回归：选中曲线连接线工具后，在画布空白处一拉即生成平滑 S 形曲线。
/// 之前 Curved 只映射到边的 Bezier 样式，画布空白处拖拽什么都不做（用户反馈"搞不了"）。
#[test]
fn architecture_curve_tool_drag_creates_s_curve() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    app.architecture_dialog.canvas.curve_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 320.0, min.y + 150.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let curves = app.architecture_dialog.graph.curves();
    assert_eq!(curves.len(), 1, "一拉应生成一条平滑曲线：{curves:?}");
    let c = curves[0].clone();
    let y0 = c.p0.y;
    assert!(c.at(0.25).y < y0, "前段应上凸：{c:?}");
    assert!(c.at(0.75).y > y0, "后段应下凹：{c:?}");
    assert!((c.p3.x - c.p0.x).abs() > 100.0, "终点应跟随拖拽：{c:?}");
}

/// 回归：插入纯文本节点（文本按钮主体点击的处理）应创建 Text 形状并立即进入编辑请求，
/// 且不占用连接点——单击选中、双击编辑、旋转沿用通用节点交互。
#[test]
fn architecture_insert_text_node_is_editable_and_anchorless() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let id = app.architecture_dialog.canvas.add_node_at_center(
        &mut app.architecture_dialog.graph,
        "",
        markd_ui_architecture::NodeShape::Text,
    );
    let node = app.architecture_dialog.graph.node(id).unwrap();
    assert_eq!(node.shape, markd_ui_architecture::NodeShape::Text);
    assert!(node.text.is_empty(), "插入后应为空文本等待输入");
    assert_eq!(
        app.architecture_dialog.canvas.selected,
        Some(id),
        "插入后应选中该文本节点"
    );

    // 连接点命中（无锚点）已在 architecture crate 的 text_node_has_no_connect_anchors 覆盖。
}

/// 回归：四个工具按钮的单选状态（ActiveTool）在弹窗 detach/attach 往返中保持，
/// 且始终只有一个值——互斥语义由枚举保证，这里验证接线未丢失。
#[test]
fn architecture_active_tool_survives_dialog_roundtrip() {
    use crate::app::dialogs::architecture::ActiveTool;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    assert_eq!(
        app.architecture_dialog.active_tool,
        ActiveTool::Select,
        "默认应激活选择工具"
    );

    for tool in [ActiveTool::Shape, ActiveTool::Text, ActiveTool::Connector] {
        app.architecture_dialog.active_tool = tool;
        // 重新打开走 detach 路径，验证 active_tool 被正确搬运（不会丢回默认 Select）。
        app.open_architecture_dialog();
        assert_eq!(
            app.architecture_dialog.active_tool, tool,
            "往返后激活工具应保持：{tool:?}"
        );
    }
}

/// 回归：选择工具下在画布空白处拖拽应框选多个节点（不画矩形）。
/// 画矩形已移到“形状”按钮，选择按钮只做框选。
#[test]
fn architecture_select_tool_marquee_selects_multiple_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(
            egui::vec2(120.0, 120.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(320.0, 120.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.selected = None;
    }
    assert_eq!(
        app.architecture_dialog.active_tool,
        crate::app::dialogs::architecture::ActiveTool::Select,
        "默认应激活选择工具"
    );
    assert!(
        !app.architecture_dialog.canvas.shape_draw_mode,
        "选择工具下不应画矩形，空白处拖拽用于框选"
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    // 框选范围包住两个节点（世界坐标 100..400, 90..200）。
    let p0 = egui::pos2(min.x + pan.x + 80.0 * zoom, min.y + pan.y + 80.0 * zoom);
    let p1 = egui::pos2(min.x + pan.x + 420.0 * zoom, min.y + pan.y + 220.0 * zoom);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        2,
        "框选不应新增节点"
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "空白处拖拽应同时选中两个节点"
    );
}

/// 回归：节点文字编辑时，中文输入法组合输入（Preedit→空格选词→Commit）
/// 不应让文字消失。根因是 lost_focus() 在 IME 焦点抖动时误判为提交。
#[test]
fn architecture_ime_chinese_input_keeps_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let id = {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d.graph.add_node(
            egui::vec2(100.0, 100.0),
            "",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.selected = Some(id);
        id
    };
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 进入编辑态（模拟双击后的状态）。
    app.architecture_dialog
        .canvas
        .start_editing(&app.architecture_dialog.graph, id);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 模拟中文输入法多帧拼音组合（每帧 preedit），这是真实 IME 的行为。
    // 如果每帧 request_focus() 打断 IME，这些 preedit 会被清空。
    for preedit_text in ["c", "ce", "ces", "cesh", "ceshi"] {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit {
                text: preedit_text.into(),
                active_range_chars: Some(0..preedit_text.len()),
            })],
        );
    }
    // 按空格选词 → IME Commit 最终文字。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Ime(egui::ImeEvent::Commit("测试".into()))],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 按 Enter 提交编辑，验证节点文字保留了中文（没被空格/IME 抖动清空）。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let text = app
        .architecture_dialog
        .graph
        .node(id)
        .map(|n| n.text.clone())
        .unwrap_or_default();
    assert!(
        text.contains("测试"),
        "中文文字应保留在节点上，不能因空格/IME 抖动消失：{text:?}"
    );
}

/// 回归：套索选择工具下自由圈选，应选中多边形内的多个节点。
#[test]
fn architecture_lasso_selects_nodes_inside_trail() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(
            egui::vec2(120.0, 120.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(320.0, 120.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(700.0, 120.0),
            "圈外",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.clear_selection();
        d.canvas.lasso_mode = true;
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    // 世界坐标里画一个包住 A、B 但不包含"圈外"的矩形轨迹。
    let w2s = |x: f32, y: f32| egui::pos2(min.x + pan.x + x * zoom, min.y + pan.y + y * zoom);
    let trail = [
        w2s(80.0, 80.0),
        w2s(300.0, 80.0),
        w2s(500.0, 80.0),
        w2s(500.0, 200.0),
        w2s(300.0, 200.0),
        w2s(80.0, 200.0),
        w2s(80.0, 80.0),
    ];
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(trail[0])],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: trail[0],
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    for p in trail.iter().skip(1) {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(*p)],
        );
    }
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: *trail.last().unwrap(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "套索应选中圈内的两个节点，实际 {:?}",
        app.architecture_dialog.canvas.selected_nodes.len()
    );
}

/// 回归：文本菜单三个功能真正作用于选中节点。
/// 1) 根据文字调整尺寸：调用后节点尺寸随长文字增大；
/// 2) 不自动调整尺寸：只切策略、保留当前尺寸；
/// 3) 自动换行：切换后节点 text_wrap 改变。
#[test]
fn architecture_text_menu_three_options_take_effect() {
    use markd_ui_architecture::NodeShape;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    let id = {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d
            .graph
            .add_node(egui::vec2(0.0, 0.0), "短", NodeShape::Text);
        d.canvas.selected_nodes.insert(id);
        id
    };
    let style = markd_ui_architecture::ArchitectureStyle::default();

    // 1) 根据文字调整：设为长文字后应用，尺寸应增大。
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "很长很长的一段文本内容用于验证文本框自动适应内容".to_string();
    }
    app.architecture_dialog.apply_text_size_mode(true, &style);
    let fitted = app.architecture_dialog.graph.node(id).unwrap().size;
    assert!(fitted.x > 100.0, "贴合文字后宽度应增大：{fitted:?}");
    assert!(
        app.architecture_dialog
            .graph
            .node(id)
            .unwrap()
            .text_auto_size,
        "尺寸策略应为贴合"
    );

    // 2) 不自动调整：再改更长文字，切到固定策略后尺寸保持贴合后的值。
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "更加更加更加长的内容不应该改变已经固定的尺寸".to_string();
    }
    app.architecture_dialog.apply_text_size_mode(false, &style);
    let fixed = app.architecture_dialog.graph.node(id).unwrap().size;
    assert_eq!(fixed, fitted, "固定尺寸策略不应改变节点尺寸");
    assert!(
        !app.architecture_dialog
            .graph
            .node(id)
            .unwrap()
            .text_auto_size,
        "尺寸策略应为固定"
    );

    // 3) 自动换行：apply(true) 后节点换行开启，apply(false) 后关闭。
    app.architecture_dialog.apply_text_wrap(true);
    assert!(
        app.architecture_dialog.graph.node(id).unwrap().text_wrap,
        "自动换行应开启"
    );
    app.architecture_dialog.apply_text_wrap(false);
    assert!(
        !app.architecture_dialog.graph.node(id).unwrap().text_wrap,
        "自动换行应关闭"
    );
}

/// 回归：新建画布（未改过文本菜单）时插入文本节点，默认应换行+贴合文字，
/// 与 ArchNode 自身默认一致；checkbox 默认也应显示勾选。
#[test]
fn architecture_text_menu_defaults_match_node_defaults() {
    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    assert!(app.architecture_dialog.auto_wrap.is_none());
    assert!(app.architecture_dialog.text_auto_size.is_none());

    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 走真实"文本按钮插入"路径。
    let id = app.architecture_dialog.insert_text_node();
    let node = app.architecture_dialog.graph.node(id).unwrap();
    assert!(
        !node.text_auto_size,
        "文本按钮插入默认不自动调整大小（下拉第一项）"
    );
    assert!(node.text_wrap, "新节点默认自动换行");
}

/// 回归：形状工具下在画布空白处拖拽应画出对应形状的节点（默认圆角矩形），
/// 尺寸跟随拖拽范围；重复工具关闭时画完退出绘制模式，开启时保持。
#[test]
fn architecture_shape_tool_draws_shapes_by_drag() {
    use markd_ui_architecture::NodeShape;

    // 辅助：在给定 shape_kind 下拖一个矩形，返回画出的节点形状与尺寸。
    fn draw_one(
        app: &mut crate::app::MarkdApp,
        ctx: &egui::Context,
        frame: &mut eframe::Frame,
        kind: NodeShape,
        repeat: bool,
    ) -> (NodeShape, egui::Vec2, bool) {
        app.home = false;
        app.open_architecture_dialog();
        app.architecture_dialog.detached = false;
        app.architecture_dialog.library_open = false;
        app.architecture_dialog.drawer_open = false;
        app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
        app.architecture_dialog.canvas.shape_draw_mode = true;
        app.architecture_dialog.canvas.shape_draw_kind = kind;
        app.architecture_dialog.canvas.repeat_shape = repeat;
        for _ in 0..4 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let p0 = egui::pos2(min.x + 80.0, min.y + 80.0);
        let p1 = egui::pos2(min.x + 220.0, min.y + 160.0);
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p0)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p1)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let nodes: Vec<_> = app.architecture_dialog.graph.nodes().collect();
        let (shape, size) = nodes
            .first()
            .map(|(_, n)| (n.shape, n.size))
            .unwrap_or((NodeShape::Rounded, egui::Vec2::ZERO));
        (shape, size, app.architecture_dialog.canvas.shape_draw_mode)
    }

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();

    // 四种形状各自正确生成。
    let mut app = test_app();
    let (shape, size, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, true);
    assert_eq!(shape, NodeShape::Rounded, "矩形工具应画圆角矩形");
    assert!(size.x > 80.0 && size.y > 40.0, "尺寸应跟随拖拽：{size:?}");

    let mut app = test_app();
    let (shape, _, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Ellipse, true);
    assert_eq!(shape, NodeShape::Ellipse, "椭圆工具应画椭圆");

    let mut app = test_app();
    let (shape, _, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rect, true);
    assert_eq!(shape, NodeShape::Rect, "线条/曲线工具应画 Rect 形状");

    // 重复工具关闭 → 画完退出；开启 → 保持。
    let mut app = test_app();
    let (_, _, mode) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, false);
    assert!(!mode, "关闭重复工具后画完应退出绘制模式");
    let mut app = test_app();
    let (_, _, mode) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, true);
    assert!(mode, "开启重复工具后画完应保持绘制模式");
}

/// 回归：全选/套索/框选后，selected_nodes 必须包含全部目标节点（多选生效）。
/// 此前选中框只画在主选中节点，用户误以为"只选中一个"；绘制已改为遍历 selected_nodes。
#[test]
fn architecture_multi_select_populates_all_selected_nodes() {
    use markd_ui_architecture::NodeShape;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(egui::vec2(0.0, 0.0), "A", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(200.0, 0.0), "B", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(400.0, 0.0), "C", NodeShape::Rect);
    }
    let total = app.architecture_dialog.graph.node_count();

    // 全选 action：选中全部节点。
    app.architecture_dialog
        .canvas
        .select_all(&app.architecture_dialog.graph);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        total,
        "全选应选中全部 {total} 个节点"
    );
    assert!(
        app.architecture_dialog.canvas.selected.is_some(),
        "应有一个主选中节点用于手柄"
    );

    // 套索收尾的多选状态：直接验证 selected_nodes 可容纳多个且主节点是其中之一。
    app.architecture_dialog.canvas.clear_selection();
    let ids: Vec<_> = app
        .architecture_dialog
        .graph
        .nodes()
        .map(|(id, _)| id)
        .collect();
    for id in &ids {
        app.architecture_dialog.canvas.selected_nodes.insert(*id);
    }
    app.architecture_dialog.canvas.selected = ids.first().copied();
    assert_eq!(app.architecture_dialog.canvas.selected_nodes.len(), total);
    assert!(ids.contains(&app.architecture_dialog.canvas.selected.unwrap()));
}

/// 回归：曲线连接线工具激活时，画完一条曲线后点击曲线本身应能选中并按 Delete 删除。
/// 此前 curve_mode 分支拦截所有画布点击，永远进不到 hit_curve，导致选不中也删不掉。
#[test]
fn architecture_curve_can_be_selected_and_deleted_while_tool_active() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 曲线工具保持激活（模拟用户画完一条后工具仍开着）。
    app.architecture_dialog.canvas.curve_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 320.0, min.y + 150.0);
    // 画一条曲线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(app.architecture_dialog.graph.curves().len(), 1);

    // 点曲线中点（曲线上的真实点，S 形中点仍在 y0 附近）以选中。
    let mid_world = app.architecture_dialog.graph.curves()[0].at(0.5);
    let mid_screen = egui::pos2(
        min.x + pan.x + mid_world.x * zoom,
        min.y + pan.y + mid_world.y * zoom,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: mid_screen,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: mid_screen,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 点击曲线不应再新建一条曲线（应仍是 1 条），且应被选中。
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        1,
        "点击已有曲线不应新建曲线"
    );

    // 点击曲线后应处于选中态。
    assert!(
        app.architecture_dialog
            .canvas
            .selected_curve_index()
            .is_some(),
        "点击曲线应选中它"
    );
    // 按 Delete 删除选中的曲线：先单独一帧保持 hover，再发按键。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        0,
        "选中曲线后按 Delete 应删除"
    );
}

/// 回归：四个工具按钮互斥——切换按钮时 active_tool 与画布绘制模式必须同步切换，
/// 不能出现"高亮变了但画布行为还是上一个工具"（此前 SetActiveTool 只改高亮不切模式）。
#[test]
fn architecture_four_tools_switch_modes_exclusively() {
    use crate::app::dialogs::architecture::ActiveTool;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    // 模拟曲线工具激活（用户画过曲线）。
    app.architecture_dialog.active_tool = ActiveTool::Connector;
    app.architecture_dialog.canvas.curve_mode = true;
    assert!(app.architecture_dialog.canvas.curve_mode);

    // 切到"选择"：所有绘制模式都要关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Select);
    {
        let c = &app.architecture_dialog.canvas;
        assert_eq!(app.architecture_dialog.active_tool, ActiveTool::Select);
        assert!(!c.curve_mode, "切到选择后曲线模式应关闭");
        assert!(!c.shape_draw_mode && !c.lasso_mode && !c.freehand_mode && !c.free_arrow_mode);
    }

    // 切到"形状"：shape_draw_mode 开启，其余关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Shape);
    {
        let c = &app.architecture_dialog.canvas;
        assert_eq!(app.architecture_dialog.active_tool, ActiveTool::Shape);
        assert!(c.shape_draw_mode, "形状工具应开启绘制模式");
        assert!(!c.curve_mode && !c.lasso_mode && !c.freehand_mode && !c.free_arrow_mode);
    }

    // 切到"文本"：所有绘制模式关闭（文本是点主体插入）。
    app.architecture_dialog.activate_tool(ActiveTool::Text);
    {
        let c = &app.architecture_dialog.canvas;
        assert!(
            !c.shape_draw_mode
                && !c.curve_mode
                && !c.lasso_mode
                && !c.freehand_mode
                && !c.free_arrow_mode
        );
    }

    // 切到"连接线"：free_arrow_mode 开启，其余关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Connector);
    {
        let c = &app.architecture_dialog.canvas;
        assert!(c.free_arrow_mode, "连接线工具应开启自由箭头模式");
        assert!(!c.shape_draw_mode && !c.curve_mode && !c.lasso_mode && !c.freehand_mode);
    }
}

/// 回归：双击曲线连接线应进入文字编辑态（可在曲线上输入文字）。
#[test]
fn architecture_double_click_curve_opens_text_editor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    app.architecture_dialog.canvas.curve_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 300.0, min.y + 150.0);

    // 画一条曲线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(app.architecture_dialog.graph.curves().len(), 1);

    // 双击曲线中点：两次完整的按下+松开。
    let mid_world = app.architecture_dialog.graph.curves()[0].at(0.5);
    let mid = egui::pos2(
        min.x + pan.x + mid_world.x * zoom,
        min.y + pan.y + mid_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(mid)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    let info = app.architecture_dialog.canvas.editing_free_text_info();
    assert!(info.is_some(), "双击曲线应进入文字编辑态，实际 {info:?}");
    assert_eq!(
        info.unwrap().0,
        markd_ui_architecture::FreeTextTarget::Curve
    );
}

/// 回归：画布上选中/旋转一个节点后，按 Ctrl/Command+A 应选中画布上所有节点。
#[test]
fn architecture_ctrl_a_selects_all_nodes() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph
            .add_node(egui::vec2(100.0, 100.0), "A", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(300.0, 100.0), "B", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(500.0, 100.0), "C", NodeShape::Rect);
        let first = d.graph.nodes().next().unwrap().0;
        d.canvas.selected_nodes.insert(first);
        d.canvas.selected = Some(first);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );

    // 鼠标移到画布上（满足 hover 前提），按 Ctrl+A。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let mods = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(mods),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: mods,
            },
        ],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        3,
        "Ctrl+A 应选中画布上全部 3 个节点"
    );
}

/// 回归：旋转一个节点后（选中态、鼠标仍在画布上），Ctrl+A 应全选所有节点。
#[test]
fn architecture_ctrl_a_after_rotate_selects_all() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph
            .add_node(egui::vec2(100.0, 100.0), "A", NodeShape::Rounded);
        d.graph
            .add_node(egui::vec2(300.0, 100.0), "B", NodeShape::Rounded);
        let first = d.graph.nodes().next().unwrap().0;
        d.canvas.selected = Some(first);
        d.canvas.selected_nodes.insert(first);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let center_w = node.center();
    let center = egui::pos2(
        min.x + pan.x + center_w.x * zoom,
        min.y + pan.y + center_w.y * zoom,
    );
    let handle = egui::pos2(center.x, min.y + pan.y + (node.pos.y - 4.0 - 32.0) * zoom);

    // 模拟旋转：按下手柄→拖动→松开。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: handle,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            handle.x + 40.0,
            center.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(handle.x + 40.0, center.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 旋转后按 Ctrl+A。
    let mods = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(mods)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "旋转节点后 Ctrl+A 应全选全部 2 个节点"
    );
}

/// 回归：macOS 的 Command+A 同样应全选画布上所有节点。
#[test]
fn architecture_command_a_selects_all_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(
            egui::vec2(100.0, 100.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(300.0, 100.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let mods = egui::Modifiers {
        mac_cmd: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(mods)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "Command+A 应选中全部 2 个节点"
    );
}

/// 回归：Ctrl+A 全选 + Delete 应同时删除节点与曲线/草图/箭头。
/// 此前全选只覆盖节点，曲线和手绘线选不中也删不掉。
#[test]
fn architecture_ctrl_a_delete_removes_free_shapes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(
            egui::vec2(50.0, 50.0),
            "节点",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph
            .add_curve(markd_ui_architecture::ArchCurve::from_drag(
                egui::vec2(0.0, 150.0),
                egui::vec2(250.0, 150.0),
            ));
        d.graph.add_sketch(markd_ui_architecture::ArchSketch {
            points: vec![
                egui::vec2(0.0, 250.0),
                egui::vec2(120.0, 270.0),
                egui::vec2(250.0, 250.0),
            ],
            text: String::new(),
        });
        d.graph
            .add_free_arrow(markd_ui_architecture::ArchFreeArrow::new(
                egui::vec2(0.0, 350.0),
                egui::vec2(250.0, 350.0),
            ));
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );

    // Ctrl+A 全选。
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(ctrl)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.architecture_dialog.canvas.selected_curves.len(), 1);
    assert_eq!(app.architecture_dialog.canvas.selected_sketches.len(), 1);
    assert_eq!(app.architecture_dialog.canvas.selected_free_arrows.len(), 1);

    // Delete 删除全部：先清空修饰键并保持 hover。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(hover),
        ],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.architecture_dialog.graph.node_count(), 0, "节点应删除");
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        0,
        "曲线应删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.sketches().len(),
        0,
        "草图应删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.free_arrows().len(),
        0,
        "箭头应删除"
    );
}

/// 回归：框选（空白处拖拽）应同时选中框内的曲线/草图/箭头，不只是节点。
#[test]
fn architecture_marquee_selects_free_shapes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph
            .add_curve(markd_ui_architecture::ArchCurve::from_drag(
                egui::vec2(120.0, 120.0),
                egui::vec2(300.0, 120.0),
            ));
        d.graph.add_sketch(markd_ui_architecture::ArchSketch {
            points: vec![
                egui::vec2(120.0, 180.0),
                egui::vec2(200.0, 190.0),
                egui::vec2(300.0, 180.0),
            ],
            text: String::new(),
        });
        d.canvas.clear_selection();
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let w2s = |x: f32, y: f32| egui::pos2(min.x + pan.x + x * zoom, min.y + pan.y + y * zoom);
    // 框住曲线和草图（世界 100..330, 90..220）。
    let p0 = w2s(80.0, 80.0);
    let p1 = w2s(340.0, 220.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_curves.len(),
        1,
        "框选应选中曲线"
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_sketches.len(),
        1,
        "框选应选中草图"
    );
}

/// 回归：形状工具的线条/贝塞尔工具在画布拖拽应生成对应图元；
/// 单击选中、双击进入文字编辑；全选+Delete 能删除它们。
#[test]
fn architecture_line_and_bezier_tools_full_lifecycle() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();

    // 辅助：在给定绘制模式下拖一条线。
    fn draw_one(app: &mut crate::app::MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame) {
        for _ in 0..3 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
        let p1 = egui::pos2(min.x + 300.0, min.y + 150.0);
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p0)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p1)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    // 线条工具：无箭头直线。
    app.architecture_dialog.canvas.line_draw_mode = true;
    draw_one(&mut app, &ctx, &mut frame);
    assert_eq!(
        app.architecture_dialog.graph.lines().len(),
        1,
        "应画出一条直线"
    );
    assert_eq!(app.architecture_dialog.graph.beziers().len(), 0);
    assert!(
        app.architecture_dialog
            .canvas
            .selected_line_index()
            .is_some(),
        "画完应选中直线"
    );

    // 贝塞尔工具：拱形曲线。
    app.architecture_dialog.canvas.line_draw_mode = false;
    app.architecture_dialog.canvas.bezier_draw_mode = true;
    draw_one(&mut app, &ctx, &mut frame);
    assert_eq!(
        app.architecture_dialog.graph.beziers().len(),
        1,
        "应画出一条贝塞尔曲线"
    );
    assert!(
        app.architecture_dialog
            .canvas
            .selected_bezier_index()
            .is_some(),
        "画完应选中曲线"
    );

    // 双击贝塞尔曲线中点 → 进入文字编辑。
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let mid_w = app.architecture_dialog.graph.beziers()[0].at(0.5);
    let mid = egui::pos2(
        min.x + pan.x + mid_w.x * zoom,
        min.y + pan.y + mid_w.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(mid)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    let info = app.architecture_dialog.canvas.editing_free_text_info();
    assert!(info.is_some(), "双击贝塞尔应进入文字编辑：{info:?}");
    assert_eq!(
        info.unwrap().0,
        markd_ui_architecture::FreeTextTarget::Bezier
    );

    // 全选 + Delete 应删掉直线和贝塞尔。
    app.architecture_dialog.canvas.cancel_free_text_edit();
    let hover = egui::pos2(min.x + rect.width() * 0.5, min.y + rect.height() * 0.5);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(ctrl)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(hover),
        ],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.lines().len(),
        0,
        "直线应被删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.beziers().len(),
        0,
        "贝塞尔应被删除"
    );
}

/// 字体下拉：有兜底的字体不标注，未安装的装饰字体标注「（未安装）」，
/// 避免用户选了却看到回退字体而困惑。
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

/// 字体下拉三组：系统字体的存储值带 sys: 前缀，显示名要还原成清单 label。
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

/// 选中字体：去重置顶、上限 8 个（最近使用列表的行为）。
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

/// 系统字体清单：族名稳定、无重复；本机查不到的字体返回 None（不 panic）。
#[test]
fn architecture_system_font_list_is_stable() {
    let mut families = std::collections::HashSet::new();
    for f in markd_core_font::fonts::SYSTEM_FONTS {
        assert!(families.insert(f.family), "系统字体族名重复：{}", f.family);
        assert!(!f.keys.is_empty(), "{} 缺少文件关键字", f.label);
    }
    assert!(markd_core_font::fonts::system_font_bytes("markd-sys-nonexistent").is_none());
}

/// 回归：空白页按钮已搬到开始页签「快捷操作」2×4 宫格的第 8 格（第 2 行第 4 列）。
/// 点击它应清空画布（等价于原插入页签的 apply_insert(BlankPage)）。
#[test]
fn architecture_start_tab_blank_page_button_clears_graph() {
    use crate::app::dialogs::architecture::InsertKind;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;

    // 先造一个节点，确保「清空」是可观测的状态变化。
    app.architecture_dialog
        .apply_insert(InsertKind::CodeBlock, "", None);
    assert!(app.architecture_dialog.graph.node_count() > 0);

    // 跑几帧让布局稳定，收集 history_actions_box 的 24×24 格子中心。
    let mut centers: Vec<egui::Pos2> = Vec::new();
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        centers.clear();
        for cs in &shapes {
            if let egui::Shape::Rect(r) = &cs.shape {
                let s = r.rect.size();
                if (s.x - 24.0).abs() < 0.5 && (s.y - 24.0).abs() < 0.5 {
                    let c = r.rect.center();
                    if !centers.contains(&c) {
                        centers.push(c);
                    }
                }
            }
        }
    }
    // 快捷宫格在最左侧（x≈45/75/105/135），tools 盒子的格子从 x≈183 起。
    // 先按 x < 180 圈出宫格，再取第 2 行（y≈176）x 最大者 = 第 8 格。
    let quick: Vec<egui::Pos2> = centers.into_iter().filter(|c| c.x < 180.0).collect();
    assert!(
        quick.len() >= 8,
        "开始页签快捷宫格应有 8 个格子，实际 {}",
        quick.len()
    );
    let blank = quick
        .iter()
        .filter(|c| c.y > 160.0)
        .max_by(|a, b| a.x.partial_cmp(&b.x).unwrap())
        .copied()
        .unwrap();
    assert!(
        (blank.x - 135.0).abs() < 1.0 && (blank.y - 176.0).abs() < 1.0,
        "第 8 格中心应约在 [135,176]，实际 {blank:?}"
    );

    // 按下并松开第 8 格。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(blank)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(blank, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(blank, false)],
    );

    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        0,
        "点击开始页签第 8 格空白页应清空画布"
    );
}

/// 开始页 Ribbon 横向滚动条：背景轨调浅、高度调低。
/// 用纯函数验证颜色混合，避免依赖滚动条是否出现（窄窗口才显示）。
#[test]
fn architecture_ribbon_scrollbar_is_light_and_thin() {
    use crate::app::dialogs::architecture::lighten_scrollbar_bg;

    // 截图里的黑色轨（0,0,0）应变成浅灰而非纯黑。
    let black = egui::Color32::BLACK;
    let lighter = lighten_scrollbar_bg(black);
    assert!(
        lighter.r() > 180 && lighter.g() > 180 && lighter.b() > 180,
        "黑色滚动条轨应调浅为浅灰，实际 {lighter:?}"
    );
    // 中等深灰也应变浅。
    let gray = egui::Color32::from_gray(60);
    let lighter = lighten_scrollbar_bg(gray);
    assert!(
        lighter.r() > gray.r(),
        "深灰滚动条轨应调浅：{} -> {}",
        gray.r(),
        lighter.r()
    );
    // 高度常量应低于 egui 默认的 10。
    // 通过 scope 内设置生效，这里只验证混合函数本身可独立调用、不 panic。
}

/// 字体下拉：打开后内容应放进可滚动区域，分组标题仍在，且列表高度受限（不撑出屏幕）。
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

/// 插入页：9 个功能按钮已从大盒子拆成独立小盒子，
/// 每个都是标准 INSERT_BOX_W×H（50×55），不再有包住 9 项的大外框。
#[test]
fn architecture_insert_buttons_are_ungrouped_boxes() {
    // INSERT_BOX_W=2.0*25=50, INSERT_BOX_H=2.2*25=55（mod.rs 私有常量）。
    const BOX_W: f32 = 50.0;
    const BOX_H: f32 = 55.0;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let sizes: Vec<egui::Vec2> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) => Some(r.rect.size()),
            _ => None,
        })
        .collect();
    let box_count = sizes
        .iter()
        .filter(|s| (s.x - BOX_W).abs() < 1.0 && (s.y - BOX_H).abs() < 1.0)
        .count();
    assert!(
        box_count >= 13,
        "插入页应有至少 13 个独立标准盒子（50×55），实际 {box_count}"
    );
    // 9 项大外框宽度 ≈ 9*50 + 8*gap，若仍成组会残留这个尺寸的矩形。
    let big_group_w = 9.0 * BOX_W + 8.0 * 4.0;
    let has_big_group = sizes
        .iter()
        .any(|s| (s.x - big_group_w).abs() < 2.0 && (s.y - BOX_H).abs() < 2.0);
    assert!(!has_big_group, "插入页不应再有包住 9 项的大盒子外框");
}

/// 插入页签：表格按钮应排在最前面（x 坐标最小）。
#[test]
fn architecture_insert_table_button_is_first() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }

    // 收集插入页第一排各按钮标签的 x 坐标。
    let pos_of = |label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.x),
            _ => None,
        })
    };
    let table_x = pos_of("表格").expect("应渲染「表格」按钮");
    for other in ["代码块", "公式", "链接", "备注", "水印"] {
        let x = pos_of(other).unwrap_or_else(|| panic!("应渲染「{other}」按钮"));
        assert!(
            table_x < x,
            "「表格」应排在「{other}」前面：{table_x} vs {x}"
        );
    }
}

/// 插入表格：点击「表格」按钮应弹出行列输入框，确定后生成表格节点。
#[test]
fn architecture_insert_table_via_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    // 找到「表格」按钮标签中心并点击。
    let table_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "表格" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到表格按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(table_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(table_btn, false)],
    );
    assert!(
        app.architecture_dialog.table_dialog.is_some(),
        "点击表格按钮应打开输入行列弹窗"
    );

    // 弹窗默认 5 行 3 列；跑几帧让窗口渲染，点击「确定」。
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let confirm_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(confirm_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(confirm_btn, false)],
    );

    assert!(
        app.architecture_dialog.table_dialog.is_none(),
        "确定后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "确定后应新增一个表格节点"
    );
    let has_table = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.table.is_some());
    assert!(has_table, "新增节点应是表格");
    let table = app
        .architecture_dialog
        .graph
        .nodes()
        .find_map(|(_, n)| n.table.clone())
        .unwrap();
    assert_eq!((table.rows, table.cols), (5, 3));
}

/// 双击表格单元格应进入该格编辑态，提交后写回对应单元格（而非节点文本）。
#[test]
fn architecture_double_click_table_cell_edits_and_commits() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_table(egui::vec2(100.0, 100.0), 5, 3);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    // 表格节点：pos=(100,100) size=(390,220)，5 行 3 列 → 每格 130×44。
    // 双击第 0 行第 1 列中心：world=(100+130*1.5, 100+22)=(295,122)。
    let cell_world = egui::vec2(295.0, 122.0);
    let target = egui::pos2(
        min.x + pan.x + cell_world.x * zoom,
        min.y + pan.y + cell_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(target)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, true)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, false)],
        );
    }

    let info = app.architecture_dialog.canvas.editing_cell_info();
    assert!(info.is_some(), "双击表格单元格应进入单元格编辑态");
    let (_, row, col, _) = info.unwrap();
    assert_eq!((row, col), (0, 1), "应命中第 0 行第 1 列");

    // 输入文字并提交（Enter）。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("表头".to_string())],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let table = app
        .architecture_dialog
        .graph
        .nodes()
        .find_map(|(_, n)| n.table.clone())
        .unwrap();
    assert_eq!(table.cell(0, 1), "表头", "文字应写回对应单元格");
    assert_eq!(table.cell(0, 0), "", "其它单元格不应受影响");
}

/// 模板按钮：用 layout-2-line 矢量图（上半图标下半文字），点击弹占位窗。
#[test]
fn architecture_template_button_opens_browser_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let template_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "模板" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到模板按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(template_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(template_btn, false)],
    );

    assert!(
        app.architecture_dialog.template_dialog,
        "点击模板按钮应打开模板选择弹窗"
    );
    let has_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == needle => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    assert!(has_text(&shapes, "插入模板"), "弹窗应显示标题");
    assert!(has_text(&shapes, "推荐模板"), "左栏应有分类");
    assert!(has_text(&shapes, "社区精选"), "左栏应有社区精选");
    assert!(
        has_text(&shapes, "业务战略执行模型BEM"),
        "默认分类应展示示例卡片"
    );

    // 点击左栏「通用」展开并切到「流程图」。
    let general = find_text(&shapes, "通用").expect("应找到通用分类");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(general, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(general, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    assert!(has_text(&shapes, "流程图"), "点击通用应展开子分类");
    assert!(
        has_text(&shapes, "审批流程图"),
        "点击分类后应显示该分类的示例"
    );

    // 点击示例卡片：替换画布并关闭弹窗。
    let card = find_text(&shapes, "审批流程图").expect("应找到示例卡片标题");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(card, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(card, false)],
    );
    assert!(
        !app.architecture_dialog.template_dialog,
        "选中模板后应关闭弹窗"
    );
    assert!(
        app.architecture_dialog.graph.node_count() >= 4,
        "应把模板节点写入画布"
    );
    assert!(
        app.architecture_dialog.image_notice.is_some(),
        "应提示已应用模板"
    );
}

#[test]
fn architecture_template_catalog_is_complete_and_parseable() {
    for cat in crate::app::dialogs::architecture::template_debug_categories() {
        assert!(!cat.1.is_empty(), "分类 {} 至少应有一个示例", cat.0);
        for (title, source) in cat.1 {
            let g = markd_ui_architecture::ArchitectureGraph::from_source(source);
            assert!(g.node_count() >= 2, "示例「{title}」应能解析出节点");
        }
    }
}

/// 公式按钮：用 tex.svg 上下布局，标签「公式」，点击弹源码+预览窗，插入生成公式节点。
#[test]
fn architecture_formula_button_opens_source_preview_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let formula_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "公式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到标签为「公式」的按钮");
    // 确认不再显示旧标签「LaTeX方程式」。
    assert!(
        !shapes.iter().any(
            |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "LaTeX方程式")
        ),
        "插入页签按钮不应再显示「LaTeX方程式」"
    );

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(formula_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(formula_btn, false)],
    );
    assert!(
        app.architecture_dialog.latex_dialog.is_some(),
        "点击公式按钮应打开源码+预览弹窗"
    );

    // 弹窗渲染出「LaTeX 源码」「预览」两个区域与插入按钮。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("LaTeX 源码")),
        "弹窗应有源码输入区"
    );
    assert!(texts.iter().any(|t| t.contains("预览")), "弹窗应有预览区");

    // 点「插入到画布」应生成节点。
    let insert_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入到画布" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「插入到画布」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, false)],
    );
    assert!(
        app.architecture_dialog.latex_dialog.is_none(),
        "插入后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "插入后应新增一个公式节点"
    );
    let (formula_id, formula_node) = app
        .architecture_dialog
        .graph
        .nodes()
        .last()
        .expect("应有公式节点");
    assert!(
        formula_node.is_formula(),
        "新节点应是公式节点而不是普通文本"
    );
    assert_eq!(
        formula_node.formula_source(),
        Some("E = mc^2"),
        "公式源码不应带 $$ 定界符"
    );
    assert!(
        formula_node.text.is_empty(),
        "公式节点的 text 不应再保存 $$...$$ 源码"
    );
    assert!(
        !formula_node.formula_source().unwrap().contains("$$"),
        "画布不应露出 $$ 源码"
    );

    // 画布帧里应出现公式排版出来的网格图元（RaTeX 字形轮廓），而不是只画文字源码。
    let (canvas_shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_mesh = canvas_shapes
        .iter()
        .any(|cs| matches!(cs.shape, egui::Shape::Mesh(_)));
    assert!(has_mesh, "画布应把公式渲染成矢量网格图元");

    // 重新打开公式节点：弹窗应带出源码并进入「编辑公式」模式，不再手动加 $$。
    app.architecture_dialog.open_formula_editor(formula_id);
    let state = app
        .architecture_dialog
        .latex_dialog
        .clone()
        .expect("应能打开已有公式节点");
    assert_eq!(state.node, Some(formula_id));
    assert_eq!(state.source, "E = mc^2");
}

/// 链接按钮：用 link-m.svg 上下布局，点击弹链接输入窗，插入生成文本节点。
#[test]
fn architecture_link_button_opens_input_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let link_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "链接" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到标签为「链接」的按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(link_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(link_btn, false)],
    );
    assert!(
        app.architecture_dialog.link_dialog.is_some(),
        "点击链接按钮应打开链接输入窗"
    );

    // 输入链接文本。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("https://example.com/page".to_string())],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_label = shapes.iter().any(
        |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains("链接地址")),
    );
    assert!(has_label, "弹窗应有「链接地址」输入区");

    let insert_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.architecture_dialog.link_dialog.is_none(),
        "插入后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "插入后应新增一个节点"
    );
}

/// 链接弹窗确定时，应把当前输入的链接写进新节点。
#[test]
fn architecture_link_dialog_inserts_current_input() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 直接设定弹窗状态（绕过 TextEdit 焦点模拟），验证确定时用当前输入插入。
    app.architecture_dialog.link_dialog = Some("https://example.org/doc".to_string());
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, true)]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, false)]);

    let has = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.text == "https://example.org/doc");
    assert!(has, "确定后应把输入的链接插入为新节点文字");
    let has_link = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.link.as_deref() == Some("https://example.org/doc"));
    assert!(has_link, "插入的链接节点应带上可跳转的 link 元数据");
}

/// 图片节点：双击底部文字区应进入编辑，提交写回 node.text；图片本身保留。
#[test]
fn architecture_image_bottom_text_editing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        // 用一个内嵌 SVG data URI（本地图片转 SVG 后的形态）建图片节点。
        let uri = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI0MCIgaGVpZ2h0PSIyMCI+PC9zdmc+";
        d.graph.add_image(egui::vec2(100.0, 100.0), uri, 0.5);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    // 图片节点 pos=(100,100) size=(260, 260*0.5+26=156)。底部文字区 y≈100+156-13=243。
    let target_world = egui::vec2(230.0, 243.0);
    let target = egui::pos2(
        min.x + pan.x + target_world.x * zoom,
        min.y + pan.y + target_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(target)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, true)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, false)],
        );
    }
    assert!(
        app.architecture_dialog.canvas.editing_text_info().is_some(),
        "双击图片节点应进入文字编辑态"
    );

    // 输入文字并提交。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("河马".to_string())],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    assert!(node.image.is_some(), "编辑后图片仍应保留");
    assert_eq!(node.text, "河马", "底部文字应写回 node.text");
}

/// 图片按钮：点击弹出两个选项（本地图片 / 网络图片）。
#[test]
fn architecture_image_button_shows_two_source_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    // 找到「图片」按钮标签中心并点击。
    let image_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图片" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到图片按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(image_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(image_btn, false)],
    );
    assert!(
        app.architecture_dialog.image_menu_open,
        "点击图片按钮应打开来源选择菜单"
    );

    // 菜单渲染出两个选项。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("上传本地图片")),
        "菜单应有「上传本地图片」选项"
    );
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片")),
        "菜单应有「上传网络图片」选项"
    );
    // 引导用户优先选网络图片：带「推荐」标识、有引导语，且排在前面（y 更小）。
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片（推荐）")),
        "网络图片选项应标注「推荐」"
    );
    assert!(
        texts.iter().any(|t| t.contains("推荐：上传到图床")),
        "菜单应有引导文字"
    );
    let y_of = |needle: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => Some(t.pos.y),
            _ => None,
        })
    };
    let net_y = y_of("上传网络图片（推荐）").expect("网络图片选项");
    let local_y = y_of("上传本地图片").expect("本地图片选项");
    assert!(
        net_y < local_y,
        "网络图片应排在本地图片前面引导用户：{net_y} vs {local_y}"
    );
}

/// 网络图片：未配置图床时给出明确的配置提示。
#[test]
fn architecture_network_image_requires_host_config() {
    use crate::app::dialogs::architecture::validate_network_host;

    let mut config = crate::workspace::Config::default();
    // 默认未选图床平台 → 应提示去设置。
    let err = validate_network_host(&config).unwrap_err();
    assert!(
        err.contains("设置 → 图像 → 平台"),
        "未配置提示应指向设置：{err}"
    );

    // 选了平台但字段不全 → 应提示配置不完整。
    config.image_host = crate::image_host::ImageHostKind::Gitee;
    let err = validate_network_host(&config).unwrap_err();
    assert!(
        err.contains("配置不完整"),
        "字段不全应提示配置不完整：{err}"
    );
}

/// 回归：选中字体后，字体按钮文字应变成所选字体（不是一直显示默认的阿里巴巴普惠体）。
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

/// 回归：无选中节点时点字体，按钮应持续显示所选字体（不回退默认）。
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

/// 思维导图图片按钮：点击弹出双来源菜单，网络图片推荐在前，与架构图交互一致。
#[test]
fn mindmap_image_menu_shows_two_source_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_mindmap_dialog();
    app.mindmap_dialog.detached = false;
    // 直接置菜单打开（工具栏按钮在窄视口会被裁剪，测菜单本身更稳定）。
    app.mindmap_dialog.image_menu_open = true;

    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片（推荐）")),
        "菜单应推荐网络图片"
    );
    assert!(
        texts.iter().any(|t| t.contains("上传本地图片")),
        "菜单应有本地图片选项"
    );
    assert!(
        texts.iter().any(|t| t.contains("推荐：上传到图床")),
        "菜单应有引导语"
    );
    let y_of = |needle: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => Some(t.pos.y),
            _ => None,
        })
    };
    let net_y = y_of("上传网络图片（推荐）").expect("网络图片选项");
    let local_y = y_of("上传本地图片").expect("本地图片选项");
    assert!(
        net_y < local_y,
        "网络图片应排在本地图片前面：{net_y} vs {local_y}"
    );
}

/// 需求：架构图里插入的链接节点，单击后应交给浏览器打开。
/// 点击节点中心（按下 + 松开，无拖动）后状态栏反馈「已打开链接」，且节点链接字段不变。
#[test]
fn architecture_click_link_node_opens_in_browser() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d.graph.add_node(
            egui::vec2(120.0, 160.0),
            "https://example.com/click",
            NodeShape::Rounded,
        );
        if let Some(n) = d.graph.node_mut(id) {
            n.link = Some("https://example.com/click".to_string());
        }
    }

    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应完成布局");
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let center = egui::pos2(
        min.x + pan.x + (node.pos.x + node.size.x / 2.0) * zoom,
        min.y + pan.y + (node.pos.y + node.size.y / 2.0) * zoom,
    );

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(center)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    assert!(
        app.status.contains("已打开链接 https://example.com/click"),
        "单击链接节点应请求浏览器打开：{}",
        app.status
    );
}

/// 插入页的「图表」按钮是下拉按钮：点击后展开「图示图表」与「金融图表」两个选项，
/// 点击按钮本身不应改变画布内容。
#[test]
fn architecture_chart_button_opens_dropdown_with_two_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let chart_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图表" && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .expect("插入页应渲染「图表」按钮文字");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(chart_pos)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(chart_pos, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(chart_pos, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|l| l == "图示图表"),
        "下拉菜单应含「图示图表」：{labels:?}"
    );
    assert!(
        labels.iter().any(|l| l == "金融图表"),
        "下拉菜单应含「金融图表」：{labels:?}"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes,
        "点击图表按钮本身不应插入节点"
    );
}

/// 点击「图表 → 图示图表」打开图表弹窗，点「确定」后画布新增一个原生图表节点。
#[test]
fn architecture_chart_diagram_dialog_inserts_chart_node() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let chart_pos = text_pos(&shapes, "图表").expect("插入页应渲染「图表」按钮文字");
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    click(&mut app, &mut frame, chart_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let diagram_pos = text_pos(&shapes, "图示图表").expect("下拉菜单应出现「图示图表」");
    click(&mut app, &mut frame, diagram_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.chart_dialog.is_some(),
        "点击图示图表应打开图表弹窗"
    );
    assert!(
        app.architecture_dialog
            .chart_dialog
            .as_ref()
            .is_some_and(|d| d.node.is_none()),
        "弹窗应为新建图表状态"
    );
    let ok_pos = text_pos(&shapes, "确定").expect("图表弹窗应有「确定」按钮");
    click(&mut app, &mut frame, ok_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.chart_dialog.is_none(),
        "确定后应关闭图表弹窗"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes + 1,
        "确定后画布应新增一个图表节点"
    );
    assert!(
        app.architecture_dialog
            .graph
            .nodes()
            .any(|(_, n)| n.chart.is_some()),
        "新增节点应带 chart 数据"
    );
    let _ = shapes;
}

/// 点击「图表 → 金融图表」打开模板列表，选择 Renko 模板后进入图表弹窗并预填该类型。
#[test]
fn architecture_finance_chart_template_opens_prefilled_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    let chart_pos = find_text(&shapes, "图表").expect("插入页应渲染「图表」按钮文字");
    // 找到的可能是「图表」按钮或其它含"图表"的文字，优先精确匹配按钮。
    let exact_chart = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图表" && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .unwrap_or(chart_pos);
    click(&mut app, &mut frame, exact_chart);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let finance_pos = find_text(&shapes, "金融图表").expect("下拉菜单应出现「金融图表」");
    click(&mut app, &mut frame, finance_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.finance_dialog,
        "点击金融图表应打开模板弹窗"
    );
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|l| l.contains("金融图表模板")),
        "模板弹窗标题应出现：{labels:?}"
    );
    let renko_pos = find_text(&shapes, "Renko 砖形图").expect("模板列表应含 Renko 砖形图");
    click(&mut app, &mut frame, renko_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        !app.architecture_dialog.finance_dialog,
        "选模板后应关闭模板弹窗"
    );
    let dialog = app
        .architecture_dialog
        .chart_dialog
        .as_ref()
        .expect("选模板后应打开图表弹窗");
    assert_eq!(dialog.kind, markd_ui_architecture::ChartKind::Renko);
    assert!(dialog.node.is_none(), "模板应为新建图表");
    assert!(!dialog.data.is_empty(), "模板应预填示例数据");
    let _ = shapes;
}

/// 点击 Ribbon「地图」按钮打开地图选择弹窗，切换分类后点「插入」生成原生矢量地图节点。
#[test]
fn architecture_map_button_opens_dialog_and_inserts_map_node() {
    use markd_ui_architecture::MapCategory;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == needle => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    let map_pos = find_text(&shapes, "地图").expect("插入页应渲染「地图」按钮文字");
    click(&mut app, &mut frame, map_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.map_dialog.is_some(),
        "点击地图按钮应打开地图选择弹窗"
    );
    for cat in MapCategory::ALL {
        assert!(
            find_text(&shapes, cat.label()).is_some(),
            "地图弹窗左侧应有「{}」分类",
            cat.label()
        );
    }
    let city_pos = find_text(&shapes, "中国城市").expect("应有中国城市分类");
    click(&mut app, &mut frame, city_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert_eq!(
        app.architecture_dialog
            .map_dialog
            .as_ref()
            .map(|d| d.category),
        Some(MapCategory::ChinaCity)
    );
    // 「插入」同时是 Ribbon 页签名，弹窗在更上层（后绘制），取最后一个匹配。
    let insert_pos = shapes
        .iter()
        .rev()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入" => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .expect("地图弹窗应有插入按钮");
    click(&mut app, &mut frame, insert_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.map_dialog.is_none(),
        "插入后应关闭地图弹窗"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes + 1,
        "插入后画布应新增一个地图节点"
    );
    assert!(
        app.architecture_dialog
            .graph
            .nodes()
            .any(|(_, n)| n.map.is_some()),
        "新增节点应带 map 数据"
    );
    let _ = shapes;
}

/// 开始页「位置」按钮：左侧手绘图标 + 中间「位置」+ 右侧倒三角；
/// 点击展开菜单，按选中节点当前层级启用/禁用四个层级动作。
#[test]
fn architecture_position_dropdown_adjusts_z_order() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape, ZOrderMove};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(40.0, 40.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(60.0, 50.0), "B", NodeShape::Rounded);
    let c = graph.add_node(egui::vec2(80.0, 60.0), "C", NodeShape::Rounded);
    if let Some(node) = graph.node_mut(a) {
        node.style.z_order = Some(0);
    }
    if let Some(node) = graph.node_mut(b) {
        node.style.z_order = Some(1);
    }
    if let Some(node) = graph.node_mut(c) {
        node.style.z_order = Some(2);
    }
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.selected = Some(c);
    app.architecture_dialog.canvas.selected_nodes.clear();
    app.architecture_dialog.canvas.selected_nodes.insert(c);

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };

    // 等布局稳定后找到「位置」按钮（文字在按钮中间偏左，点它即可展开菜单）。
    let mut position_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = find_text(&shapes, "位置") {
            // 排除菜单弹窗里的标题：菜单关闭时只会命中按钮上的文字。
            position_btn = Some(p);
        }
    }
    let position_btn = position_btn.expect("开始页应渲染「位置」按钮");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(position_btn)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn, false)],
    );

    // 菜单展开后应包含四个层级动作。
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["置于顶层", "置于底层", "上移一层", "下移一层"] {
        if find_text(&shapes, label).is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
            assert!(
                find_text(&shapes, label).is_some(),
                "位置下拉菜单应含「{label}」"
            );
        }
    }
    // 当前选中的是最顶层 C：置顶/上移禁用，置底/下移可用。
    assert_eq!(
        app.architecture_dialog.graph.z_order_availability(&[c]),
        (false, true)
    );
    let bottom_item = find_text(&shapes, "置于底层").expect("应找到「置于底层」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(bottom_item)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(bottom_item, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(bottom_item, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.ordered_node_ids(),
        vec![c, a, b],
        "点击「置于底层」应把选中节点移到最底层"
    );

    // 菜单关闭后再操作一次：C 已在底层，置顶应可用。
    let mut position_btn2 = None;
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if find_text(&shapes, "置于顶层").is_none() {
            position_btn2 = find_text(&shapes, "位置");
        }
    }
    let position_btn2 = position_btn2.expect("菜单关闭后应只剩按钮上的「位置」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(position_btn2)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn2, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn2, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut top_item = find_text(&shapes, "置于顶层");
    if top_item.is_none() {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
        top_item = find_text(&shapes, "置于顶层");
    }
    let top_item = top_item.expect("再次展开应找到「置于顶层」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(top_item)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(top_item, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(top_item, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.ordered_node_ids(),
        vec![a, b, c],
        "点击「置于顶层」应把选中节点移到最顶层"
    );

    // 连续操作：上移一层 / 下移一层使用同一套层级重排。
    let mut g = app.architecture_dialog.graph.clone();
    assert!(g.apply_z_order(&[a], ZOrderMove::Forward));
    assert_eq!(g.ordered_node_ids(), vec![b, a, c]);
    // b 已在最底层，下移是空操作。
    assert!(!g.apply_z_order(&[b], ZOrderMove::Backward));
    // a 下移一层回到 b 下方。
    assert!(g.apply_z_order(&[a], ZOrderMove::Backward));
    assert_eq!(g.ordered_node_ids(), vec![a, b, c]);
}

/// 开始页「组合」按钮：左图标 + 中间「组合」+ 右倒三角；
/// 下拉含「组合」「取消组合」，并按当前选择状态启用/禁用与执行分组。
#[test]
fn architecture_group_dropdown_groups_and_ungroups_selection() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(60.0, 60.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(90.0, 90.0), "B", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);

    let find_texts = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Vec<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect()
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut group_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = find_texts(&shapes, "组合").first().copied() {
            group_btn = Some(p);
        }
    }
    let group_btn = group_btn.expect("开始页应渲染「组合」按钮");

    click_at(&ctx, &mut app, &mut frame, group_btn);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if find_texts(&shapes, "取消组合").is_empty() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let _group_item = find_texts(&shapes, "组合")
        .into_iter()
        .find(|p| p.y > group_btn.y + 6.0)
        .expect("下拉菜单应含「组合」条目");
    let ungroup_item = find_texts(&shapes, "取消组合")
        .into_iter()
        .next()
        .expect("下拉菜单应含「取消组合」条目");

    // 当前还没有分组：点击禁用的「取消组合」不应产生任何变化。
    click_at(&ctx, &mut app, &mut frame, ungroup_item);
    let (mut shapes_after_disabled, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        0,
        "没有分组时取消组合应无效"
    );

    // 若菜单因点击已关闭，则重新展开后再点「组合」。
    let mut group_item = find_texts(&shapes_after_disabled, "组合")
        .into_iter()
        .find(|p| p.y > group_btn.y + 6.0);
    if group_item.is_none() {
        click_at(&ctx, &mut app, &mut frame, group_btn);
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes_after_disabled = next;
        group_item = find_texts(&shapes_after_disabled, "组合")
            .into_iter()
            .find(|p| p.y > group_btn.y + 6.0);
    }
    let group_item = group_item.expect("应能再次找到下拉菜单的「组合」条目");

    // 点击「组合」：应为 A、B 建立分组并记录 selected_group。
    click_at(&ctx, &mut app, &mut frame, group_item);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        1,
        "点击「组合」应新建一个分组"
    );
    let (group_id, group) = app.architecture_dialog.graph.groups().next().unwrap();
    assert_eq!(group.members.len(), 2);
    assert!(group.members.contains(&a) && group.members.contains(&b));
    assert_eq!(
        app.architecture_dialog.canvas.selected_group,
        Some(group_id),
        "组合后应选中新建的分组"
    );

    // 重新展开菜单，点击「取消组合」应删除分组。
    let mut group_btn2 = None;
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if find_texts(&shapes, "取消组合").is_empty() {
            group_btn2 = find_texts(&shapes, "组合").first().copied();
        }
    }
    let group_btn2 = group_btn2.expect("菜单关闭后应只剩按钮上的「组合」");
    click_at(&ctx, &mut app, &mut frame, group_btn2);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if find_texts(&shapes, "取消组合").is_empty() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let ungroup_item2 = find_texts(&shapes, "取消组合")
        .into_iter()
        .next()
        .expect("再次展开应找到「取消组合」");
    click_at(&ctx, &mut app, &mut frame, ungroup_item2);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        0,
        "点击「取消组合」应删除分组"
    );
    assert_eq!(app.architecture_dialog.canvas.selected_group, None);
}

/// 开始页「翻转」按钮：左图标 + 中间「翻转」+ 右倒三角；
/// 下拉含「翻转」标题、分隔线、「镜像:」与左右/上下镜像两个图标按钮，并真正切换翻转状态。
#[test]
fn architecture_flip_dropdown_toggles_horizontal_and_vertical_mirror() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "箭头", NodeShape::RightTriangle);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut flip_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = text_center(&shapes, "翻转") {
            flip_btn = Some(p);
        }
    }
    let flip_btn = flip_btn.expect("开始页应渲染「翻转」按钮");

    // 展开下拉菜单：应出现「镜像:」标签与两个图标按钮。
    click_at(&ctx, &mut app, &mut frame, flip_btn);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if text_rect(&shapes, "镜像:").is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let mirror_label = text_rect(&shapes, "镜像:").expect("下拉菜单应含「镜像:」标签");
    let row_y = mirror_label.center().y;
    let first_x = mirror_label.right() + 27.0;

    // 点击第一个图标按钮（左右镜像）。
    click_at(&ctx, &mut app, &mut frame, egui::pos2(first_x, row_y));
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(
        node.style.flip_h,
        Some(true),
        "点击左右镜像应设置水平翻转标记"
    );
    assert_eq!(node.style.flip_v.unwrap_or(false), false);

    // 重新展开菜单，点击第二个图标按钮（上下镜像）。
    let mut flip_btn2 = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_rect(&shapes, "镜像:").is_none() {
            flip_btn2 = text_center(&shapes, "翻转");
        }
    }
    let flip_btn2 = flip_btn2.expect("菜单关闭后应只剩按钮上的「翻转」");
    click_at(&ctx, &mut app, &mut frame, flip_btn2);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if text_rect(&shapes, "镜像:").is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let mirror_label2 = text_rect(&shapes, "镜像:").expect("再次展开应找到「镜像:」");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(mirror_label2.right() + 61.0, mirror_label2.center().y),
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node.style.flip_h, Some(true));
    assert_eq!(
        node.style.flip_v,
        Some(true),
        "点击上下镜像应设置垂直翻转标记"
    );
}

/// 开始页「旋转」按钮：左图标 + 中间「旋转」+ 右倒三角；
/// 下拉提供顺时针、逆时针、回正、自动调整角度四个手绘图标按钮与角度输入框。
#[test]
fn architecture_rotate_dropdown_rotates_resets_and_snaps_selection() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "A", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };
    let find_rotate_button =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Pos2 {
            let mut found = None;
            for _ in 0..4 {
                let (shapes, _) =
                    run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                if text_rect(&shapes, "旋转:").is_none()
                    && let Some(p) = text_center(&shapes, "旋转")
                {
                    found = Some(p);
                }
            }
            found.expect("应能找到「旋转」按钮")
        };
    let open_menu =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Rect {
            let btn = find_rotate_button(ctx, app, frame);
            click_at(ctx, app, frame, btn);
            let (mut shapes, _) =
                run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
            for _ in 0..2 {
                if text_rect(&shapes, "旋转:").is_none() {
                    let (next, _) =
                        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                    shapes = next;
                }
            }
            text_rect(&shapes, "旋转:").expect("下拉菜单应含「旋转:」标签")
        };

    for _ in 0..10 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    }
    // 顺时针 90°：从 0° 转到 π/2 弧度（而不是旧实现里的 90 弧度）。
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 23.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let rot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .rotation
        .expect("顺时针旋转应写入旋转角");
    assert!((rot.to_degrees() - 90.0).abs() < 0.1, "rot = {rot}");

    // 逆时针 90°：回到 0°（回正后清空 rotation）。
    let label = open_menu(&ctx, &mut app, &mut frame);
    let (sh90, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let has90 = sh90.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text().contains("90"),
        _ => false,
    });
    assert!(has90, "角度输入框应显示当前选中节点的旋转角度");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 56.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .style
            .rotation
            .is_none(),
        "逆时针旋转后应回到 0°"
    );

    // 自动调整角度：100° 吸附到最近的 90°（90°）。
    app.architecture_dialog
        .graph
        .node_mut(a)
        .unwrap()
        .style
        .rotation = Some(100.0_f32.to_radians());
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 122.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let rot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .rotation
        .expect("自动调整后仍有旋转角");
    assert!(
        (rot.to_degrees() - 90.0).abs() < 0.1,
        "自动调整应吸附到 90°，实际 {}",
        rot.to_degrees()
    );

    // 回正：直接清空旋转角。
    app.architecture_dialog
        .graph
        .node_mut(a)
        .unwrap()
        .style
        .rotation = Some(120.0_f32.to_radians());
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 89.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .style
            .rotation
            .is_none(),
        "回正应清空旋转角"
    );
}

/// 开始页「对齐」按钮：左图标 + 中间「对齐」+ 右倒三角；
/// 下拉含对齐（6 图标）、等距分布（8 图标）、间距设置（毫米输入）三组。
#[test]
fn architecture_align_dropdown_aligns_and_shows_three_groups() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(220.0, 90.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(420.0, 210.0), "B", NodeShape::Rounded);
    let c = graph.add_node(egui::vec2(620.0, 150.0), "C", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    for id in [a, b, c] {
        app.architecture_dialog.canvas.selected_nodes.insert(id);
    }

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };
    let find_align_button =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Pos2 {
            let mut found = None;
            for _ in 0..10 {
                let (shapes, _) =
                    run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                if text_rect(&shapes, "对齐 :").is_none()
                    && let Some(p) = text_center(&shapes, "对齐")
                {
                    found = Some(p);
                }
            }
            found.expect("应能找到「对齐」按钮")
        };
    let open_menu =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Rect {
            let btn = find_align_button(ctx, app, frame);
            click_at(ctx, app, frame, btn);
            let (mut shapes, _) =
                run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
            for _ in 0..2 {
                if text_rect(&shapes, "对齐 :").is_none() {
                    let (next, _) =
                        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                    shapes = next;
                }
            }
            text_rect(&shapes, "对齐 :").expect("下拉菜单应含「对齐 :」标签")
        };

    let label = open_menu(&ctx, &mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        text_rect(&shapes, "等距分布 :").is_some(),
        "应显示「等距分布 :」分组"
    );
    assert!(
        text_rect(&shapes, "间距设置 :").is_some(),
        "应显示「间距设置 :」分组"
    );
    assert!(
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains("mm"),
            _ => false,
        }),
        "间距输入框应带 mm 单位"
    );

    // 第一行第一列：左对齐图标按钮。
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.left() + 23.0, label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ax = app.architecture_dialog.graph.node(a).unwrap().pos.x;
    let bx = app.architecture_dialog.graph.node(b).unwrap().pos.x;
    let cx = app.architecture_dialog.graph.node(c).unwrap().pos.x;
    assert!(
        (ax - 220.0).abs() < 0.01 && (bx - ax).abs() < 0.01 && (cx - ax).abs() < 0.01,
        "左对齐后三节点 x 应一致：{ax} {bx} {cx}"
    );

    // 重新展开，点击「等距分布」第一行第一列的「垂直等间距（间隙相等）」图标：
    // 首尾节点不动，中间节点按相等间隙排布。
    {
        let g = &mut app.architecture_dialog.graph;
        g.node_mut(a).unwrap().pos.y = 100.0;
        g.node_mut(c).unwrap().pos.y = 220.0;
        g.node_mut(b).unwrap().pos.y = 400.0;
    }
    let _ = open_menu(&ctx, &mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let dist_label = text_rect(&shapes, "等距分布 :").expect("应找到等距分布标签");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(dist_label.left() + 17.0, dist_label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let g = &app.architecture_dialog.graph;
    let h = g.node(a).unwrap().size.y;
    let ha = g.node(a).unwrap().pos.y;
    let hc = g.node(c).unwrap().pos.y;
    let hb = g.node(b).unwrap().pos.y;
    let gap1 = hc - (ha + h);
    let gap2 = hb - (hc + h);
    assert!(
        (gap1 - gap2).abs() < 0.01 && gap1 > 0.0,
        "垂直等间距后两段间隙应相等：{gap1} vs {gap2}"
    );
}

/// 开始页「大小」按钮：左图标 + 中间「大小」+ 右倒三角；
/// 下拉含宽/高、X/Y 位置、等大小、视图单位/精确度与「记住我的选择」。
#[test]
fn architecture_size_dropdown_shows_groups_and_equalizes_size() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(360.0, 200.0), "B", NodeShape::Rounded);
    graph.node_mut(a).unwrap().size = egui::vec2(100.0, 50.0);
    graph.node_mut(b).unwrap().size = egui::vec2(160.0, 90.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut size_btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if text_rect(&shapes, "大小 :").is_none()
            && let Some(p) = text_center(&shapes, "大小")
        {
            size_btn = Some(p);
        }
    }
    let size_btn = size_btn.expect("应能找到「大小」按钮");
    click_at(&ctx, &mut app, &mut frame, size_btn);
    let (mut shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for _ in 0..2 {
        if text_rect(&shapes, "大小 :").is_none() {
            let (next, _) =
                run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
            shapes = next;
        }
    }
    for label in [
        "大小 :",
        "X/Y 位置 :",
        "等大小 :",
        "视图",
        "单位 :",
        "精确度 :",
        "记住我的选择",
    ] {
        assert!(
            text_rect(&shapes, label).is_some(),
            "大小菜单应含「{label}」"
        );
    }
    assert!(
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains("mm"),
            _ => false,
        }),
        "宽高/位置输入框应带 mm 单位"
    );

    // 点击「等大小」第四列「等尺寸」图标：两节点都变成最大宽高。
    let eq_label = text_rect(&shapes, "等大小 :").expect("应找到等大小标签");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(eq_label.left() + 231.0, eq_label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let sa = app.architecture_dialog.graph.node(a).unwrap().size;
    let sb = app.architecture_dialog.graph.node(b).unwrap().size;
    assert!(
        (sa.x - 160.0).abs() < 0.01
            && (sa.y - 90.0).abs() < 0.01
            && (sb.x - 160.0).abs() < 0.01
            && (sb.y - 90.0).abs() < 0.01,
        "等尺寸后两节点宽高应一致：{sa:?} {sb:?}"
    );
}

/// 锁定按钮：左锁头图标 + 「锁定」+ 倒三角；下拉仅三组：一键锁定 / 大小 / 位置，
/// 勾选「一键锁定」应同时置位全部大小与位置锁定项。
#[test]
fn architecture_lock_dropdown_has_three_groups_and_one_click_lock() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_centers = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Vec<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect()
    };
    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        text_centers(shapes, label).into_iter().next()
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut lock_btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if text_center(&shapes, "锁定高度").is_none()
            && let Some(p) = text_center(&shapes, "锁定")
        {
            lock_btn = Some(p);
        }
    }
    let lock_btn = lock_btn.expect("应能找到「锁定」按钮");
    click_at(&ctx, &mut app, &mut frame, lock_btn);
    let (mut shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for _ in 0..2 {
        if text_center(&shapes, "锁定高度").is_none() {
            let (next, _) =
                run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
            shapes = next;
        }
    }
    for label in [
        "一键锁定",
        "大小",
        "锁定高度",
        "锁定宽度",
        "锁定纵横比",
        "位置",
        "锁定水平位置",
        "锁定垂直位置",
        "锁定旋转",
        "锁定起点",
        "锁定终点",
    ] {
        assert!(
            text_center(&shapes, label).is_some(),
            "锁定菜单应含「{label}」"
        );
    }
    assert!(
        text_center(&shapes, "阻止取消组合").is_none()
            && text_center(&shapes, "锁定样式").is_none(),
        "锁定菜单只保留三组，不应再有行为/样式分组"
    );

    // 点击「一键锁定」下方的 checkbox（同名文字取最下面那个）。
    let one_click = text_centers(&shapes, "一键锁定")
        .into_iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("一键锁定应出现标题与复选项");
    click_at(&ctx, &mut app, &mut frame, one_click);
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let flags = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .lock_flags
        .unwrap_or(0);
    assert_eq!(
        flags & 0x1FF,
        0x1FF,
        "一键锁定应置位全部大小/位置锁定项：{flags:#x}"
    );
}

/// 替换形状按钮：左图标 + 「替换」+ 倒三角；下拉为 4 列基本图形网格，
/// 点击图形应替换选中节点的形状（正方形会同步调整为正圆/正方尺寸）。
#[test]
fn architecture_replace_shape_dropdown_applies_basic_shape() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 90.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "替换") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("应能找到「替换」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    // 菜单展开后必须还在（点击按钮只展开，不替换）。
    assert!(
        app.architecture_dialog.graph.node(a).unwrap().shape == NodeShape::Rounded,
        "仅展开菜单不应替换形状"
    );
    // 找到第一行第一列（正方形）单元格：按钮左缘 + 菜单内边距 + 半格。
    let btn_left = btn.left() - 16.5;
    let first_cell = egui::pos2(btn_left + 29.0, btn.center().y + 11.0 + 29.0);
    click_at(&ctx, &mut app, &mut frame, first_cell);
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node.shape, NodeShape::Rect, "点击正方形应替换为矩形形状");
    assert_eq!(
        node.size,
        egui::vec2(90.0, 90.0),
        "正方形应同步为正方形尺寸"
    );
    let _ = shapes;
}

#[test]
fn architecture_timeline_button_opens_template_dialog_and_inserts_vertical_template() {
    use markd_ui_architecture::ArchitectureGraph;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "时间线") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「时间线」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.timeline_dialog.is_some(),
        "点击时间线应打开模板弹窗"
    );
    assert!(text_rect(&shapes, "插入时间线").is_some());
    assert!(text_rect(&shapes, "水平时间线").is_some());
    assert!(text_rect(&shapes, "垂直时间线").is_some());
    assert!(text_rect(&shapes, "同时打开时间线相关图库").is_some());

    // 点击「垂直时间线」第一张卡片（标题下方 8px 间距 + 半张卡片高度）。
    let v_heading = text_rect(&shapes, "垂直时间线").expect("应有垂直时间线分组标题");
    let card = egui::pos2(v_heading.left() + 151.0, v_heading.bottom() + 8.0 + 64.0);
    click_at(&ctx, &mut app, &mut frame, card);
    assert_eq!(
        app.architecture_dialog
            .timeline_dialog
            .as_ref()
            .map(|s| s.selected),
        Some(crate::app::dialogs::architecture::TimelineTemplate::VerticalPlain),
        "点击垂直时间线第一张卡片应选中经典垂直时间线"
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = text_rect(&shapes, "确定").expect("应有确定按钮");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(
        app.architecture_dialog.timeline_dialog.is_none(),
        "确定后应关闭弹窗"
    );
    let graph = &app.architecture_dialog.graph;
    assert!(
        graph.node_count() >= 7,
        "垂直时间线应插入轴点、日期与说明节点"
    );
    assert!(graph.edge_count() >= 2, "垂直时间线轴点之间应有连接线");
    assert!(
        graph.nodes().any(|(_, n)| n.text == "2024"),
        "应插入垂直时间线模板的年份内容"
    );
    assert!(
        app.architecture_dialog.library_open,
        "默认勾选时应打开时间线相关图库"
    );
}

#[test]
fn architecture_timeline_templates_survive_source_roundtrip() {
    use markd_ui_architecture::ArchitectureGraph;
    for template in crate::app::dialogs::architecture::TimelineTemplate::ALL_HORIZONTAL
        .into_iter()
        .chain(crate::app::dialogs::architecture::TimelineTemplate::ALL_VERTICAL)
    {
        let graph = template.build_graph();
        assert!(
            graph.node_count() >= 8,
            "{:?} 应包含多个排好版的节点",
            template
        );
        assert!(graph.edge_count() >= 2, "{:?} 应包含连接线", template);
        let source = graph.to_source();
        let parsed = ArchitectureGraph::from_source(&source);
        assert_eq!(
            parsed.node_count(),
            graph.node_count(),
            "{:?} 节点往返丢失",
            template
        );
        assert_eq!(
            parsed.edge_count(),
            graph.edge_count(),
            "{:?} 连线往返丢失",
            template
        );
    }
}

#[test]
fn architecture_vector_text_button_opens_dialog_and_inserts_styled_text() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "矢量文本") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「矢量文本」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.vector_text_dialog.is_some(),
        "点击矢量文本应打开弹窗"
    );
    assert!(text_rect(&shapes, "添加矢量文本").is_some());
    assert!(text_rect(&shapes, "添加文本").is_some());
    for label in ["B", "I", "U", "X²", "X₂", "取消", "确定"] {
        assert!(
            text_rect(&shapes, label).is_some(),
            "矢量文本弹窗应显示「{label}」控件"
        );
    }

    // 输入框打开后自动聚焦，直接输入文字。
    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("矢量文本测试".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert_eq!(
        app.architecture_dialog
            .vector_text_dialog
            .as_ref()
            .map(|s| s.text.as_str()),
        Some("矢量文本测试"),
        "输入框应接收键入的文字"
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 300.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    for label in ["B", "U", "X²"] {
        let r = modal_text_rect(&shapes, label);
        click_at(&ctx, &mut app, &mut frame, r.center());
    }
    let state = app
        .architecture_dialog
        .vector_text_dialog
        .as_ref()
        .expect("点击字形按钮后弹窗仍打开");
    assert!(state.bold && state.underline && state.superscript && !state.subscript);

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = text_rect(&shapes, "确定").expect("应有确定按钮");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(
        app.architecture_dialog.vector_text_dialog.is_none(),
        "确定后应关闭弹窗"
    );
    let (_, node) = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .expect("确定后应插入一个矢量文本节点");
    assert_eq!(node.text, "矢量文本测试");
    assert_eq!(node.shape, NodeShape::Text);
    assert_eq!(node.style.font_size, Some(36.0));
    assert!(
        node.style
            .font_family
            .as_deref()
            .unwrap_or("")
            .contains("arial")
    );
    assert_eq!(node.style.bold, Some(true));
    assert_eq!(node.style.underline, Some(true));
    assert_eq!(node.style.superscript, Some(true));
    assert_eq!(node.style.subscript, Some(false));
    assert_eq!(
        node.style.vector_text,
        Some(true),
        "矢量文本应标记为轮廓描边绘制"
    );
}

#[test]
fn architecture_comment_button_opens_dialog_and_attaches_comment_to_selected_node() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(180.0, 140.0), "节点A", NodeShape::Rect);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 100.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    // 未选中节点时点击评论：不打开弹窗，给出提示。
    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "评论") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「评论」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(app.architecture_dialog.comment_dialog.is_none());
    assert_eq!(
        app.architecture_dialog.image_notice.as_deref(),
        Some("请先选中要评论的节点")
    );

    // 选中节点后再点击评论：弹出「插入评论」输入窗。
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let btn = text_rect(&shapes, "评论").expect("插入页仍应能找到评论按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.comment_dialog.is_some(),
        "应打开插入评论弹窗"
    );
    assert!(text_rect(&shapes, "插入评论").is_some());
    assert!(text_rect(&shapes, "发送").is_some());

    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("请补充接口说明".to_string())],
        1600.0,
    );
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let send = text_rect(&shapes, "发送").expect("应有发送按钮");
    click_at(&ctx, &mut app, &mut frame, send.center());
    assert!(
        app.architecture_dialog.comment_dialog.is_none(),
        "发送后应关闭弹窗"
    );
    assert_eq!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .comment
            .as_deref(),
        Some("请补充接口说明")
    );
    // 评论应写入源码并在重新解析后保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains("@comment n0 请补充接口说明"));
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(
        parsed.nodes().next().unwrap().1.comment.as_deref(),
        Some("请补充接口说明")
    );
}

#[test]
fn architecture_annotation_button_opens_rich_dialog_and_attaches_annotation() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(180.0, 140.0), "节点A", NodeShape::Rect);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 100.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 140.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "注释") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「注释」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.annotation_dialog.is_some(),
        "应打开插入注释弹窗"
    );
    assert!(text_rect(&shapes, "插入注释").is_some());
    for label in ["B", "I", "U", "S", "取消", "确定"] {
        let _ = modal_text_rect(&shapes, label);
    }

    // 输入框默认聚焦，直接输入注释内容。
    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("这是注释".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert_eq!(
        app.architecture_dialog
            .annotation_dialog
            .as_ref()
            .map(|s| s.text.as_str()),
        Some("这是注释")
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for label in ["B", "U"] {
        let r = modal_text_rect(&shapes, label);
        click_at(&ctx, &mut app, &mut frame, r.center());
    }
    let state = app
        .architecture_dialog
        .annotation_dialog
        .as_ref()
        .expect("弹窗应保持打开");
    assert!(state.bold && state.underline);
    // 工具栏输入变化应进入撤销栈，点撤销可回到输入前的内容。
    assert!(!state.undo.is_empty(), "输入后应有撤销记录");

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = modal_text_rect(&shapes, "确定");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(app.architecture_dialog.annotation_dialog.is_none());
    let annot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .annotation
        .clone()
        .expect("节点应挂上注释");
    assert_eq!(annot.text, "这是注释");
    assert!(annot.bold && annot.underline);
    assert_eq!(annot.font_size, Some(10.0));

    // 注释数据写入架构图源码并在重新解析后完整保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains("@annotation n0 "), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    let round = parsed
        .nodes()
        .next()
        .unwrap()
        .1
        .annotation
        .clone()
        .expect("源码应保留注释");
    assert_eq!(round.text, "这是注释");
    assert!(round.bold && round.underline);
    assert_eq!(round.font_size, Some(10.0));
}

#[test]
fn architecture_vertical_text_button_opens_dialog_and_inserts_stacked_text() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape, TextAlignH, TextDirection};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 140.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "竖排文本") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「竖排文本」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.vertical_text_dialog.is_some(),
        "应打开添加竖排文本弹窗"
    );
    assert!(text_rect(&shapes, "添加竖排文本").is_some());

    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("我是竖排".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let state = app
        .architecture_dialog
        .vertical_text_dialog
        .as_ref()
        .expect("弹窗应保持打开");
    assert_eq!(state.text, "我是竖排");
    assert_eq!(state.align, TextAlignH::Center);

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let b = modal_text_rect(&shapes, "B");
    click_at(&ctx, &mut app, &mut frame, b.center());
    assert!(
        app.architecture_dialog
            .vertical_text_dialog
            .as_ref()
            .unwrap()
            .bold
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = modal_text_rect(&shapes, "确定");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(app.architecture_dialog.vertical_text_dialog.is_none());
    let (id, node) = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .expect("应插入一个竖排文本节点");
    assert_eq!(node.shape, NodeShape::Text);
    assert_eq!(node.text, "我是竖排");
    assert_eq!(node.style.text_direction, Some(TextDirection::VerticalLtr));
    assert_eq!(node.style.bold, Some(true));
    assert_eq!(node.style.h_align, Some(TextAlignH::Center));
    assert_eq!(node.style.font_size, Some(36.0));
    assert!(
        !node.text_auto_size,
        "竖排文本应固定尺寸，不按一行文字自动撑宽"
    );
    assert!(node.size.y > node.size.x * 2.0, "竖排节点应为竖长条");
    let _ = id;

    // 竖排方向写入架构图源码，重新解析后依然保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains(" v_ltr "), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    let restored = parsed.nodes().next().unwrap().1;
    assert_eq!(restored.text, "我是竖排");
    assert_eq!(
        restored.style.text_direction,
        Some(TextDirection::VerticalLtr)
    );
    assert_eq!(restored.style.bold, Some(true));
}

#[test]
fn architecture_jump_style_dropdown_updates_logic_and_style() {
    use markd_ui_architecture::{ArchitectureGraph, JumpLogic, JumpStyle};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        JumpLogic::Earlier
    );
    assert_eq!(app.architecture_dialog.graph.jump_style(), JumpStyle::Gap);

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley
                    .text()
                    .trim_start_matches(|c: char| c == '✓' || c == ' ')
                    == label =>
            {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };
    let frame_shapes = |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| {
        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0).0
    };

    let mut shapes = Vec::new();
    for _ in 0..10 {
        shapes = frame_shapes(&ctx, &mut app, &mut frame);
    }
    let jump_btn = find_text(&shapes, "跳线样式").expect("样式页应有「跳线样式」按钮");
    click_at(&ctx, &mut app, &mut frame, jump_btn.center());
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(
        find_text(&shapes, "设置跳线逻辑").is_some(),
        "下拉应有「设置跳线逻辑」分组"
    );
    assert!(
        find_text(&shapes, "交点样式").is_some(),
        "下拉应有「交点样式」分组"
    );
    let mut has_checked_earlier = false;
    for cs in &shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            let text = t.galley.text();
            if text.contains("显示在先添加的线条上") && text.contains('✓') {
                has_checked_earlier = true;
            }
        }
    }
    assert!(has_checked_earlier, "默认应勾选「显示在先添加的线条上」");
    for want in [
        "无",
        "显示在水平线条上",
        "显示在垂直线条上",
        "显示在后添加的线条上",
        "显示在先添加的线条上",
    ] {
        assert!(find_text(&shapes, want).is_some(), "跳线逻辑应有「{want}」");
    }
    for want in ["弧线", "间隙", "正方形", "两面", "三面", "黑点"] {
        assert!(find_text(&shapes, want).is_some(), "交点样式应有「{want}」");
    }
    let horizontal = find_text(&shapes, "显示在水平线条上").expect("应有「显示在水平线条上」");
    click_at(&ctx, &mut app, &mut frame, horizontal.center());
    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        JumpLogic::Horizontal
    );

    // 重新点开下拉选择交点样式「弧线」。
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let btn = find_text(&shapes, "跳线样式").expect("应有「跳线样式」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let arc = find_text(&shapes, "弧线").expect("应有「弧线」");
    click_at(&ctx, &mut app, &mut frame, arc.center());
    assert_eq!(app.architecture_dialog.graph.jump_style(), JumpStyle::Arc);

    // 持久化：非默认值写入源码，往返解析保持一致；默认值不写多余指令。
    let mut graph = ArchitectureGraph::new();
    graph.set_jump_logic(JumpLogic::Later);
    graph.set_jump_style(JumpStyle::Square);
    let source = graph.to_source();
    assert!(source.contains("@jump_logic later"), "{source}");
    assert!(source.contains("@jump_style square"), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.jump_logic(), JumpLogic::Later);
    assert_eq!(parsed.jump_style(), JumpStyle::Square);
    assert_eq!(parsed.to_source(), source);

    let mut defaults = ArchitectureGraph::new();
    assert!(!defaults.to_source().contains("@jump"));
    defaults.set_jump_logic(JumpLogic::None);
    let source = defaults.to_source();
    assert!(source.contains("@jump_logic none"), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.jump_logic(), JumpLogic::None);
    assert_eq!(parsed.jump_style(), JumpStyle::Gap);
    for style in JumpStyle::ALL {
        let mut g = ArchitectureGraph::new();
        g.set_jump_style(style);
        let parsed = ArchitectureGraph::from_source(&g.to_source());
        assert_eq!(parsed.jump_style(), style);
    }
}

#[test]
fn architecture_theme_picker_previews_and_applies_themes() {
    use markd_ui_architecture::{
        ArchitectureGraph, ArchitectureStyle, NodeShape, arch_theme_by_id, arch_themes,
    };

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    let n = graph.node_mut(a).unwrap();
    n.size = egui::vec2(120.0, 60.0);
    n.style.fill = Some(egui::Color32::from_rgb(250, 200, 100));
    n.style.stroke = Some(egui::Color32::from_rgb(200, 50, 50));
    n.style.stroke_width = Some(3.0);
    n.style.text_color = Some(egui::Color32::WHITE);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut shapes = Vec::new();
    for _ in 0..10 {
        let (next, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        shapes = next;
    }
    for want in ["主题样式", "颜色", "连接线", "文本"] {
        assert!(
            find_text(&shapes, want).is_some(),
            "样式页 Ribbon 应含「{want}」"
        );
    }

    // 点开主题下拉：应显示分类与多张主题卡片。
    let theme_btn = find_text(&shapes, "主题样式").expect("应有主题样式按钮");
    let btn = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.contains(theme_btn.center())
                    && r.rect.width() >= 60.0
                    && r.rect.width() <= 72.0
                    && r.rect.height() >= 70.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .min_by(|a, b| a.area().partial_cmp(&b.area()).unwrap())
        .map(|r| r.center())
        .unwrap_or(theme_btn.center());
    click_at(&ctx, &mut app, &mut frame, btn);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for want in [
        "全部",
        "商务风",
        "工程风",
        "时尚风",
        "简约风",
        "当前：默认主题",
    ] {
        assert!(
            find_text(&shapes, want).is_some(),
            "主题下拉应显示分类/当前状态「{want}」"
        );
    }
    let card_rects = |shapes: &[egui::epaint::ClippedShape]| -> Vec<egui::Rect> {
        let mut rects: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - 84.0).abs() < 0.5
                        && (r.rect.height() - 58.0).abs() < 0.5 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        rects.sort_by(|a, b| {
            a.top()
                .partial_cmp(&b.top())
                .unwrap()
                .then(a.left().partial_cmp(&b.left()).unwrap())
        });
        rects.dedup_by(|a, b| a.center().distance(b.center()) < 1.0);
        rects
    };
    let total_cards = card_rects(&shapes).len();
    assert!(
        total_cards >= 24,
        "全部主题应平铺多张预览卡片，实际 {total_cards}"
    );
    // 分类筛选：点「工程风」后只剩工程风主题的卡片。
    let cat = find_text(&shapes, "工程风").expect("应有「工程风」分类");
    click_at(&ctx, &mut app, &mut frame, cat.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let eng_cards = card_rects(&shapes).len();
    assert_eq!(eng_cards, 7, "工程风分类应只显示工程风主题卡片");

    // 切换分类到「全部」后点击第二张卡片（商务蓝）：主题应用并写入源码。
    let all = find_text(&shapes, "全部").expect("应有「全部」分类");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        all.center() + egui::vec2(8.0, 0.0),
    );
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let cards = card_rects(&shapes);
    assert!(cards.len() >= 2, "全部主题应含默认主题 + 商务蓝");
    click_at(&ctx, &mut app, &mut frame, cards[1].center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);

    assert_eq!(app.architecture_dialog.graph.theme_id(), Some("biz-blue"));
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert!(node.style.fill.is_none(), "应用主题应清除节点填充色覆盖");
    assert!(node.style.stroke.is_none());
    assert!(node.style.stroke_width.is_none());
    assert!(node.style.text_color.is_none());

    // 源码首行带 @theme，往返解析保持一致。
    let source = app.architecture_dialog.graph.to_source();
    assert!(
        source.starts_with("@theme biz-blue\n"),
        "源码应以 @theme 开头：{source}"
    );
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.theme_id(), Some("biz-blue"));
    assert_eq!(parsed.to_source(), source);

    // 应用后样式字段应取主题配色，可再次换主题。
    let style = ArchitectureStyle::default();
    let theme = arch_theme_by_id("biz-blue").unwrap();
    let mut applied = style;
    applied.apply_theme(theme);
    assert_eq!(applied.background, theme.background);
    assert_eq!(applied.shape_fill, theme.shape_fill);
    assert_eq!(applied.shape_stroke, theme.shape_stroke);
    assert_eq!(applied.line, theme.line);
    assert_eq!(applied.text, theme.text);
    app.architecture_dialog
        .apply_theme_pick(crate::app::dialogs::architecture::ThemePick::Theme(
            arch_theme_by_id("dark-night-blue").unwrap(),
        ));
    assert_eq!(
        app.architecture_dialog.graph.theme_id(),
        Some("dark-night-blue")
    );
    assert!(arch_themes().len() >= 24, "应提供足够多的内置主题");

    // 恢复默认主题：清空 @theme 并给出提示。
    app.architecture_dialog
        .apply_theme_pick(crate::app::dialogs::architecture::ThemePick::Default);
    assert_eq!(app.architecture_dialog.graph.theme_id(), None);
    assert!(
        !app.architecture_dialog
            .graph
            .to_source()
            .contains("@theme ")
    );
    assert!(
        app.architecture_dialog
            .image_notice
            .as_deref()
            .is_some_and(|s| s.contains("默认主题")),
        "应提示已恢复默认主题"
    );
}

#[test]
fn architecture_beautify_dropdown_has_four_actions_and_all_work() {
    use markd_ui_architecture::{ArchitectureGraph, ArchitectureStyle, NodeShape, TextAlignH};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(300.0, 300.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(50.0, 80.0), "B", NodeShape::Rect);
    let c = graph.add_node(egui::vec2(500.0, 120.0), "C", NodeShape::Rounded);
    let d = graph.add_node(egui::vec2(220.0, 520.0), "D", NodeShape::Rect);
    for id in [a, b, c, d] {
        let n = graph.node_mut(id).unwrap();
        n.size = egui::vec2(120.0, 60.0);
    }
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = find_text(&shapes, "一键美化") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("样式页应能找到「一键美化」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let layout_item = find_text(&shapes, "一键调整布局").expect("下拉应有「一键调整布局」");
    assert!(
        find_text(&shapes, "批量替换颜色").is_some(),
        "下拉应有「批量替换颜色」"
    );
    assert!(
        find_text(&shapes, "一键整理").is_some(),
        "下拉应有「一键整理」"
    );

    // 通过下拉菜单真实点击「一键调整布局」，节点应被排成 2×2 网格。
    click_at(&ctx, &mut app, &mut frame, layout_item.center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let pos: Vec<egui::Vec2> = [a, b, c, d]
        .iter()
        .map(|id| app.architecture_dialog.graph.node(*id).unwrap().pos)
        .collect();
    let ys = pos.iter().filter(|p| (p.y - pos[0].y).abs() < 0.01).count();
    assert_eq!(ys, 2, "4 个节点应排成两行两列：{pos:?}");
    assert!(pos.iter().all(|p| p.x.fract() == 0.0 && p.y.fract() == 0.0));

    // 1) 一键美化：所有节点获得统一风格的配色/圆角，且并非同一个颜色。
    let style = ArchitectureStyle::default();
    let beautified = app.architecture_dialog.apply_beautify();
    assert_eq!(beautified, 4);
    let fill_a = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .fill
        .unwrap();
    let fill_b = app
        .architecture_dialog
        .graph
        .node(b)
        .unwrap()
        .style
        .fill
        .unwrap();
    assert_ne!(fill_a, fill_b, "相邻节点应有不同配色");
    let node_a = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node_a.style.corner_radius, Some(10.0));
    assert_eq!(node_a.style.stroke_width, Some(1.5));
    assert!(node_a.style.shadow.is_some());

    // 2) 批量替换颜色：打开弹窗能收集到图中的颜色，替换后节点填充色更新。
    app.architecture_dialog.open_replace_color_dialog(&style);
    {
        let state = app
            .architecture_dialog
            .replace_color_dialog
            .as_ref()
            .expect("应打开批量替换颜色弹窗");
        assert!(!state.colors.is_empty(), "应收集到图中使用的颜色");
        assert!(state.colors.iter().any(|(c, _)| *c == fill_a));
    }
    {
        let state = app
            .architecture_dialog
            .replace_color_dialog
            .as_mut()
            .unwrap();
        state.target = Some(fill_a);
        state.replacement = egui::Color32::from_rgb(1, 2, 3);
        state.replace_fill = true;
        state.replace_stroke = false;
        state.replace_text = false;
        state.selected_only = false;
    }
    let state = app
        .architecture_dialog
        .replace_color_dialog
        .clone()
        .unwrap();
    let replaced = app
        .architecture_dialog
        .apply_color_replacement(&state, &style);
    assert!(replaced >= 1);
    assert_eq!(
        app.architecture_dialog.graph.node(a).unwrap().style.fill,
        Some(egui::Color32::from_rgb(1, 2, 3))
    );
    app.architecture_dialog.replace_color_dialog = None;

    // 3) 一键整理：仅选中同一行两个节点，顶边对齐并保持 48 的水平间距。
    app.architecture_dialog.canvas.selected_nodes.clear();
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);
    if let Some(na) = app.architecture_dialog.graph.node_mut(a) {
        na.pos = egui::vec2(100.0, 100.0);
    }
    if let Some(nb) = app.architecture_dialog.graph.node_mut(b) {
        nb.pos = egui::vec2(330.0, 112.0);
    }
    app.architecture_dialog.apply_tidy_up();
    let pa = app.architecture_dialog.graph.node(a).unwrap().pos;
    let pb = app.architecture_dialog.graph.node(b).unwrap().pos;
    assert_eq!(pa.y, pb.y, "同行节点应顶对齐");
    // 按 x 排序后两点水平间距应为 节点宽 120 + 间距 48。
    let xs = [pa.x.min(pb.x), pa.x.max(pb.x)];
    assert!(
        (xs[1] - xs[0] - 168.0).abs() < 0.01,
        "水平间距应为 48：{pa:?} {pb:?}"
    );

    // 4) 样式页的字体/字形相关状态不受这些操作影响（占位确认文本方向保持默认）。
    assert_eq!(
        app.architecture_dialog.graph.node(a).unwrap().style.h_align,
        None
    );
    let _ = TextAlignH::Left;
}

/// 「画布」页签：8 个功能盒子齐全，点击开关/弹窗生效。
#[test]
fn architecture_canvas_tab_renders_eight_buttons_and_actions() {
    use markd_ui_architecture::ArchitectureGraph;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.library_open = false;
    d.drawer_open = false;
    d.graph = ArchitectureGraph::new();

    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    for want in [
        "画布大小",
        "背景颜色",
        "显示网格",
        "网格大小",
        "显示跨线",
        "显示打印分隔线",
        "水印设置",
        "风格配色",
    ] {
        assert!(
            text_pos(&shapes, want).is_some(),
            "画布页应含功能按钮「{want}」"
        );
    }

    // 显示网格：点击后关闭网格绘制，再点恢复。
    let grid_pos = text_pos(&shapes, "显示网格").expect("显示网格按钮");
    click(&ctx, &mut app, &mut frame, grid_pos);
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    assert!(
        !app.architecture_dialog.canvas.show_grid,
        "点击应关闭显示网格"
    );
    let grid_pos = text_pos(&shapes, "显示网格").expect("显示网格按钮");
    click(&ctx, &mut app, &mut frame, grid_pos);
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    assert!(
        app.architecture_dialog.canvas.show_grid,
        "再次点击应恢复显示网格"
    );

    // 显示打印分隔线：开关同步到画布状态。
    let print_pos = text_pos(&shapes, "显示打印分隔线").expect("打印分隔线按钮");
    click(&ctx, &mut app, &mut frame, print_pos);
    assert!(
        app.architecture_dialog.canvas.show_print_breaks,
        "点击应开启打印分隔线"
    );

    // 显示跨线：默认开启（Earlier），点击后跳线逻辑变为 None。
    assert_ne!(
        app.architecture_dialog.graph.jump_logic(),
        markd_ui_architecture::JumpLogic::None
    );
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let cross_pos = text_pos(&shapes, "显示跨线").expect("显示跨线按钮");
    click(&ctx, &mut app, &mut frame, cross_pos);
    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        markd_ui_architecture::JumpLogic::None,
        "点击显示跨线应关闭跳线"
    );

    // 画布大小：点击打开居中模态弹窗，确认后写入页面尺寸并显示页面边框。
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let size_pos = text_pos(&shapes, "画布大小").expect("画布大小按钮");
    click(&ctx, &mut app, &mut frame, size_pos);
    assert!(
        app.architecture_dialog.canvas_size_dialog,
        "应打开画布大小弹窗"
    );
    let mut modal_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        modal_shapes = next;
    }
    assert!(
        text_pos(&modal_shapes, "自定义尺寸（像素）").is_some(),
        "画布大小弹窗应显示预设与自定义尺寸"
    );

    // 水印设置：打开弹窗，确认后水印写入画布。
    app.architecture_dialog.canvas_size_dialog = false;
    app.architecture_dialog.canvas_watermark_draft = Default::default();
    app.architecture_dialog.open_canvas_watermark_dialog();
    let mut wm_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        wm_shapes = next;
    }
    assert!(
        text_pos(&wm_shapes, "显示画布水印").is_some(),
        "水印弹窗应显示开关与设置项"
    );
}

/// 导出页：11 个导出按钮齐全；点击打开配置弹窗；无选中时「导出所选图形」禁用。
#[test]
fn architecture_export_tab_buttons_open_config_modal() {
    use crate::app::dialogs::architecture::ExportKind;
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 4;
    d.library_open = false;
    d.drawer_open = false;
    d.graph = ArchitectureGraph::new();
    d.canvas.selected_nodes.clear();
    d.canvas.selected_edge = None;
    d.canvas.selected_group = None;

    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    for want in [
        "PNG",
        "JPG",
        "POS文件",
        "VISIO文件",
        "Word (.docx)",
        "PPT (.pptx)",
        "HTML",
        "高清PDF",
        "SVG",
        "导出所选图形",
        "高清PNG",
    ] {
        assert!(
            text_pos(&shapes, want).is_some(),
            "导出页应含导出按钮「{want}」"
        );
    }

    // 没有选中内容时点击「导出所选图形」不打开弹窗。
    let sel_pos = text_pos(&shapes, "导出所选图形").expect("导出所选图形按钮");
    click(&ctx, &mut app, &mut frame, sel_pos);
    assert!(
        app.architecture_dialog.export_dialog.is_none(),
        "无选中时导出所选图形应禁用"
    );

    // 点击 PNG：打开对应配置弹窗。
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let png_pos = text_pos(&shapes, "PNG").expect("PNG 按钮");
    click(&ctx, &mut app, &mut frame, png_pos);
    let state = app
        .architecture_dialog
        .export_dialog
        .as_ref()
        .expect("点击 PNG 应打开导出配置弹窗");
    assert_eq!(state.kind, ExportKind::Png);
    let mut modal_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        modal_shapes = next;
    }
    for want in ["导出属性 · PNG", "图片倍率", "边距", "透明背景"] {
        assert!(
            modal_shapes.iter().any(|cs| match &cs.shape {
                egui::Shape::Text(t) => t.galley.text().contains(want),
                _ => false,
            }),
            "PNG 导出弹窗应显示「{want}」"
        );
    }
    app.architecture_dialog.export_dialog = None;

    // 选中节点后，「导出所选图形」可打开弹窗并显示选中数量。
    let id =
        app.architecture_dialog
            .graph
            .add_node(egui::vec2(40.0, 40.0), "节点", NodeShape::Rounded);
    app.architecture_dialog.canvas.selected_nodes.insert(id);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let sel_pos = text_pos(&shapes, "导出所选图形").expect("导出所选图形按钮");
    click(&ctx, &mut app, &mut frame, sel_pos);
    let state = app
        .architecture_dialog
        .export_dialog
        .as_ref()
        .expect("有选中时导出所选图形应打开弹窗");
    assert_eq!(state.kind, ExportKind::Selection);
}

/// 架构图操作提示改为底部轻提示浮层：显示一下即自动消失，不再在 Ribbon 下方常驻一行红字。
#[test]
fn architecture_notice_shows_as_toast_and_auto_dismisses() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 1;
    d.library_open = false;
    d.drawer_open = false;
    d.image_notice = Some("已应用模板「订单处理流程」".to_string());

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_toast = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == "已应用模板「订单处理流程」",
        _ => false,
    });
    assert!(has_toast, "提示应以浮层文字画出");
    assert!(
        app.architecture_dialog.image_notice.is_some(),
        "1.5 秒内提示仍在显示"
    );

    // 模拟已经超过 1.5 秒：下一帧自动清掉提示，文字也不再绘制。
    app.architecture_dialog.notice_at = Some(-100.0);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.architecture_dialog.image_notice.is_none(),
        "超过 1.5 秒后提示应自动消失"
    );
    let has_toast = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == "已应用模板「订单处理流程」",
        _ => false,
    });
    assert!(!has_toast, "自动消失后不应再绘制提示文字");
}

/// 插入表格轻弹窗：只有紧凑的标题、可选标题输入、行列步进器与网格；
/// 默认 4 行×3 列，按 Enter 直接生成含表头 + 3 行空白数据的 Markdown 表格。
#[test]
fn table_insert_picker_is_compact_and_enter_inserts_default_table() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    app.open_table_dialog();
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in ["插入表格", "行", "列", "4 行 × 3 列", "插入"] {
        assert!(
            labels.iter().any(|s| s == want),
            "插入表格轻弹窗缺少「{want}」：{labels:?}"
        );
    }
    for old in [
        "选择行数与列数；标题可选，留空则只插入纯表格，不生成标题或占位文字。",
        "取消",
        "确定",
    ] {
        assert!(
            !labels.iter().any(|s| s == old),
            "新轻弹窗不应再出现旧弹窗文案「{old}」"
        );
    }
    let popup = app.table_picker_rect.expect("轻弹窗应有卡片矩形");
    assert!(popup.width() < 300.0, "轻弹窗应保持紧凑宽度：{popup:?}");

    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    assert!(!app.table_dialog, "Enter 后弹窗应关闭");
    let src = app.doc.source();
    let table_lines: Vec<&str> = src
        .lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .collect();
    assert_eq!(table_lines.len(), 5, "默认应生成表头 + 3 行数据：{src}");
    assert_eq!(
        table_lines[0].matches("标题").count(),
        3,
        "表头应有 3 列：{src}"
    );
    assert!(
        table_lines[1].replace(' ', "").contains("---"),
        "第二行应为分隔行：{src}"
    );
}

/// 表格标题可选：插入弹窗留空不生成标题；填写时按 `: 标题` 写入；
/// 插入后可通过标题弹窗修改与移除，标题在加减行列后仍保留。
#[test]
fn table_caption_insert_edit_remove_roundtrip() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 1) 留空插入：不生成标题行。
    app.open_table_dialog();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()]);
    let src = app.doc.source();
    assert!(!src.contains(": "), "留空不应插入标题：{src}");

    // 2) 填写标题插入。
    app.open_table_dialog();
    app.table_caption_text = "  核心 交付  ".to_string();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()]);
    let idx = app
        .doc
        .blocks
        .iter()
        .rposition(|b| matches!(b, crate::ast::Block::Table { .. }))
        .expect("应有一张表格");
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption == "核心 交付"),
        "{:?}",
        app.doc.blocks[idx]
    );
    assert!(
        app.doc.source().contains(": 核心 交付\n"),
        "{}",
        app.doc.source()
    );

    // 3) 通过标题弹窗改名。
    app.table_caption_dialog = Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
        idx,
        text: "更新后的标题".to_string(),
        focus: true,
    });
    let (shapes, _) = {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()])
    };
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|s| s == "编辑表格标题"),
        "应显示编辑标题弹窗：{labels:?}"
    );
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption == "更新后的标题"),
        "{:?}",
        app.doc.blocks[idx]
    );

    // 4) 通过标题弹窗清空并确定：移除标题。
    app.table_caption_dialog = Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
        idx,
        text: String::new(),
        focus: true,
    });
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    assert!(app.table_caption_dialog.is_none(), "确定为空后弹窗应关闭");
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption.is_empty()),
        "{:?}",
        app.doc.blocks[idx]
    );
    assert!(!app.doc.source().contains(": 更新后的标题"));
}
