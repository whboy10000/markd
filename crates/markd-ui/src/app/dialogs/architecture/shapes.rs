use super::*;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeIcon {
    Text,
    Note,
    Rounded,
    Ellipse,
    Rect,
    Square,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Cloud,
    Cylinder,
    Database,
    Plus,
    Braces,
    Code,
    Pyramid1,
    Pyramid2,
    Pyramid3,
    Pyramid4,
    Pyramid5,
    Pyramid6,
    Pyramid7,
    Pyramid8,
    Pyramid9,
    /// 参数化基本图形形状：侧栏与画布共用 markd-ui-architecture 的绘制函数。
    Glyph(markd_ui_architecture::ShapeGlyph),
    /// BPMN 图集图标（图标名在 ShapePreset.bpmn 里，侧栏走图集绘制）。
    BpmnAtlas,
    /// 数据可视化图表（图标名在 ShapePreset.dataviz 里，侧栏走多色 SVG 绘制）。
    DatavizAtlas,
}

#[derive(Clone, Copy)]
pub(crate) struct ShapePreset {
    pub(crate) label: &'static str,
    pub(crate) text: &'static str,
    pub(crate) icon: ShapeIcon,
    pub(crate) glyph: Option<markd_ui_architecture::ShapeGlyph>,
    /// BPMN 图集图标名；Some 时侧栏画图集图标、插入走 add_bpmn_preset_*。
    pub(crate) bpmn: Option<&'static str>,
    /// 数据可视化图表名；Some 时侧栏画多色 SVG、插入走 add_dataviz_preset_*。
    pub(crate) dataviz: Option<&'static str>,
    pub(crate) shape: markd_ui_architecture::NodeShape,
    pub(crate) size: egui::Vec2,
    pub(crate) fill: egui::Color32,
    pub(crate) stroke: egui::Color32,
    pub(crate) radius: f32,
}

pub(crate) struct ShapeCategory {
    pub(crate) name: &'static str,
    pub(crate) items: Vec<ShapePreset>,
}

pub(crate) fn mix_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

pub(crate) fn preset(
    style: &markd_ui_architecture::ArchitectureStyle,
    label: &'static str,
    text: &'static str,
    icon: ShapeIcon,
    shape: markd_ui_architecture::NodeShape,
    accent: egui::Color32,
    size: egui::Vec2,
) -> ShapePreset {
    let base_fill = style.fill(shape);
    let base_stroke = style.stroke(shape);
    let glyph = match icon {
        ShapeIcon::Glyph(g) => Some(g),
        _ => None,
    };
    ShapePreset {
        label,
        text,
        icon,
        glyph,
        bpmn: None,
        dataviz: None,
        shape,
        size,
        fill: mix_color(base_fill, accent, 0.42),
        stroke: mix_color(base_stroke, accent, 0.72),
        radius: if shape == markd_ui_architecture::NodeShape::Rect {
            2.0
        } else {
            style.corner_radius
        },
    }
}

/// BPMN 图集图标预设：图标来自编译期图集，侧栏与画布共用同一份纹理。
pub(crate) fn bpmn_preset(
    style: &markd_ui_architecture::ArchitectureStyle,
    name: &'static str,
    label: &'static str,
    accent: egui::Color32,
) -> ShapePreset {
    let shape = markd_ui_architecture::NodeShape::Rounded;
    let base_fill = style.fill(shape);
    let base_stroke = style.stroke(shape);
    ShapePreset {
        label,
        text: label,
        icon: ShapeIcon::BpmnAtlas,
        glyph: None,
        bpmn: Some(name),
        dataviz: None,
        shape,
        size: egui::vec2(120.0, 96.0),
        fill: mix_color(base_fill, accent, 0.26),
        stroke: mix_color(base_stroke, accent, 0.68),
        radius: style.corner_radius,
    }
}

/// 数据可视化图表预设：侧栏画多色 SVG，插入走 add_dataviz_preset_*。
pub(crate) fn dataviz_preset(
    style: &markd_ui_architecture::ArchitectureStyle,
    name: &'static str,
    label: &'static str,
) -> ShapePreset {
    dataviz_preset_sized(style, name, label, egui::vec2(200.0, 140.0))
}

/// 可指定节点尺寸的多色 SVG 预设：甘特图与 AWS 图标各按自身长宽比放大。
pub(crate) fn dataviz_preset_sized(
    style: &markd_ui_architecture::ArchitectureStyle,
    name: &'static str,
    label: &'static str,
    size: egui::Vec2,
) -> ShapePreset {
    let shape = markd_ui_architecture::NodeShape::Rounded;
    let base_fill = style.fill(shape);
    let base_stroke = style.stroke(shape);
    ShapePreset {
        label,
        text: label,
        icon: ShapeIcon::DatavizAtlas,
        glyph: None,
        bpmn: None,
        dataviz: Some(name),
        shape,
        size,
        fill: mix_color(base_fill, Color32::from_rgb(148, 163, 184), 0.12),
        stroke: mix_color(base_stroke, Color32::from_rgb(71, 85, 105), 0.5),
        radius: style.corner_radius,
    }
}

