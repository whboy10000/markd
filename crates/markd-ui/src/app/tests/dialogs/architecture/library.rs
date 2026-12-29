//! 架构图弹窗测试：图形库与属性面板。
use super::super::super::harness::*;
use super::super::super::*;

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
