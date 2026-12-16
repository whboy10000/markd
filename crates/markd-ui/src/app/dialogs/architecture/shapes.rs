use super::*;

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
    BpmnDocument,
    BpmnBracket,
    BpmnDashed,
    BpmnCylinder,
    BpmnHexagon,
    BpmnEnvelope,
    BpmnDocumentMark,
    BpmnDocumentGear,
    BpmnHexagonLock,
    UmlClass,
    UmlInterface,
    UmlEnum,
    UmlPackage,
    SeqActor,
    SeqLifeline,
    SeqParticipant,
    SeqMessage,
    Lane,
    Pool,
    Phase,
    Gate,
}

#[derive(Clone, Copy)]
pub(crate) struct ShapePreset {
    pub(crate) label: &'static str,
    pub(crate) text: &'static str,
    pub(crate) icon: ShapeIcon,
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
    ShapePreset {
        label,
        text,
        icon,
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

pub(crate) fn preset_style(item: ShapePreset) -> markd_ui_architecture::NodeStyleOverride {
    markd_ui_architecture::NodeStyleOverride {
        fill: Some(item.fill),
        stroke: Some(item.stroke),
        corner_radius: Some(item.radius),
        ..Default::default()
    }
}

pub(crate) fn shape_library(style: &markd_ui_architecture::ArchitectureStyle) -> Vec<ShapeCategory> {
    use markd_ui_architecture::NodeShape as S;
    let c = |r, g, b| egui::Color32::from_rgb(r, g, b);
    let p = |label, text, icon, shape, accent, size| {
        preset(style, label, text, icon, shape, accent, size)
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
            "圆角",
            "圆角框",
            ShapeIcon::Rounded,
            S::Rounded,
            c(96, 165, 250),
            egui::vec2(160.0, 60.0),
        ),
        p(
            "椭圆",
            "椭圆",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(140.0, 64.0),
        ),
        p(
            "矩形",
            "矩形",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "正方形",
            "正方形",
            ShapeIcon::Square,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(120.0, 96.0),
        ),
        p(
            "三角形",
            "三角形",
            ShapeIcon::Triangle,
            S::Triangle,
            c(245, 158, 11),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "直角三角形",
            "直角三角形",
            ShapeIcon::RightTriangle,
            S::RightTriangle,
            c(245, 158, 11),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "菱形",
            "菱形",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "五边形",
            "五边形",
            ShapeIcon::Pentagon,
            S::Pentagon,
            c(139, 92, 246),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "六边形",
            "六边形",
            ShapeIcon::Hexagon,
            S::Hexagon,
            c(16, 185, 129),
            egui::vec2(140.0, 80.0),
        ),
        p(
            "八边形",
            "八边形",
            ShapeIcon::Octagon,
            S::Octagon,
            c(239, 68, 68),
            egui::vec2(140.0, 80.0),
        ),
        p(
            "星形",
            "星形",
            ShapeIcon::Star,
            S::Star,
            c(234, 179, 8),
            egui::vec2(140.0, 90.0),
        ),
        p(
            "云形",
            "云形",
            ShapeIcon::Cloud,
            S::Cloud,
            c(14, 165, 233),
            egui::vec2(160.0, 80.0),
        ),
        p(
            "柱形",
            "柱形",
            ShapeIcon::Cylinder,
            S::Cylinder,
            c(100, 116, 139),
            egui::vec2(140.0, 84.0),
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
    ];
    let flow = vec![
        p(
            "起止",
            "开始/结束",
            ShapeIcon::Rounded,
            S::Rounded,
            c(34, 163, 92),
            egui::vec2(150.0, 56.0),
        ),
        p(
            "处理",
            "处理步骤",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "判断",
            "条件判断",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(150.0, 90.0),
        ),
        p(
            "子流程",
            "子流程",
            ShapeIcon::Plus,
            S::Rect,
            c(139, 92, 246),
            egui::vec2(176.0, 68.0),
        ),
        p(
            "数据",
            "数据",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(150.0, 64.0),
        ),
    ];
    let uml = vec![
        p(
            "类",
            "类名",
            ShapeIcon::Rect,
            S::Rect,
            c(37, 99, 235),
            egui::vec2(180.0, 78.0),
        ),
        p(
            "接口",
            "interface",
            ShapeIcon::Rounded,
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "组件",
            "组件",
            ShapeIcon::Plus,
            S::Rect,
            c(124, 58, 237),
            egui::vec2(168.0, 64.0),
        ),
        p(
            "用例",
            "用例",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(20, 184, 166),
            egui::vec2(150.0, 70.0),
        ),
    ];
    let er = vec![
        p(
            "实体",
            "实体",
            ShapeIcon::Rect,
            S::Rect,
            c(59, 130, 246),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "关系",
            "关系",
            ShapeIcon::Diamond,
            S::Diamond,
            c(217, 119, 6),
            egui::vec2(140.0, 88.0),
        ),
        p(
            "属性",
            "属性",
            ShapeIcon::Ellipse,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(140.0, 62.0),
        ),
    ];
    let network = vec![
        p(
            "客户端",
            "客户端",
            ShapeIcon::Rounded,
            S::Rounded,
            c(14, 165, 233),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "服务器",
            "服务器",
            ShapeIcon::Rect,
            S::Rect,
            c(100, 116, 139),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "路由器",
            "路由器",
            ShapeIcon::Diamond,
            S::Diamond,
            c(245, 158, 11),
            egui::vec2(140.0, 88.0),
        ),
        p(
            "防火墙",
            "防火墙",
            ShapeIcon::Rect,
            S::Rect,
            c(239, 68, 68),
            egui::vec2(160.0, 60.0),
        ),
    ];
    let cloud = vec![
        p(
            "AWS",
            "AWS 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(255, 153, 0),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "Azure",
            "Azure 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(0, 120, 212),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "GCP",
            "GCP 云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(66, 133, 244),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "阿里云",
            "阿里云",
            ShapeIcon::Cloud,
            S::Rounded,
            c(255, 108, 0),
            egui::vec2(150.0, 58.0),
        ),
        p(
            "对象存储",
            "对象存储",
            ShapeIcon::Database,
            S::Ellipse,
            c(5, 150, 105),
            egui::vec2(150.0, 62.0),
        ),
        p(
            "函数计算",
            "函数计算",
            ShapeIcon::Code,
            S::Diamond,
            c(139, 92, 246),
            egui::vec2(140.0, 88.0),
        ),
    ];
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
    let bpmn = vec![
        p(
            "文档",
            "业务文档",
            ShapeIcon::BpmnDocument,
            S::Document,
            c(100, 116, 139),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "括号",
            "括号边界",
            ShapeIcon::BpmnBracket,
            S::Bracket,
            c(71, 85, 105),
            egui::vec2(160.0, 72.0),
        ),
        p(
            "虚线框",
            "待定节点",
            ShapeIcon::BpmnDashed,
            S::Dashed,
            c(148, 163, 184),
            egui::vec2(160.0, 64.0),
        ),
        p(
            "数据",
            "业务数据",
            ShapeIcon::BpmnCylinder,
            S::Cylinder,
            c(5, 150, 105),
            egui::vec2(140.0, 84.0),
        ),
        p(
            "任务",
            "业务任务",
            ShapeIcon::BpmnHexagon,
            S::Hexagon,
            c(37, 99, 235),
            egui::vec2(150.0, 80.0),
        ),
        p(
            "消息",
            "消息事件",
            ShapeIcon::BpmnEnvelope,
            S::Envelope,
            c(14, 165, 233),
            egui::vec2(150.0, 78.0),
        ),
        p(
            "标记文档",
            "标记文档",
            ShapeIcon::BpmnDocumentMark,
            S::DocumentMark,
            c(234, 179, 8),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "配置文档",
            "配置文档",
            ShapeIcon::BpmnDocumentGear,
            S::DocumentGear,
            c(124, 58, 237),
            egui::vec2(150.0, 82.0),
        ),
        p(
            "安全任务",
            "安全任务",
            ShapeIcon::BpmnHexagonLock,
            S::HexagonLock,
            c(239, 68, 68),
            egui::vec2(150.0, 80.0),
        ),
    ];
    let class_diagram = vec![
        p(
            "类",
            "类名",
            ShapeIcon::UmlClass,
            S::Class,
            c(37, 99, 235),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "接口",
            "接口名",
            ShapeIcon::UmlInterface,
            S::Interface,
            c(14, 165, 233),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "枚举",
            "枚举名",
            ShapeIcon::UmlEnum,
            S::Enum,
            c(139, 92, 246),
            egui::vec2(170.0, 96.0),
        ),
        p(
            "包",
            "包名",
            ShapeIcon::UmlPackage,
            S::Package,
            c(5, 150, 105),
            egui::vec2(170.0, 90.0),
        ),
    ];
    let sequence = vec![
        p(
            "参与者",
            "参与者",
            ShapeIcon::SeqActor,
            S::Actor,
            c(100, 116, 139),
            egui::vec2(110.0, 100.0),
        ),
        p(
            "生命线",
            "生命线",
            ShapeIcon::SeqLifeline,
            S::Lifeline,
            c(71, 85, 105),
            egui::vec2(110.0, 110.0),
        ),
        p(
            "对象",
            "对象",
            ShapeIcon::SeqParticipant,
            S::Participant,
            c(37, 99, 235),
            egui::vec2(150.0, 70.0),
        ),
        p(
            "消息",
            "消息",
            ShapeIcon::SeqMessage,
            S::Message,
            c(14, 165, 233),
            egui::vec2(170.0, 52.0),
        ),
    ];
    let swimlane = vec![
        p(
            "泳道",
            "泳道",
            ShapeIcon::Lane,
            S::Lane,
            c(59, 130, 246),
            egui::vec2(220.0, 86.0),
        ),
        p(
            "池",
            "池",
            ShapeIcon::Pool,
            S::Pool,
            c(100, 116, 139),
            egui::vec2(240.0, 92.0),
        ),
        p(
            "阶段",
            "阶段",
            ShapeIcon::Phase,
            S::Phase,
            c(16, 185, 129),
            egui::vec2(190.0, 74.0),
        ),
        p(
            "网关",
            "网关",
            ShapeIcon::Gate,
            S::Gate,
            c(217, 119, 6),
            egui::vec2(130.0, 86.0),
        ),
    ];
    vec![
        ShapeCategory {
            name: "基础图形",
            items: basic,
        },
        ShapeCategory {
            name: "Flowchart 流程图",
            items: flow,
        },
        ShapeCategory {
            name: "UML",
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
            name: "云厂商 / 云服务",
            items: cloud,
        },
        ShapeCategory {
            name: "金字塔",
            items: pyramid,
        },
        ShapeCategory {
            name: "BPMN",
            items: bpmn,
        },
        ShapeCategory {
            name: "UML 类图",
            items: class_diagram,
        },
        ShapeCategory {
            name: "UML 时序",
            items: sequence,
        },
        ShapeCategory {
            name: "泳道 / 流程",
            items: swimlane,
        },
    ]
}