pub(crate) fn preset_style(item: ShapePreset) -> markd_ui_architecture::NodeStyleOverride {
    markd_ui_architecture::NodeStyleOverride {
        fill: Some(item.fill),
        stroke: Some(item.stroke),
        corner_radius: Some(item.radius),
        ..Default::default()
    }
}

pub(crate) fn shape_library(
    style: &markd_ui_architecture::ArchitectureStyle,
) -> Vec<ShapeCategory> {
    use markd_ui_architecture::NodeShape as S;
    let c = |r, g, b| egui::Color32::from_rgb(r, g, b);
    let p = |label, text, icon, shape, accent, size| {
        preset(style, label, text, icon, shape, accent, size)
    };
    // 参数化基本图形：图标与画布共用 ShapeGlyph，插入到画布后按轮廓绘制。
    use markd_ui_architecture::ShapeGlyph as G;
    let g = |label: &'static str, glyph: G| {
        preset(
            style,
            label,
            label,
            ShapeIcon::Glyph(glyph),
            S::Rounded,
            c(148, 163, 184),
            egui::vec2(120.0, 84.0),
        )
    };
    let basic = vec![
        p(
            "文本",
            "文本",
            ShapeIcon::Text,
            S::Text,
            c(100, 116, 139),
            egui::vec2(130.0, 48.0),
        ),
        p(
            "便签",
            "便签",
            ShapeIcon::Note,
            S::Note,
            c(234, 179, 8),
            egui::vec2(160.0, 96.0),
        ),
        p(
            "数据库",
            "数据库",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(140.0, 84.0),
        ),
        p(
            "括号",
            "代码块",
            ShapeIcon::Braces,
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(150.0, 64.0),
        ),
        p(
            "代码",
            "代码",
            ShapeIcon::Code,
            S::Rect,
            c(37, 99, 235),
            egui::vec2(170.0, 64.0),
        ),
        g("圆角方块", G::Rect { round: 22 }),
        g("矩形", G::Rect { round: 0 }),
        g(
            "圆形",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g("圆角矩形", G::Rect { round: 25 }),
        g("圆角矩形2", G::Rect { round: 18 }),
        g("圆角矩形3", G::Rect { round: 12 }),
        g("圆角矩形4", G::Rect { round: 8 }),
        g("胶囊形", G::Rect { round: 100 }),
        g("双线矩形", G::DoubleRect { round: 0 }),
        g(
            "三角形",
            G::Polygon {
                sides: 3,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "直角三角形",
            G::Polygon {
                sides: 3,
                rot: 0,
                skew: 3,
            },
        ),
        g(
            "三角",
            G::Polygon {
                sides: 3,
                rot: 90,
                skew: 0,
            },
        ),
        g(
            "圆角五边形",
            G::Polygon {
                sides: 5,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "五边形",
            G::Polygon {
                sides: 5,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "菱形",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "椭圆",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g(
            "同心圆",
            G::Ellipse {
                ring: true,
                heavy: false,
            },
        ),
        g(
            "双圆环",
            G::Ellipse {
                ring: true,
                heavy: false,
            },
        ),
        g(
            "平行四边形",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 1,
            },
        ),
        g(
            "梯形",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 2,
            },
        ),
        g(
            "直角三角形2",
            G::Polygon {
                sides: 3,
                rot: 0,
                skew: 3,
            },
        ),
        g("胶囊", G::Rect { round: 100 }),
        g(
            "菱形2",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "五边形2",
            G::Polygon {
                sides: 5,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "六边形",
            G::Polygon {
                sides: 6,
                rot: 0,
                skew: 0,
            },
        ),
        g(
            "八边形",
            G::Polygon {
                sides: 8,
                rot: 22,
                skew: 0,
            },
        ),
        g(
            "多角星",
            G::Star {
                points: 12,
                inner: 70,
                rot: -90,
            },
        ),
        g("心形", G::Heart),
        g("双线框", G::DoubleRect { round: 10 }),
        g(
            "直角梯形",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 2,
            },
        ),
        g("圆角框", G::Rect { round: 20 }),
        g(
            "梯形2",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 2,
            },
        ),
        g(
            "三角2",
            G::Polygon {
                sides: 3,
                rot: -90,
                skew: 0,
            },
        ),
        g(
            "直角三角形3",
            G::Polygon {
                sides: 3,
                rot: 0,
                skew: 3,
            },
        ),
        g(
            "三角旗",
            G::Polygon {
                sides: 3,
                rot: 0,
                skew: 0,
            },
        ),
        g(
            "四角星",
            G::Star {
                points: 4,
                inner: 40,
                rot: -90,
            },
        ),
        g(
            "五角星",
            G::Star {
                points: 5,
                inner: 45,
                rot: -90,
            },
        ),
        g(
            "六角星",
            G::Star {
                points: 6,
                inner: 50,
                rot: -90,
            },
        ),
        g(
            "八角星",
            G::Star {
                points: 8,
                inner: 55,
                rot: -90,
            },
        ),
        g(
            "齿轮",
            G::Gear {
                teeth: 12,
                inner: 70,
            },
        ),
        g(
            "齿轮圆",
            G::Gear {
                teeth: 16,
                inner: 78,
            },
        ),
        g("菱形套菱形", G::Grid { kind: 0 }),
        g(
            "四角星2",
            G::Star {
                points: 4,
                inner: 35,
                rot: -90,
            },
        ),
        g(
            "齿轮2",
            G::Gear {
                teeth: 10,
                inner: 68,
            },
        ),
        g(
            "齿轮3",
            G::Gear {
                teeth: 14,
                inner: 72,
            },
        ),
        g("圆角对话气泡", G::Callout { round: true }),
        g("对话气泡", G::Callout { round: false }),
        g("矩形2", G::Rect { round: 0 }),
        g("卷角文档", G::Note),
        g("扇形", G::Pie { half: false }),
        g("水滴", G::Drop),
        g("盾牌", G::Shield),
        g(
            "菱形3",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g("盾牌2", G::Shield),
        g(
            "椭圆2",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g("半圆", G::Pie { half: true }),
        g("折角文档", G::Note),
        g("圆角方", G::Rect { round: 15 }),
        g(
            "菱形4",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g("波浪矩形", G::Wave),
        g("S形波浪", G::SWave),
        g(
            "箭头五边形",
            G::Polygon {
                sides: 5,
                rot: 90,
                skew: 0,
            },
        ),
        g(
            "六边形2",
            G::Polygon {
                sides: 6,
                rot: 0,
                skew: 0,
            },
        ),
        g("竖矩形", G::Rect { round: 0 }),
        g("四叶形", G::Flower { petals: 4 }),
        g("云形", G::Cloud),
        g(
            "齿轮4",
            G::Gear {
                teeth: 18,
                inner: 80,
            },
        ),
        g(
            "锯齿圆",
            G::Gear {
                teeth: 24,
                inner: 82,
            },
        ),
        g(
            "圆环",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g("四叶草", G::Flower { petals: 4 }),
        g("五瓣花", G::Flower { petals: 5 }),
        g("六瓣花", G::Flower { petals: 6 }),
        g("七瓣花", G::Flower { petals: 7 }),
        g("八瓣花", G::Flower { petals: 8 }),
        g(
            "星形",
            G::Star {
                points: 6,
                inner: 45,
                rot: -90,
            },
        ),
        g("十字", G::Cross),
        g("闪电", G::Lightning),
        g(
            "倒三角",
            G::Polygon {
                sides: 3,
                rot: 0,
                skew: 4,
            },
        ),
        g("月牙", G::Moon),
        g("双横线框", G::DoubleRect { round: 0 }),
        g("皇冠", G::Crown),
        g("方对话气泡", G::Callout { round: false }),
        g("对话气泡2", G::Callout { round: false }),
        g("圆对话气泡", G::Callout { round: true }),
        g("双线矩形2", G::DoubleRect { round: 0 }),
        g(
            "菱形5",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g("双线圆角方", G::DoubleRect { round: 20 }),
        g(
            "粗圆环",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g("正方形", G::Rect { round: 0 }),
        g("盾牌3", G::Shield),
        g(
            "粗椭圆",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g(
            "八角星2",
            G::Star {
                points: 8,
                inner: 50,
                rot: -90,
            },
        ),
        g(
            "粗圆",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g(
            "粗圆2",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g(
            "双环",
            G::Ellipse {
                ring: true,
                heavy: false,
            },
        ),
        g("花环", G::Flower { petals: 8 }),
        g(
            "双环2",
            G::Ellipse {
                ring: true,
                heavy: false,
            },
        ),
        g(
            "粗圆3",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g(
            "粗圆4",
            G::Ellipse {
                ring: false,
                heavy: true,
            },
        ),
        g("菱形网格", G::Grid { kind: 0 }),
        g("六边形网格", G::Grid { kind: 1 }),
        g("五边形网格", G::Grid { kind: 2 }),
    ];
    let flow = vec![
        g("流程处理", G::Rect { round: 0 }),
        g("起止", G::Rect { round: 20 }),
        g(
            "判断",
            G::Polygon {
                sides: 4,
                rot: -90,
                skew: 0,
            },
        ),
        g("显示", G::Tape),
        g(
            "数据",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 1,
            },
        ),
        g("端点", G::Rect { round: 100 }),
        g("预定义处理", G::Predefined),
        g("子流程", G::Subprocess),
        g(
            "数据椭圆",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g(
            "连接点",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g("手动操作", G::Person),
        g("手动输入", G::PersonRound),
        g("判断结果Yes", G::YesOval),
        g("数据库", G::Cylinder),
        g("横置数据库", G::CylinderH),
        g("预定义处理2", G::Predefined),
        g("连接线", G::CircleTail),
        g("数据库2", G::Cylinder),
        g(
            "手动操作梯形",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 2,
            },
        ),
        g("处理", G::Rect { round: 20 }),
        g("磁带", G::Tape),
        g("标签", G::Tag),
        g(
            "准备六边形",
            G::Polygon {
                sides: 6,
                rot: 0,
                skew: 0,
            },
        ),
        g(
            "倒梯形",
            G::Polygon {
                sides: 4,
                rot: 0,
                skew: 2,
            },
        ),
        g(
            "准备六边形2",
            G::Polygon {
                sides: 6,
                rot: 0,
                skew: 0,
            },
        ),
        g("准备双线", G::DoubleLine),
        g("起止2", G::Rect { round: 25 }),
        g(
            "连接点2",
            G::Ellipse {
                ring: false,
                heavy: false,
            },
        ),
        g("页外引用", G::PentagonDown),
        g("向右箭头", G::ArrowRight),
        g("文档", G::DocLines),
        g("弧线", G::Arc),
        g("左大括号", G::Brace { left: true }),
        g("右大括号", G::Brace { left: false }),
    ];
    // 完整 UML 图形库：全部用参数化 ShapeGlyph 代码绘制，零资源开销、跟随主题色、任意缩放无失真。
    // 覆盖类图 / 关系 / 时序 / 用例 / 活动 / 部署 / 注记。
    let uml = vec![
        // —— 类图与结构 ——
        p(
            "类",
            "类名",
            ShapeIcon::Glyph(G::UmlClass),
            S::Rounded,
            c(37, 99, 235),
            egui::vec2(160.0, 104.0),
        ),
        p(
            "接口",
            "接口",
            ShapeIcon::Glyph(G::UmlInterface),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(120.0, 100.0),
        ),
        p(
            "枚举",
            "枚举名",
            ShapeIcon::Glyph(G::UmlEnum),
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(160.0, 104.0),
        ),
        p(
            "包",
            "包名",
            ShapeIcon::Glyph(G::UmlPackage),
            S::Rounded,
            c(5, 150, 105),
            egui::vec2(150.0, 92.0),
        ),
        p(
            "组件",
            "组件",
            ShapeIcon::Glyph(G::UmlComponent),
            S::Rounded,
            c(124, 58, 237),
            egui::vec2(150.0, 90.0),
        ),
        p(
            "节点",
            "部署节点",
            ShapeIcon::Glyph(G::UmlNode),
            S::Rounded,
            c(100, 116, 139),
            egui::vec2(120.0, 110.0),
        ),
        // —— 关系 ——
        p(
            "聚合",
            "聚合",
            ShapeIcon::Glyph(G::UmlAggregation),
            S::Diamond,
            c(234, 179, 8),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "组合",
            "组合",
            ShapeIcon::Glyph(G::UmlComposition),
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "泛化",
            "继承",
            ShapeIcon::Glyph(G::UmlGeneralization),
            S::Triangle,
            c(37, 99, 235),
            egui::vec2(100.0, 96.0),
        ),
        p(
            "依赖",
            "依赖",
            ShapeIcon::Glyph(G::UmlDependency),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(120.0, 60.0),
        ),
        // —— 时序 ——
        p(
            "参与者",
            "参与者",
            ShapeIcon::Glyph(G::UmlActor),
            S::Rounded,
            c(100, 116, 139),
            egui::vec2(100.0, 110.0),
        ),
        p(
            "生命线",
            "生命线",
            ShapeIcon::Glyph(G::UmlLifeline),
            S::Rounded,
            c(71, 85, 105),
            egui::vec2(100.0, 120.0),
        ),
        p(
            "激活条",
            "激活条",
            ShapeIcon::Glyph(G::UmlActivation),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(70.0, 110.0),
        ),
        p(
            "消息",
            "消息",
            ShapeIcon::Glyph(G::UmlMessage),
            S::Rect,
            c(14, 165, 233),
            egui::vec2(130.0, 60.0),
        ),
        // —— 用例与活动 ——
        p(
            "用例",
            "用例",
            ShapeIcon::Glyph(G::UmlUseCase),
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(130.0, 80.0),
        ),
        p(
            "起始",
            "起始节点",
            ShapeIcon::Glyph(G::UmlStart),
            S::Ellipse,
            c(16, 185, 129),
            egui::vec2(80.0, 80.0),
        ),
        p(
            "终止",
            "终止节点",
            ShapeIcon::Glyph(G::UmlEnd),
            S::Ellipse,
            c(239, 68, 68),
            egui::vec2(80.0, 80.0),
        ),
        p(
            "判断",
            "判断",
            ShapeIcon::Glyph(G::UmlDecision),
            S::Diamond,
            c(234, 179, 8),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "分叉",
            "分叉 / 汇合",
            ShapeIcon::Glyph(G::UmlFork),
            S::Rect,
            c(71, 85, 105),
            egui::vec2(110.0, 60.0),
        ),
        p(
            "活动分区",
            "活动分区",
            ShapeIcon::Glyph(G::UmlSwimlane),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(200.0, 86.0),
        ),
        p(
            "分区标题",
            "活动分区(带标题)",
            ShapeIcon::Glyph(G::UmlPool),
            S::Rect,
            c(100, 116, 139),
            egui::vec2(220.0, 92.0),
        ),
        p(
            "注记",
            "注释",
            ShapeIcon::Glyph(G::UmlNote),
            S::Note,
            c(148, 163, 184),
            egui::vec2(130.0, 100.0),
        ),
        // —— 状态机图 ——
        p(
            "状态",
            "状态",
            ShapeIcon::Glyph(G::UmlState),
            S::Rounded,
            c(37, 99, 235),
            egui::vec2(150.0, 90.0),
        ),
        p(
            "选择点",
            "选择",
            ShapeIcon::Glyph(G::UmlChoice),
            S::Diamond,
            c(234, 179, 8),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "历史",
            "历史状态 H",
            ShapeIcon::Glyph(G::UmlHistory),
            S::Ellipse,
            c(139, 92, 246),
            egui::vec2(80.0, 80.0),
        ),
        p(
            "深历史",
            "深历史状态 H*",
            ShapeIcon::Glyph(G::UmlDeepHistory),
            S::Ellipse,
            c(124, 58, 237),
            egui::vec2(80.0, 80.0),
        ),
        // —— 鲁棒性 / 对象 ——
        p(
            "边界",
            "边界对象",
            ShapeIcon::Glyph(G::UmlBoundary),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(90.0, 90.0),
        ),
        p(
            "控制",
            "控制对象",
            ShapeIcon::Glyph(G::UmlControl),
            S::Rounded,
            c(5, 150, 105),
            egui::vec2(90.0, 90.0),
        ),
        p(
            "实体对象",
            "实体对象",
            ShapeIcon::Glyph(G::UmlEntity),
            S::Rounded,
            c(100, 116, 139),
            egui::vec2(90.0, 90.0),
        ),
        p(
            "流终止",
            "流终止节点",
            ShapeIcon::Glyph(G::UmlDestroy),
            S::Ellipse,
            c(239, 68, 68),
            egui::vec2(80.0, 80.0),
        ),
        p(
            "自调用",
            "自调用消息",
            ShapeIcon::Glyph(G::UmlSelfMessage),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(110.0, 100.0),
        ),
        // —— 组件 ——
        p(
            "端口",
            "端口",
            ShapeIcon::Glyph(G::UmlPort),
            S::Rounded,
            c(71, 85, 105),
            egui::vec2(70.0, 70.0),
        ),
        p(
            "提供接口",
            "提供接口",
            ShapeIcon::Glyph(G::UmlProvidedInterface),
            S::Rect,
            c(16, 185, 129),
            egui::vec2(70.0, 90.0),
        ),
        p(
            "需求接口",
            "需求接口",
            ShapeIcon::Glyph(G::UmlRequiredInterface),
            S::Rect,
            c(217, 119, 6),
            egui::vec2(70.0, 90.0),
        ),
        // —— 部署 ——
        p(
            "工件",
            "工件",
            ShapeIcon::Glyph(G::UmlArtifact),
            S::Document,
            c(124, 58, 237),
            egui::vec2(130.0, 96.0),
        ),
        p(
            "设备",
            "设备",
            ShapeIcon::Glyph(G::UmlDevice),
            S::Rounded,
            c(37, 99, 235),
            egui::vec2(110.0, 100.0),
        ),
        p(
            "执行环境",
            "执行环境",
            ShapeIcon::Glyph(G::UmlExecutionEnv),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(120.0, 104.0),
        ),
        // —— 类图扩展 ——
        p(
            "实例",
            "实例",
            ShapeIcon::Glyph(G::UmlInstance),
            S::Rounded,
            c(100, 116, 139),
            egui::vec2(150.0, 88.0),
        ),
        p(
            "数据类型",
            "数据类型",
            ShapeIcon::Glyph(G::UmlDatatype),
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "信号",
            "信号",
            ShapeIcon::Glyph(G::UmlSignal),
            S::Rounded,
            c(234, 179, 8),
            egui::vec2(150.0, 96.0),
        ),
        // —— 活动图扩展 ——
        p(
            "对象节点",
            "对象节点",
            ShapeIcon::Glyph(G::UmlObject),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(130.0, 76.0),
        ),
        p(
            "时间事件",
            "接受时间事件",
            ShapeIcon::Glyph(G::UmlInterrupt),
            S::Rect,
            c(234, 179, 8),
            egui::vec2(90.0, 90.0),
        ),
        // —— 补齐 UML 2.5.1 活动图/用例图标准节点 ——
        p(
            "合并",
            "合并节点",
            ShapeIcon::Glyph(G::UmlMerge),
            S::Diamond,
            c(148, 163, 184),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "汇合",
            "汇合节点",
            ShapeIcon::Glyph(G::UmlJoin),
            S::Rect,
            c(71, 85, 105),
            egui::vec2(110.0, 60.0),
        ),
        p(
            "发送信号",
            "发送信号动作",
            ShapeIcon::Glyph(G::UmlSendSignal),
            S::Rect,
            c(14, 165, 233),
            egui::vec2(120.0, 76.0),
        ),
        p(
            "接受事件",
            "接受事件动作",
            ShapeIcon::Glyph(G::UmlAcceptEvent),
            S::Rect,
            c(5, 150, 105),
            egui::vec2(120.0, 76.0),
        ),
        p(
            "系统边界",
            "系统边界",
            ShapeIcon::Glyph(G::UmlSystemBoundary),
            S::Rect,
            c(100, 116, 139),
            egui::vec2(200.0, 130.0),
        ),
        // —— 补充：BjoernKW/UML-ER-library（去重后新增，多为 ER 基数/关系符号）——
        p(
            "多重性+",
            "多重性 一或多 (+)",
            ShapeIcon::Glyph(G::UmlMultiplicityPlus),
            S::Rect,
            c(71, 85, 105),
            egui::vec2(100.0, 100.0),
        ),
        p(
            "基数||",
            "基数 一或一 (||)",
            ShapeIcon::Glyph(G::ErCardOneAndOnlyOne),
            S::Rect,
            c(100, 116, 139),
            egui::vec2(180.0, 70.0),
        ),
        p(
            "基数oo",
            "基数 零或零 (oo)",
            ShapeIcon::Glyph(G::ErCardZeroOrZero),
            S::Rect,
            c(100, 116, 139),
            egui::vec2(180.0, 70.0),
        ),
        p(
            "基数0..1",
            "基数文字 0..1",
            ShapeIcon::Glyph(G::ErTextZeroOrOne),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(110.0, 70.0),
        ),
        p(
            "基数1..n",
            "基数文字 1..n",
            ShapeIcon::Glyph(G::ErTextOneToMany),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(110.0, 70.0),
        ),
        p(
            "基数n..m",
            "基数文字 n..m",
            ShapeIcon::Glyph(G::ErTextManyToMany),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(110.0, 70.0),
        ),
        p(
            "复合连接",
            "复合属性连接",
            ShapeIcon::Glyph(G::ErCompositeLink),
            S::Rect,
            c(5, 150, 105),
            egui::vec2(140.0, 130.0),
        ),
        p(
            "部件",
            "组合结构部件",
            ShapeIcon::Glyph(G::UmlPart),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(160.0, 120.0),
        ),
    ];
    // ER 图：Chen 记法 + Crow's Foot 记法，全部 ShapeGlyph 代码绘制（零资源、跟随主题色、任意缩放不失真）。
    let er = vec![
        // —— Chen 记法 ——
        p(
            "实体",
            "实体",
            ShapeIcon::Glyph(G::ErEntity),
            S::Rect,
            c(59, 130, 246),
            egui::vec2(160.0, 72.0),
        ),
        p(
            "弱实体",
            "弱实体",
            ShapeIcon::Glyph(G::ErWeakEntity),
            S::Rect,
            c(37, 99, 235),
            egui::vec2(160.0, 72.0),
        ),
        p(
            "关系",
            "关系",
            ShapeIcon::Glyph(G::ErRelationship),
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(120.0, 92.0),
        ),
        p(
            "弱关系",
            "弱关系",
            ShapeIcon::Glyph(G::ErWeakRelationship),
            S::Diamond,
            c(194, 120, 10),
            egui::vec2(120.0, 92.0),
        ),
        p(
            "关联实体",
            "关联实体",
            ShapeIcon::Glyph(G::ErAssociativeEntity),
            S::Rect,
            c(124, 58, 237),
            egui::vec2(150.0, 92.0),
        ),
        p(
            "属性",
            "属性",
            ShapeIcon::Glyph(G::ErAttribute),
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(130.0, 66.0),
        ),
        p(
            "多值属性",
            "多值属性",
            ShapeIcon::Glyph(G::ErMultiValuedAttr),
            S::Ellipse,
            c(16, 185, 129),
            egui::vec2(130.0, 66.0),
        ),
        p(
            "派生属性",
            "派生属性",
            ShapeIcon::Glyph(G::ErDerivedAttr),
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(130.0, 66.0),
        ),
        p(
            "复合属性",
            "复合属性",
            ShapeIcon::Glyph(G::ErCompositeAttr),
            S::Ellipse,
            c(13, 148, 136),
            egui::vec2(160.0, 84.0),
        ),
        // —— Crow's Foot 记法 ——
        p(
            "实体表",
            "实体表",
            ShapeIcon::Glyph(G::ErTable),
            S::Rect,
            c(37, 99, 235),
            egui::vec2(190.0, 120.0),
        ),
        p(
            "基数 一",
            "一 (1)",
            ShapeIcon::Glyph(G::ErCardOne),
            S::Rect,
            c(71, 85, 105),
            egui::vec2(48.0, 96.0),
        ),
        p(
            "基数 零或一",
            "零或一 (0..1)",
            ShapeIcon::Glyph(G::ErCardZeroOrOne),
            S::Rect,
            c(100, 116, 139),
            egui::vec2(56.0, 110.0),
        ),
        p(
            "基数 一或多",
            "一或多 (1..N)",
            ShapeIcon::Glyph(G::ErCardOneOrMore),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(80.0, 96.0),
        ),
        p(
            "基数 零或多",
            "零或多 (0..N)",
            ShapeIcon::Glyph(G::ErCardZeroOrMore),
            S::Rect,
            c(148, 163, 184),
            egui::vec2(80.0, 110.0),
        ),
    ];
    // 网络拓扑（draw.io stencils v19 的 networks，Apache 2.0）：57 个原色小图标。
    // 旧的 6 个手绘示意图（客户端/服务器/路由器/防火墙等）已移除。
    let network: Vec<ShapePreset> = markd_ui_icons::networks::NETWORKS
        .iter()
        .map(|(name, label, _)| dataviz_preset_sized(style, name, label, egui::vec2(120.0, 112.0)))
        .collect();
    // AWS 云服务（draw.io stencils v19 的 aws3，Apache 2.0）：293 个原色小图标。
    // 旧的 6 个手绘云朵示意图已移除；每条图标走多色 SVG 通路，保留蓝/黑/白细节。
    let cloud: Vec<ShapePreset> = markd_ui_icons::aws3::AWS3
        .iter()
        .map(|(name, label, _)| dataviz_preset_sized(style, name, label, egui::vec2(120.0, 112.0)))
        .collect();
    let pyramid = vec![
        p(
            "分层",
            "金字塔",
            ShapeIcon::Pyramid1,
            S::Pyramid,
            c(239, 68, 68),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "倒锥",
            "倒金字塔",
            ShapeIcon::Pyramid2,
            S::Pyramid,
            c(59, 130, 246),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "层叠",
            "层叠金字塔",
            ShapeIcon::Pyramid3,
            S::Pyramid,
            c(37, 99, 235),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "暖色",
            "暖色金字塔",
            ShapeIcon::Pyramid4,
            S::Pyramid,
            c(249, 115, 22),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "青绿",
            "青绿金字塔",
            ShapeIcon::Pyramid5,
            S::Pyramid,
            c(16, 185, 129),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "多彩",
            "多彩金字塔",
            ShapeIcon::Pyramid6,
            S::Pyramid,
            c(217, 70, 239),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "渐变",
            "渐变金字塔",
            ShapeIcon::Pyramid7,
            S::Pyramid,
            c(14, 165, 233),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "深蓝",
            "深蓝金字塔",
            ShapeIcon::Pyramid8,
            S::Pyramid,
            c(30, 64, 175),
            egui::vec2(150.0, 96.0),
        ),
        p(
            "阶梯",
            "阶梯金字塔",
            ShapeIcon::Pyramid9,
            S::Pyramid,
            c(139, 92, 246),
            egui::vec2(150.0, 96.0),
        ),
    ];
    // 智能图形（SmartArt）：复合图表，代码绘制、主题色跟随、无损缩放。
    let g = |glyph| ShapeIcon::Glyph(glyph);
    let smart = vec![
        // 圆形图
        p(
            "循环图",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartCycle { count: 4 }),
            S::Rounded,
            c(59, 130, 246),
            egui::vec2(170.0, 150.0),
        ),
        p(
            "放射图",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartRadial { count: 6 }),
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(170.0, 150.0),
        ),
        p(
            "同心圆",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartConcentric { count: 3 }),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(160.0, 150.0),
        ),
        p(
            "饼图",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartPie { count: 4 }),
            S::Rounded,
            c(249, 115, 22),
            egui::vec2(160.0, 150.0),
        ),
        p(
            "圆环图",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartDonut { count: 4 }),
            S::Rounded,
            c(16, 185, 129),
            egui::vec2(160.0, 150.0),
        ),
        // 列表
        p(
            "垂直列表",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartListVertical { count: 4 }),
            S::Rounded,
            c(71, 85, 105),
            egui::vec2(150.0, 150.0),
        ),
        p(
            "水平列表",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartListHorizontal { count: 4 }),
            S::Rounded,
            c(71, 85, 105),
            egui::vec2(190.0, 110.0),
        ),
        p(
            "步进列表",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartListStep { count: 4 }),
            S::Rounded,
            c(37, 99, 235),
            egui::vec2(170.0, 140.0),
        ),
        p(
            "分组列表",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartListGrouped { count: 2 }),
            S::Rounded,
            c(100, 116, 139),
            egui::vec2(170.0, 140.0),
        ),
        // 金字塔
        p(
            "分层金字塔",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartPyramid { count: 4 }),
            S::Rounded,
            c(239, 68, 68),
            egui::vec2(170.0, 150.0),
        ),
        p(
            "倒金字塔",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartPyramidInverted { count: 4 }),
            S::Rounded,
            c(59, 130, 246),
            egui::vec2(170.0, 150.0),
        ),
        p(
            "目标塔",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartPyramidGoal { count: 5 }),
            S::Rounded,
            c(217, 70, 239),
            egui::vec2(150.0, 160.0),
        ),
        // 维恩图
        p(
            "二圆维恩",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartVenn2),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(170.0, 130.0),
        ),
        p(
            "三圆维恩",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartVenn3),
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(160.0, 150.0),
        ),
        p(
            "四圆维恩",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartVenn4),
            S::Rounded,
            c(16, 185, 129),
            egui::vec2(160.0, 150.0),
        ),
        // 流程步骤
        p(
            "水平流程",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartProcessHorizontal { count: 3 }),
            S::Rounded,
            c(59, 130, 246),
            egui::vec2(210.0, 110.0),
        ),
        p(
            "垂直流程",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartProcessVertical { count: 3 }),
            S::Rounded,
            c(37, 99, 235),
            egui::vec2(140.0, 190.0),
        ),
        p(
            "阶梯流程",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartProcessStair { count: 4 }),
            S::Rounded,
            c(249, 115, 22),
            egui::vec2(200.0, 130.0),
        ),
        p(
            "循环流程",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartProcessLoop { count: 4 }),
            S::Rounded,
            c(139, 92, 246),
            egui::vec2(160.0, 150.0),
        ),
        // 时间线
        p(
            "水平时间线",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartTimelineHorizontal { count: 4 }),
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(220.0, 110.0),
        ),
        p(
            "垂直时间线",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartTimelineVertical { count: 4 }),
            S::Rounded,
            c(16, 185, 129),
            egui::vec2(150.0, 190.0),
        ),
        p(
            "里程碑",
            "",
            g(markd_ui_architecture::ShapeGlyph::SmartMilestone { count: 3 }),
            S::Rounded,
            c(217, 70, 239),
            egui::vec2(210.0, 120.0),
        ),
    ];
    // 数据可视化图表：32 个多色 SVG，编译期嵌入（来自 Excalidraw data-viz 库，MIT）。
    let mut smart = smart;
    smart.extend(
        markd_ui_icons::dataviz::DATAVIZ
            .iter()
            .map(|(name, cn, _)| dataviz_preset(style, name, cn)),
    );
    // 甘特图（ferminrp/gantt.excalidrawlib，MIT）：宽幅多色 SVG，单独分类。
    // 节点尺寸按内容约 2:1 放大，否则自带月份/任务文字在画布上不可读。
    let gantt = vec![dataviz_preset_sized(
        style,
        markd_ui_icons::dataviz::GANTT[0].0,
        markd_ui_icons::dataviz::GANTT[0].1,
        egui::vec2(480.0, 264.0),
    )];
    vec![
        ShapeCategory {
            name: "基本图形形状",
            items: basic,
        },
        ShapeCategory {
            name: "基本流程图形状",
            items: flow,
        },
        ShapeCategory {
            name: "智能图形",
            items: smart,
        },
        ShapeCategory {
            name: "甘特图",
            items: gantt,
        },
        ShapeCategory {
            name: "UML 图形库",
            items: uml,
        },
        ShapeCategory {
            name: "ER 图",
            items: er,
        },
        ShapeCategory {
            name: "网络拓扑",
            items: network,
        },
        ShapeCategory {
            name: "云服务",
            items: cloud,
        },
        ShapeCategory {
            name: "金字塔",
            items: pyramid,
        },
        // 完整 BPMN 图标集：112 个图标来自编译期预光栅化图集，零解析/零栅格化。
        ShapeCategory {
            name: "BPMN 图标集",
            items: markd_ui_icons::bpmn::BPMN_NAMES
                .iter()
                .map(|name| bpmn_preset(style, name, name, c(71, 85, 105)))
                .collect(),
        },
    ]
}
