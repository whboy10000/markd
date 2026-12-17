//! 参数化装饰形状。
//!
//! 侧栏「基本图形形状」里的图形数量很多，且大多是同一族的参数变体（圆角、边数、角数）。
//! 与其给每种形状加一个 `NodeShape` 变体并把九处 `match` 全部改一遍，这里用一个可序列化的
//! `ShapeGlyph` 描述形状，画布节点与侧栏图标共用 `paint_glyph` 一套绘制，新增形状只需加数据。
//!
//! `NodeShape` 仍是节点的语义形状（决定锚点、连线走向、默认配色）；`glyph` 只是覆盖外观轮廓。

use egui::{Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::f32::consts::TAU;

use crate::shade;

/// 可序列化的参数化形状。字段都用整数，便于写进 `@glyph` 指令且可读。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeGlyph {
    /// 圆角矩形：`round` 是圆角占短边的百分比（0=直角，100=胶囊）。
    Rect { round: u8 },
    /// 椭圆 / 圆环：`ring` 表示同心双线，`heavy` 表示加粗。
    Ellipse { ring: bool, heavy: bool },
    /// 正多边形：`sides` 边，`rot` 旋转角度，
    /// `skew` 0=正 1=平行四边形 2=梯形 3=直角三角形 4=倒三角。
    Polygon { sides: u8, rot: i16, skew: u8 },
    /// 星形：`points` 角，`inner` 内半径百分比，`rot` 旋转角度。
    Star { points: u8, inner: u8, rot: i16 },
    /// 齿轮：`teeth` 齿，`inner` 齿谷半径百分比。
    Gear { teeth: u8, inner: u8 },
    /// 花朵：`petals` 瓣。
    Flower { petals: u8 },
    Heart,
    Moon,
    Drop,
    Shield,
    Lightning,
    Cross,
    Plus,
    Chevron,
    Crown,
    Wave,
    SWave,
    Cloud,
    /// 对话气泡：`round` 为 true 用椭圆气泡，false 用圆角方气泡。
    Callout { round: bool },
    /// 双线矩形：`round` 为圆角百分比。
    DoubleRect { round: u8 },
    /// 网格填充：`kind` 0=菱形 1=六边形 2=五边形。
    Grid { kind: u8 },
    /// 扇形：`half` 为 true 是半圆，false 是四分之一圆。
    Pie { half: bool },
    /// 卷角文档。
    Note,
    // —— 基本流程图形状（Visio 风格）——
    /// 磁带 / 显示：顶部平、底部波浪。
    Tape,
    /// 预定义处理：矩形带两条内竖线。
    Predefined,
    /// 子流程：矩形两侧带竖条。
    Subprocess,
    /// 手动操作：火柴人。
    Person,
    /// 手动输入：圆头 + 圆角身体。
    PersonRound,
    /// 判断结果：椭圆内写 Yes。
    YesOval,
    /// 数据库：竖圆柱。
    Cylinder,
    /// 存储数据：左右两边内凹。
    CurvedSides,
    /// 连线：圆带一条短尾。
    CircleTail,
    /// 数据库：横圆柱。
    CylinderH,
    /// 标签：横向五边形（右尖）。
    Tag,
    /// 双横线（准备）。
    DoubleLine,
    /// 页外引用：向下五边形。
    PentagonDown,
    /// 右向箭头。
    ArrowRight,
    /// 文档（带文字行）。
    DocLines,
    /// 弧线（连接线）。
    Arc,
    /// 大括号：`left` 为 true 是 `{`，false 是 `}`。
    Brace { left: bool },
    // —— UML 图形符号（代码绘制，零资源开销、跟随主题色、任意缩放无失真）——
    /// 类框：矩形分三栏（类名 / 属性 / 操作）。
    UmlClass,
    /// 接口棒棒糖：小圆 + 短杆。
    UmlInterface,
    /// 枚举框：类框样式，顶部带 «enum» 标记条。
    UmlEnum,
    /// 包：文件夹式矩形 + 标签页。
    UmlPackage,
    /// 组件：矩形 + 左右两个小凸耳。
    UmlComponent,
    /// 节点（部署图）：等距立方体。
    UmlNode,
    /// 聚合：空心菱形。
    UmlAggregation,
    /// 组合：实心菱形。
    UmlComposition,
    /// 泛化 / 继承：空心三角箭头。
    UmlGeneralization,
    /// 依赖：虚线开放箭头。
    UmlDependency,
    /// 参与者（时序/用例）：火柴人。
    UmlActor,
    /// 生命线：顶部小圆 + 向下虚线。
    UmlLifeline,
    /// 激活条：细长填充矩形。
    UmlActivation,
    /// 消息：水平实线箭头。
    UmlMessage,
    /// 用例：椭圆。
    UmlUseCase,
    /// 起始节点（活动/状态）：实心圆。
    UmlStart,
    /// 终止节点：同心双圆。
    UmlEnd,
    /// 判断：菱形。
    UmlDecision,
    /// 分叉 / 汇合：实心横条。
    UmlFork,
    /// 注记（Comment）：卷角便签 + 折角。
    UmlNote,
    /// 活动分区（UML 2.5.1 ActivityPartition，纵向）：纵向分栏的矩形。
    UmlSwimlane,
    /// 活动分区（UML 2.5.1 ActivityPartition）：带左侧标题栏的大矩形。
    /// 变体名沿用历史的 UmlPool（"池"是 BPMN 术语）以兼容旧 @glyph token，
    /// 语义按 UML 活动分区使用。
    UmlPool,
    // —— UML 补充符号（按参考图整理，代码绘制，风格与上面统一）——
    /// 状态（状态机图）：圆角矩形带一条状态名分隔栏。
    UmlState,
    /// 选择点（状态机/活动）：菱形内带叉。
    UmlChoice,
    /// 历史状态：圆内写 H。
    UmlHistory,
    /// 深历史状态：圆内写 H*。
    UmlDeepHistory,
    /// 边界对象（时序/鲁棒性）：竖线左侧带半圆。
    UmlBoundary,
    /// 控制对象（时序/鲁棒性）：圆内带小箭头。
    UmlControl,
    /// 实体对象（鲁棒性）：圆带双下划线。
    UmlEntity,
    /// 流终止节点（活动）：圆圈带 X（UML 2.5.1 FlowFinalNode，只结束当前路径）。
    /// 变体名沿用历史的 UmlDestroy 以兼容旧 @glyph token，画法已改为标准 FlowFinal。
    UmlDestroy,
    /// 自调用消息（时序）：去而复返的回环箭头。
    UmlSelfMessage,
    /// 端口（组件）：小方块带一个小圆点。
    UmlPort,
    /// 提供接口（组件）：棒棒糖——杆 + 顶端实心圆。
    UmlProvidedInterface,
    /// 需求接口（组件）：插座——杆 + 半圆弧。
    UmlRequiredInterface,
    /// 工件（部署）：卷角文档带 «artifact» 折角标记。
    UmlArtifact,
    /// 设备（部署）：立体方块（等距立方体带阴影面）。
    UmlDevice,
    /// 执行环境（部署）：双线立方体。
    UmlExecutionEnv,
    /// 实例（类图）：矩形名字带下划线。
    UmlInstance,
    /// 数据类型（类图）：«datatype» 构造型框（顶部小标记）。
    UmlDatatype,
    /// 信号（类图）：«signal» 构造型框（右尖角标记）。
    UmlSignal,
    /// 对象节点（活动）：普通矩形（对象流节点）。
    UmlObject,
    /// 接受时间事件（活动）：沙漏（UML 2.5.1 AcceptTimeEventAction）。
    /// 变体名沿用历史的 UmlInterrupt 以兼容旧 @glyph token，画法已改为标准沙漏。
    UmlInterrupt,
    // —— 补齐 UML 2.5.1 活动图标准节点 ——
    /// 合并节点（活动）：菱形，与 Decision 同形（多入一出）。
    UmlMerge,
    /// 汇合节点（活动）：横条，与 Fork 同形（多入一出）。
    UmlJoin,
    /// 发送信号动作（活动）：凸五边形。
    UmlSendSignal,
    /// 接受事件动作（活动）：凹五边形。
    UmlAcceptEvent,
    /// 系统边界（用例）：矩形框，包裹用例与参与者。
    UmlSystemBoundary,
}

impl Default for ShapeGlyph {
    fn default() -> Self {
        Self::Rect { round: 30 }
    }
}

impl ShapeGlyph {
    /// 紧凑可读的 token，写进 `@glyph n0 <token>`。
    pub fn as_token(self) -> String {
        match self {
            Self::Rect { round } => format!("rect:{round}"),
            Self::Ellipse { ring, heavy } => {
                format!("ellipse:{}:{}", u8::from(ring), u8::from(heavy))
            }
            Self::Polygon { sides, rot, skew } => format!("poly:{sides}:{rot}:{skew}"),
            Self::Star { points, inner, rot } => format!("star:{points}:{inner}:{rot}"),
            Self::Gear { teeth, inner } => format!("gear:{teeth}:{inner}"),
            Self::Flower { petals } => format!("flower:{petals}"),
            Self::Heart => "heart".into(),
            Self::Moon => "moon".into(),
            Self::Drop => "drop".into(),
            Self::Shield => "shield".into(),
            Self::Lightning => "lightning".into(),
            Self::Cross => "cross".into(),
            Self::Plus => "plus".into(),
            Self::Chevron => "chevron".into(),
            Self::Crown => "crown".into(),
            Self::Wave => "wave".into(),
            Self::SWave => "swave".into(),
            Self::Cloud => "cloud".into(),
            Self::Callout { round } => format!("callout:{}", u8::from(round)),
            Self::DoubleRect { round } => format!("drect:{round}"),
            Self::Grid { kind } => format!("grid:{kind}"),
            Self::Pie { half } => format!("pie:{}", u8::from(half)),
            Self::Note => "note".into(),
            Self::Tape => "tape".into(),
            Self::Predefined => "predefined".into(),
            Self::Subprocess => "subprocess".into(),
            Self::Person => "person".into(),
            Self::PersonRound => "person_round".into(),
            Self::YesOval => "yes_oval".into(),
            Self::Cylinder => "cylinder".into(),
            Self::CurvedSides => "curved_sides".into(),
            Self::CircleTail => "circle_tail".into(),
            Self::CylinderH => "cylinder_h".into(),
            Self::Tag => "tag".into(),
            Self::DoubleLine => "double_line".into(),
            Self::PentagonDown => "pentagon_down".into(),
            Self::ArrowRight => "arrow_right".into(),
            Self::DocLines => "doc_lines".into(),
            Self::Arc => "arc".into(),
            Self::Brace { left } => format!("brace:{}", u8::from(left)),
            Self::UmlClass => "uml_class".into(),
            Self::UmlInterface => "uml_interface".into(),
            Self::UmlEnum => "uml_enum".into(),
            Self::UmlPackage => "uml_package".into(),
            Self::UmlComponent => "uml_component".into(),
            Self::UmlNode => "uml_node".into(),
            Self::UmlAggregation => "uml_aggregation".into(),
            Self::UmlComposition => "uml_composition".into(),
            Self::UmlGeneralization => "uml_generalization".into(),
            Self::UmlDependency => "uml_dependency".into(),
            Self::UmlActor => "uml_actor".into(),
            Self::UmlLifeline => "uml_lifeline".into(),
            Self::UmlActivation => "uml_activation".into(),
            Self::UmlMessage => "uml_message".into(),
            Self::UmlUseCase => "uml_usecase".into(),
            Self::UmlStart => "uml_start".into(),
            Self::UmlEnd => "uml_end".into(),
            Self::UmlDecision => "uml_decision".into(),
            Self::UmlFork => "uml_fork".into(),
            Self::UmlNote => "uml_note".into(),
            Self::UmlSwimlane => "uml_swimlane".into(),
            Self::UmlPool => "uml_pool".into(),
            Self::UmlState => "uml_state".into(),
            Self::UmlChoice => "uml_choice".into(),
            Self::UmlHistory => "uml_history".into(),
            Self::UmlDeepHistory => "uml_deep_history".into(),
            Self::UmlBoundary => "uml_boundary".into(),
            Self::UmlControl => "uml_control".into(),
            Self::UmlEntity => "uml_entity".into(),
            Self::UmlDestroy => "uml_destroy".into(),
            Self::UmlSelfMessage => "uml_self_message".into(),
            Self::UmlPort => "uml_port".into(),
            Self::UmlProvidedInterface => "uml_provided_iface".into(),
            Self::UmlRequiredInterface => "uml_required_iface".into(),
            Self::UmlArtifact => "uml_artifact".into(),
            Self::UmlDevice => "uml_device".into(),
            Self::UmlExecutionEnv => "uml_exec_env".into(),
            Self::UmlInstance => "uml_instance".into(),
            Self::UmlDatatype => "uml_datatype".into(),
            Self::UmlSignal => "uml_signal".into(),
            Self::UmlObject => "uml_object".into(),
            Self::UmlInterrupt => "uml_interrupt".into(),
            Self::UmlMerge => "uml_merge".into(),
            Self::UmlJoin => "uml_join".into(),
            Self::UmlSendSignal => "uml_send_signal".into(),
            Self::UmlAcceptEvent => "uml_accept_event".into(),
            Self::UmlSystemBoundary => "uml_system_boundary".into(),
        }
    }

    /// token 解析；未知 token 返回 None，由调用方忽略。
    pub fn from_token(token: &str) -> Option<Self> {
        fn u8at(p: &[&str], i: usize) -> Option<u8> {
            p.get(i)?.parse().ok()
        }
        fn i16at(p: &[&str], i: usize) -> Option<i16> {
            p.get(i)?.parse().ok()
        }
        fn flagat(p: &[&str], i: usize) -> Option<bool> {
            u8at(p, i).map(|v| v != 0)
        }
        let t = token.trim().to_ascii_lowercase();
        let p: Vec<&str> = t.split(':').collect();
        let head = *p.first()?;
        Some(match head {
            "rect" => Self::Rect { round: u8at(&p, 1)? },
            "ellipse" => Self::Ellipse {
                ring: flagat(&p, 1)?,
                heavy: flagat(&p, 2)?,
            },
            "poly" => Self::Polygon {
                sides: u8at(&p, 1)?,
                rot: i16at(&p, 2)?,
                skew: u8at(&p, 3)?,
            },
            "star" => Self::Star {
                points: u8at(&p, 1)?,
                inner: u8at(&p, 2)?,
                rot: i16at(&p, 3)?,
            },
            "gear" => Self::Gear {
                teeth: u8at(&p, 1)?,
                inner: u8at(&p, 2)?,
            },
            "flower" => Self::Flower { petals: u8at(&p, 1)? },
            "heart" => Self::Heart,
            "moon" => Self::Moon,
            "drop" => Self::Drop,
            "shield" => Self::Shield,
            "lightning" => Self::Lightning,
            "cross" => Self::Cross,
            "plus" => Self::Plus,
            "chevron" => Self::Chevron,
            "crown" => Self::Crown,
            "wave" => Self::Wave,
            "swave" => Self::SWave,
            "cloud" => Self::Cloud,
            "callout" => Self::Callout { round: flagat(&p, 1)? },
            "drect" => Self::DoubleRect { round: u8at(&p, 1)? },
            "grid" => Self::Grid { kind: u8at(&p, 1)? },
            "pie" => Self::Pie { half: flagat(&p, 1)? },
            "note" => Self::Note,
            "tape" => Self::Tape,
            "predefined" => Self::Predefined,
            "subprocess" => Self::Subprocess,
            "person" => Self::Person,
            "person_round" | "person-round" => Self::PersonRound,
            "yes_oval" | "yes-oval" => Self::YesOval,
            "cylinder" => Self::Cylinder,
            "curved_sides" | "curved-sides" => Self::CurvedSides,
            "circle_tail" | "circle-tail" => Self::CircleTail,
            "cylinder_h" | "cylinder-h" => Self::CylinderH,
            "tag" => Self::Tag,
            "double_line" | "double-line" => Self::DoubleLine,
            "pentagon_down" | "pentagon-down" => Self::PentagonDown,
            "arrow_right" | "arrow-right" => Self::ArrowRight,
            "doc_lines" | "doc-lines" => Self::DocLines,
            "arc" => Self::Arc,
            "brace" => Self::Brace { left: flagat(&p, 1)? },
            "uml_class" | "uml-class" => Self::UmlClass,
            "uml_interface" | "uml-interface" => Self::UmlInterface,
            "uml_enum" | "uml-enum" => Self::UmlEnum,
            "uml_package" | "uml-package" => Self::UmlPackage,
            "uml_component" | "uml-component" => Self::UmlComponent,
            "uml_node" | "uml-node" => Self::UmlNode,
            "uml_aggregation" | "uml-aggregation" => Self::UmlAggregation,
            "uml_composition" | "uml-composition" => Self::UmlComposition,
            "uml_generalization" | "uml-generalization" => Self::UmlGeneralization,
            "uml_dependency" | "uml-dependency" => Self::UmlDependency,
            "uml_actor" | "uml-actor" => Self::UmlActor,
            "uml_lifeline" | "uml-lifeline" => Self::UmlLifeline,
            "uml_activation" | "uml-activation" => Self::UmlActivation,
            "uml_message" | "uml-message" => Self::UmlMessage,
            "uml_usecase" | "uml-usecase" | "uml_use_case" => Self::UmlUseCase,
            "uml_start" | "uml-start" => Self::UmlStart,
            "uml_end" | "uml-end" => Self::UmlEnd,
            "uml_decision" | "uml-decision" => Self::UmlDecision,
            "uml_fork" | "uml-fork" => Self::UmlFork,
            "uml_note" | "uml-note" => Self::UmlNote,
            "uml_swimlane" | "uml-swimlane" => Self::UmlSwimlane,
            "uml_pool" | "uml-pool" => Self::UmlPool,
            "uml_state" | "uml-state" => Self::UmlState,
            "uml_choice" | "uml-choice" => Self::UmlChoice,
            "uml_history" | "uml-history" => Self::UmlHistory,
            "uml_deep_history" | "uml-deep-history" => Self::UmlDeepHistory,
            "uml_boundary" | "uml-boundary" => Self::UmlBoundary,
            "uml_control" | "uml-control" => Self::UmlControl,
            "uml_entity" | "uml-entity" => Self::UmlEntity,
            "uml_destroy" | "uml-destroy" => Self::UmlDestroy,
            "uml_self_message" | "uml-self-message" => Self::UmlSelfMessage,
            "uml_port" | "uml-port" => Self::UmlPort,
            "uml_provided_iface" | "uml-provided-iface" | "uml_provided_interface" => {
                Self::UmlProvidedInterface
            }
            "uml_required_iface" | "uml-required-iface" | "uml_required_interface" => {
                Self::UmlRequiredInterface
            }
            "uml_artifact" | "uml-artifact" => Self::UmlArtifact,
            "uml_device" | "uml-device" => Self::UmlDevice,
            "uml_exec_env" | "uml-exec-env" | "uml_execution_env" => Self::UmlExecutionEnv,
            "uml_instance" | "uml-instance" => Self::UmlInstance,
            "uml_datatype" | "uml-datatype" => Self::UmlDatatype,
            "uml_signal" | "uml-signal" => Self::UmlSignal,
            "uml_object" | "uml-object" => Self::UmlObject,
            "uml_interrupt" | "uml-interrupt" => Self::UmlInterrupt,
            "uml_merge" | "uml-merge" => Self::UmlMerge,
            "uml_join" | "uml-join" => Self::UmlJoin,
            "uml_send_signal" | "uml-send-signal" => Self::UmlSendSignal,
            "uml_accept_event" | "uml-accept-event" => Self::UmlAcceptEvent,
            "uml_system_boundary" | "uml-system-boundary" => Self::UmlSystemBoundary,
            _ => return None,
        })
    }
}

fn regular(c: Pos2, r: Vec2, sides: u8, rot_deg: f32) -> Vec<Pos2> {
    let n = sides.max(3) as usize;
    (0..n)
        .map(|i| {
            let a = rot_deg.to_radians() + i as f32 * TAU / n as f32;
            pos2(c.x + r.x * a.cos(), c.y + r.y * a.sin())
        })
        .collect()
}

fn star(c: Pos2, r: Vec2, points: u8, inner: f32, rot_deg: f32) -> Vec<Pos2> {
    let n = points.max(3) as usize;
    let ratio = (inner / 100.0).clamp(0.05, 0.95);
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n * 2 {
        let a = rot_deg.to_radians() + i as f32 * TAU / (n * 2) as f32;
        let k = if i % 2 == 0 { 1.0 } else { ratio };
        out.push(pos2(c.x + r.x * k * a.cos(), c.y + r.y * k * a.sin()));
    }
    out
}

fn gear(c: Pos2, r: Vec2, teeth: u8, inner: f32) -> Vec<Pos2> {
    let n = teeth.max(6) as usize;
    let valley = (inner / 100.0).clamp(0.4, 0.9);
    let mut out = Vec::with_capacity(n * 4);
    // 每个齿四段：谷→齿起→齿顶→齿落，形成方形齿。
    for i in 0..n {
        let base = i as f32 * TAU / n as f32;
        let step = TAU / n as f32;
        for (frac, k) in [(0.0, valley), (0.22, valley), (0.28, 1.0), (0.72, 1.0), (0.78, valley)] {
            let a = base + step * frac;
            out.push(pos2(c.x + r.x * k * a.cos(), c.y + r.y * k * a.sin()));
        }
    }
    out
}

/// 把 0..1 归一化点映射到矩形内。
fn norm(rect: Rect, pts: &[(f32, f32)]) -> Vec<Pos2> {
    pts.iter()
        .map(|(x, y)| pos2(rect.left() + rect.width() * x, rect.top() + rect.height() * y))
        .collect()
}

fn poly_path(painter: &egui::Painter, pts: Vec<Pos2>, stroke: Stroke, fill: Color32) {
    painter.add(egui::Shape::Path(egui::epaint::PathShape {
        points: pts,
        closed: true,
        fill,
        stroke: stroke.into(),
    }));
}

/// 圆柱（数据库符号）：`horizontal` 控制椭圆端面在左右还是上下。
fn paint_cylinder(
    painter: &egui::Painter,
    rect: Rect,
    stroke: Stroke,
    fill: Color32,
    horizontal: bool,
) {
    let c = rect.center();
    if horizontal {
        // 左右端面为窄椭圆，中间为矩形。
        let cap = rect.height() * 0.16;
        let body = Rect::from_min_max(
            pos2(rect.left() + cap, rect.top()),
            pos2(rect.right() - cap, rect.bottom()),
        );
        painter.rect_filled(body, 0.0, fill);
        painter.rect_stroke(body, 0.0, stroke, egui::StrokeKind::Inside);
        for x in [rect.left() + cap, rect.right() - cap] {
            painter.add(egui::Shape::ellipse_filled(pos2(x, c.y), vec2(cap, rect.height() * 0.5), fill));
            painter.add(egui::Shape::ellipse_stroke(pos2(x, c.y), vec2(cap, rect.height() * 0.5), stroke));
        }
    } else {
        let cap = rect.width() * 0.16;
        let body = Rect::from_min_max(
            pos2(rect.left(), rect.top() + cap),
            pos2(rect.right(), rect.bottom() - cap),
        );
        painter.rect_filled(body, 0.0, fill);
        painter.rect_stroke(body, 0.0, stroke, egui::StrokeKind::Inside);
        for y in [rect.top() + cap, rect.bottom() - cap] {
            painter.add(egui::Shape::ellipse_filled(pos2(c.x, y), vec2(rect.width() * 0.5, cap), fill));
            painter.add(egui::Shape::ellipse_stroke(pos2(c.x, y), vec2(rect.width() * 0.5, cap), stroke));
        }
    }
}

/// 形状的轮廓点；矩形/椭圆等返回空，由调用方用外接矩形或椭圆做命中。
pub fn glyph_polygon(glyph: ShapeGlyph, rect: Rect) -> Vec<Pos2> {
    let c = rect.center();
    let r = rect.size() * 0.5;
    match glyph {
        ShapeGlyph::Polygon { sides, rot, skew } => match skew {
            1 => vec![
                pos2(rect.left() + rect.width() * 0.2, rect.top()),
                pos2(rect.right(), rect.top()),
                pos2(rect.left() + rect.width() * 0.8, rect.bottom()),
                pos2(rect.left(), rect.bottom()),
            ],
            2 => vec![
                pos2(rect.left() + rect.width() * 0.22, rect.top()),
                pos2(rect.right() - rect.width() * 0.22, rect.top()),
                pos2(rect.right(), rect.bottom()),
                pos2(rect.left(), rect.bottom()),
            ],
            3 => vec![
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
            ],
            4 => vec![
                rect.left_bottom(),
                rect.right_bottom(),
                pos2(c.x, rect.top()),
            ],
            _ => regular(c, r, sides, rot as f32),
        },
        ShapeGlyph::Star { points, inner, rot } => star(c, r, points, inner as f32, rot as f32),
        ShapeGlyph::Gear { teeth, inner } => gear(c, r, teeth, inner as f32),
        ShapeGlyph::Heart => norm(rect, HEART),
        ShapeGlyph::Moon => norm(rect, MOON),
        ShapeGlyph::Drop => norm(rect, DROP),
        ShapeGlyph::Shield => norm(rect, SHIELD),
        ShapeGlyph::Lightning => norm(rect, LIGHTNING),
        ShapeGlyph::Cross => norm(rect, CROSS),
        ShapeGlyph::Plus => norm(rect, PLUS),
        ShapeGlyph::Chevron => norm(rect, CHEVRON),
        ShapeGlyph::Crown => norm(rect, CROWN),
        ShapeGlyph::Wave => norm(rect, WAVE),
        ShapeGlyph::SWave => Vec::new(),
        ShapeGlyph::Cloud => norm(rect, CLOUD),
        ShapeGlyph::Pie { half } => {
            let mut pts = vec![pos2(c.x, c.y)];
            let (a0, a1) = if half { (0.0, std::f32::consts::PI) } else { (0.0, std::f32::consts::FRAC_PI_2) };
            let steps = 16;
            for i in 0..=steps {
                let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                pts.push(pos2(c.x + r.x * a.cos(), c.y + r.y * a.sin()));
            }
            pts
        }
        ShapeGlyph::Tag => vec![
            rect.left_top(),
            pos2(rect.right(), c.y),
            rect.left_bottom(),
        ],
        ShapeGlyph::PentagonDown => norm(rect, PENTAGON_DOWN),
        ShapeGlyph::ArrowRight => norm(rect, ARROW_RIGHT),
        ShapeGlyph::UmlAggregation | ShapeGlyph::UmlComposition | ShapeGlyph::UmlDecision
        | ShapeGlyph::UmlChoice | ShapeGlyph::UmlMerge => {
            norm(rect, &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)])
        }
        ShapeGlyph::UmlGeneralization => norm(rect, &[(0.5, 0.0), (1.0, 0.9), (0.0, 0.9)]),
        ShapeGlyph::UmlSendSignal => norm(rect, &[
            (0.0, 0.0), (0.68, 0.0), (1.0, 0.5), (0.68, 1.0), (0.0, 1.0),
        ]),
        ShapeGlyph::UmlAcceptEvent => norm(rect, &[
            (0.0, 0.0), (1.0, 0.0), (0.68, 0.5), (1.0, 1.0), (0.0, 1.0),
        ]),
        ShapeGlyph::UmlNote => vec![
            rect.left_top(),
            pos2(rect.right() - rect.width().min(rect.height()) * 0.24, rect.top()),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ],
        ShapeGlyph::Cylinder | ShapeGlyph::CylinderH | ShapeGlyph::CurvedSides
        | ShapeGlyph::CircleTail | ShapeGlyph::Tape | ShapeGlyph::Predefined
        | ShapeGlyph::Subprocess | ShapeGlyph::Person | ShapeGlyph::PersonRound
        | ShapeGlyph::YesOval | ShapeGlyph::DoubleLine | ShapeGlyph::DocLines
        | ShapeGlyph::Arc | ShapeGlyph::Brace { .. }
        | ShapeGlyph::UmlClass | ShapeGlyph::UmlInterface | ShapeGlyph::UmlEnum
        | ShapeGlyph::UmlPackage | ShapeGlyph::UmlComponent | ShapeGlyph::UmlNode
        | ShapeGlyph::UmlDependency | ShapeGlyph::UmlActor | ShapeGlyph::UmlLifeline
        | ShapeGlyph::UmlActivation | ShapeGlyph::UmlMessage | ShapeGlyph::UmlUseCase
        | ShapeGlyph::UmlStart | ShapeGlyph::UmlEnd | ShapeGlyph::UmlFork
        | ShapeGlyph::UmlSwimlane | ShapeGlyph::UmlPool | ShapeGlyph::UmlJoin
        | ShapeGlyph::UmlSystemBoundary => Vec::new(),
        _ => Vec::new(),
    }
}

/// 是否按多边形做命中（而不是外接矩形/椭圆）。
pub fn glyph_is_polygon(glyph: ShapeGlyph) -> bool {
    !matches!(
        glyph,
        ShapeGlyph::Rect { .. }
            | ShapeGlyph::Ellipse { .. }
            | ShapeGlyph::Flower { .. }
            | ShapeGlyph::DoubleRect { .. }
            | ShapeGlyph::Grid { .. }
            | ShapeGlyph::SWave
            | ShapeGlyph::Callout { .. }
            | ShapeGlyph::UmlClass | ShapeGlyph::UmlInterface | ShapeGlyph::UmlEnum
            | ShapeGlyph::UmlPackage | ShapeGlyph::UmlComponent | ShapeGlyph::UmlNode
            | ShapeGlyph::UmlDependency | ShapeGlyph::UmlActor | ShapeGlyph::UmlLifeline
            | ShapeGlyph::UmlActivation | ShapeGlyph::UmlMessage | ShapeGlyph::UmlUseCase
            | ShapeGlyph::UmlStart | ShapeGlyph::UmlEnd | ShapeGlyph::UmlFork
            | ShapeGlyph::UmlSwimlane | ShapeGlyph::UmlPool
            | ShapeGlyph::UmlState | ShapeGlyph::UmlHistory | ShapeGlyph::UmlDeepHistory
            | ShapeGlyph::UmlBoundary | ShapeGlyph::UmlControl | ShapeGlyph::UmlEntity
            | ShapeGlyph::UmlDestroy | ShapeGlyph::UmlSelfMessage | ShapeGlyph::UmlPort
            | ShapeGlyph::UmlProvidedInterface | ShapeGlyph::UmlRequiredInterface
            | ShapeGlyph::UmlArtifact | ShapeGlyph::UmlDevice | ShapeGlyph::UmlExecutionEnv
            | ShapeGlyph::UmlInstance | ShapeGlyph::UmlDatatype | ShapeGlyph::UmlSignal
            | ShapeGlyph::UmlObject | ShapeGlyph::UmlInterrupt
            | ShapeGlyph::UmlJoin | ShapeGlyph::UmlSystemBoundary
    )
}

/// 统一绘制：侧栏图标与画布节点共用。
pub fn paint_glyph(painter: &egui::Painter, rect: Rect, glyph: ShapeGlyph, stroke: Stroke, fill: Color32) {
    let c = rect.center();
    let r = rect.size() * 0.5;
    let line = |a, b| painter.line_segment([a, b], stroke);
    match glyph {
        ShapeGlyph::Rect { round } => {
            let radius = r.x.min(r.y) * (round as f32 / 100.0);
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Ellipse { ring, heavy } => {
            let s = if heavy {
                Stroke::new(stroke.width * 2.2, stroke.color)
            } else {
                stroke
            };
            painter.add(egui::Shape::ellipse_filled(c, r, fill));
            painter.add(egui::Shape::ellipse_stroke(c, r, s));
            if ring {
                painter.add(egui::Shape::ellipse_stroke(c, r * 0.66, s));
            }
        }
        ShapeGlyph::Polygon { .. } => {
            poly_path(painter, glyph_polygon(glyph, rect), stroke, fill);
        }
        ShapeGlyph::Star { points, inner, rot } => {
            poly_path(painter, star(c, r, points, inner as f32, rot as f32), stroke, fill);
        }
        ShapeGlyph::Gear { teeth, inner } => {
            poly_path(painter, gear(c, r, teeth, inner as f32), stroke, fill);
        }
        ShapeGlyph::Flower { petals } => {
            let n = petals.max(3) as usize;
            let pr = r.x.min(r.y) * 0.52;
            let orbit = r.x.min(r.y) - pr;
            for i in 0..n {
                let a = i as f32 * TAU / n as f32;
                let pc = pos2(c.x + orbit * a.cos(), c.y + orbit * a.sin());
                painter.add(egui::Shape::circle_filled(pc, pr, fill));
                painter.add(egui::Shape::circle_stroke(pc, pr, stroke));
            }
            painter.add(egui::Shape::circle_filled(c, pr * 0.9, fill));
            painter.add(egui::Shape::circle_stroke(c, pr * 0.9, stroke));
        }
        ShapeGlyph::Heart => poly_path(painter, norm(rect, HEART), stroke, fill),
        ShapeGlyph::Moon => poly_path(painter, norm(rect, MOON), stroke, fill),
        ShapeGlyph::Drop => poly_path(painter, norm(rect, DROP), stroke, fill),
        ShapeGlyph::Shield => poly_path(painter, norm(rect, SHIELD), stroke, fill),
        ShapeGlyph::Lightning => poly_path(painter, norm(rect, LIGHTNING), stroke, fill),
        ShapeGlyph::Cross => poly_path(painter, norm(rect, CROSS), stroke, fill),
        ShapeGlyph::Plus => poly_path(painter, norm(rect, PLUS), stroke, fill),
        ShapeGlyph::Chevron => poly_path(painter, norm(rect, CHEVRON), stroke, fill),
        ShapeGlyph::Crown => poly_path(painter, norm(rect, CROWN), stroke, fill),
        ShapeGlyph::Wave => poly_path(painter, norm(rect, WAVE), stroke, fill),
        ShapeGlyph::SWave => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.0;
                    let x = rect.left() + rect.width() * t;
                    let y = c.y + r.y * 0.55 * (t * TAU).sin();
                    pos2(x, y)
                })
                .collect();
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
        ShapeGlyph::Cloud => poly_path(painter, norm(rect, CLOUD), stroke, fill),
        ShapeGlyph::Callout { round } => {
            if round {
                let ec = rect.center_top() + vec2(0.0, rect.height() * 0.58);
                let er = vec2(r.x, rect.height() * 0.38);
                painter.add(egui::Shape::ellipse_filled(ec, er, fill));
                painter.add(egui::Shape::ellipse_stroke(ec, er, stroke));
                let tip = pos2(rect.left() + rect.width() * 0.28, rect.bottom() - rect.height() * 0.16);
                poly_path(painter, vec![tip, tip + vec2(rect.width() * 0.16, rect.height() * 0.16), tip + vec2(rect.width() * 0.02, rect.height() * 0.14)], stroke, fill);
            } else {
                let body = Rect::from_min_max(rect.left_top(), pos2(rect.right(), rect.bottom() - rect.height() * 0.2));
                let radius = body.height() * 0.22;
                painter.rect_filled(body, radius, fill);
                painter.rect_stroke(body, radius, stroke, egui::StrokeKind::Inside);
                let tip = pos2(rect.left() + rect.width() * 0.24, body.bottom());
                poly_path(painter, vec![tip, tip + vec2(rect.width() * 0.18, 0.0), tip + vec2(rect.width() * 0.04, rect.height() * 0.2)], stroke, fill);
            }
        }
        ShapeGlyph::DoubleRect { round } => {
            let radius = r.x.min(r.y) * (round as f32 / 100.0);
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
            let inner = rect.shrink(rect.width().min(rect.height()) * 0.14);
            painter.rect_stroke(inner, radius * 0.6, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Grid { kind } => {
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let clip = rect.shrink(2.0);
            match kind {
                0 => {
                    // 菱形网格
                    let step = clip.height() / 3.0;
                    let mut x = clip.left();
                    while x < clip.right() + step {
                        painter.line_segment([pos2(x, clip.top()), pos2(x + clip.height(), clip.bottom())], stroke);
                        painter.line_segment([pos2(x, clip.bottom()), pos2(x + clip.height(), clip.top())], stroke);
                        x += step;
                    }
                }
                _ => {
                    // 六边形网格（近似：交错竖线 + 斜线）
                    let step = clip.width() / 4.0;
                    let mut x = clip.left();
                    while x <= clip.right() {
                        painter.line_segment([pos2(x, clip.top()), pos2(x, clip.bottom())], stroke);
                        x += step;
                    }
                    for y in [clip.top() + clip.height() * 0.33, clip.top() + clip.height() * 0.66] {
                        painter.line_segment([pos2(clip.left(), y), pos2(clip.right(), y)], stroke);
                    }
                }
            }
        }
        ShapeGlyph::Pie { half } => {
            poly_path(painter, glyph_polygon(glyph, rect), stroke, fill);
            if half {
                line(pos2(rect.left(), c.y), pos2(rect.right(), c.y));
            } else {
                line(pos2(c.x, c.y), pos2(rect.right(), c.y));
                line(pos2(c.x, c.y), pos2(c.x, rect.bottom()));
            }
        }
        ShapeGlyph::Note => {
            let fold = 14.0_f32.min(rect.width() * 0.25);
            let pts = vec![
                rect.left_top(),
                pos2(rect.right() - fold, rect.top()),
                pos2(rect.right(), rect.top() + fold),
                rect.right_bottom(),
                rect.left_bottom(),
            ];
            poly_path(painter, pts, stroke, fill);
            line(pos2(rect.right() - fold, rect.top()), pos2(rect.right() - fold, rect.top() + fold));
            line(pos2(rect.right() - fold, rect.top() + fold), pos2(rect.right(), rect.top() + fold));
        }
        ShapeGlyph::Tape => {
            // 顶边平直，底边由多个凹弧组成。
            let mut pts = vec![rect.left_top(), rect.right_top(), rect.right_bottom()];
            let segs = 4;
            let seg_w = rect.width() / segs as f32;
            for i in (0..segs).rev() {
                let x0 = rect.left() + seg_w * i as f32;
                let hump = rect.bottom() - rect.height() * 0.18;
                pts.push(pos2(x0 + seg_w * 0.5, hump));
                pts.push(pos2(x0, rect.bottom()));
            }
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::Predefined => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let inset = rect.width() * 0.16;
            line(pos2(rect.left() + inset, rect.top()), pos2(rect.left() + inset, rect.bottom()));
            line(pos2(rect.right() - inset, rect.top()), pos2(rect.right() - inset, rect.bottom()));
        }
        ShapeGlyph::Subprocess => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let bar = rect.width() * 0.1;
            let inner = rect.shrink2(vec2(bar, 0.0));
            painter.rect_stroke(inner, 0.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::Person => {
            let h = rect.height();
            let head = pos2(c.x, rect.top() + h * 0.12);
            painter.add(egui::Shape::circle_stroke(head, h * 0.08, stroke));
            line(pos2(c.x, rect.top() + h * 0.2), pos2(c.x, rect.top() + h * 0.55));
            line(pos2(rect.left() + rect.width() * 0.28, rect.top() + h * 0.32), pos2(rect.right() - rect.width() * 0.28, rect.top() + h * 0.32));
            line(pos2(c.x, rect.top() + h * 0.55), pos2(rect.left() + rect.width() * 0.3, rect.bottom()));
            line(pos2(c.x, rect.top() + h * 0.55), pos2(rect.right() - rect.width() * 0.3, rect.bottom()));
        }
        ShapeGlyph::PersonRound => {
            let h = rect.height();
            let head = pos2(c.x, rect.top() + h * 0.16);
            painter.add(egui::Shape::circle_filled(head, h * 0.12, fill));
            painter.add(egui::Shape::circle_stroke(head, h * 0.12, stroke));
            let body = Rect::from_min_max(
                pos2(c.x - rect.width() * 0.22, rect.top() + h * 0.34),
                pos2(c.x + rect.width() * 0.22, rect.bottom()),
            );
            painter.rect_filled(body, body.width() * 0.35, fill);
            painter.rect_stroke(body, body.width() * 0.35, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::YesOval => {
            painter.add(egui::Shape::ellipse_filled(c, r, fill));
            painter.add(egui::Shape::ellipse_stroke(c, r, stroke));
            painter.text(c, egui::Align2::CENTER_CENTER, "Yes", egui::FontId::proportional((rect.height() * 0.34).max(8.0)), stroke.color);
        }
        ShapeGlyph::Cylinder => paint_cylinder(painter, rect, stroke, fill, false),
        ShapeGlyph::CylinderH => paint_cylinder(painter, rect, stroke, fill, true),
        ShapeGlyph::CurvedSides => {
            let mut pts = Vec::new();
            let steps = 12;
            // 左边内凹
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let y = rect.top() + rect.height() * t;
                let x = rect.left() + rect.width() * 0.14 * (t * std::f32::consts::PI).sin();
                pts.push(pos2(x, y));
            }
            // 右边内凹
            for i in (0..=steps).rev() {
                let t = i as f32 / steps as f32;
                let y = rect.top() + rect.height() * t;
                let x = rect.right() - rect.width() * 0.14 * (t * std::f32::consts::PI).sin();
                pts.push(pos2(x, y));
            }
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::CircleTail => {
            let ec = pos2(c.x, c.y - rect.height() * 0.08);
            let er = vec2(rect.width() * 0.42, rect.height() * 0.42);
            painter.add(egui::Shape::ellipse_filled(ec, er, fill));
            painter.add(egui::Shape::ellipse_stroke(ec, er, stroke));
            line(pos2(ec.x + er.x * 0.7, ec.y + er.y * 0.7), pos2(rect.right(), rect.bottom()));
            line(pos2(rect.right(), rect.bottom()), pos2(rect.left() + rect.width() * 0.55, rect.bottom()));
        }
        ShapeGlyph::Tag => poly_path(painter, glyph_polygon(glyph, rect), stroke, fill),
        ShapeGlyph::DoubleLine => {
            let y1 = rect.top() + rect.height() * 0.38;
            let y2 = rect.top() + rect.height() * 0.62;
            line(pos2(rect.left(), y1), pos2(rect.right(), y1));
            line(pos2(rect.left(), y2), pos2(rect.right(), y2));
        }
        ShapeGlyph::PentagonDown => poly_path(painter, norm(rect, PENTAGON_DOWN), stroke, fill),
        ShapeGlyph::ArrowRight => poly_path(painter, norm(rect, ARROW_RIGHT), stroke, fill),
        ShapeGlyph::DocLines => {
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            let left = rect.left() + rect.width() * 0.12;
            let mut y = rect.top() + rect.height() * 0.16;
            let gap = rect.height() * 0.13;
            while y < rect.bottom() - rect.height() * 0.1 {
                let w = rect.width() * if y < rect.top() + rect.height() * 0.3 { 0.5 } else { 0.72 };
                line(pos2(left, y), pos2(left + w, y));
                y += gap;
            }
        }
        ShapeGlyph::Arc => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = std::f32::consts::PI - std::f32::consts::PI * i as f32 / 20.0;
                    pos2(c.x + r.x * a.cos(), rect.bottom() - r.y * 0.15 - r.y * a.sin())
                })
                .collect();
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
        ShapeGlyph::Brace { left } => {
            let pts = if left { norm(rect, BRACE_LEFT) } else { norm(rect, BRACE_RIGHT) };
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
        }
        // —— UML 图形符号 ——
        ShapeGlyph::UmlClass | ShapeGlyph::UmlEnum => {
            // 三段框：顶部标题栏 + 属性栏 + 操作栏。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let h = rect.height();
            let y1 = rect.top() + h * 0.30;
            let y2 = rect.top() + h * 0.66;
            line(pos2(rect.left(), y1), pos2(rect.right(), y1));
            line(pos2(rect.left(), y2), pos2(rect.right(), y2));
            if matches!(glyph, ShapeGlyph::UmlEnum) {
                // «enum» 标记：顶部栏画一个小标签块示意。
                let tag = Rect::from_min_max(
                    pos2(rect.left() + 4.0, rect.top() + 3.0),
                    pos2(rect.left() + rect.width() * 0.32, y1 - 2.0),
                );
                painter.rect_stroke(tag, 2.0, stroke, egui::StrokeKind::Inside);
            }
        }
        ShapeGlyph::UmlInterface => {
            // 棒棒糖：小圆在上、短杆向下。
            let circle_c = pos2(c.x, c.y - rect.height() * 0.12);
            let cr = rect.width().min(rect.height()) * 0.20;
            painter.add(egui::Shape::circle_filled(circle_c, cr, fill));
            painter.add(egui::Shape::circle_stroke(circle_c, cr, stroke));
            line(pos2(c.x, circle_c.y + cr), pos2(c.x, rect.bottom() - 2.0));
        }
        ShapeGlyph::UmlPackage => {
            // 包：主矩形 + 左上角标签页。
            let body = Rect::from_min_max(
                pos2(rect.left(), rect.top() + rect.height() * 0.22),
                rect.max,
            );
            painter.rect_filled(body, 2.0, fill);
            painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
            let tab = Rect::from_min_max(
                pos2(rect.left(), rect.top()),
                pos2(rect.left() + rect.width() * 0.42, rect.top() + rect.height() * 0.24),
            );
            painter.rect_filled(tab, 2.0, fill);
            painter.rect_stroke(tab, 2.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::UmlComponent => {
            // 组件：矩形 + 左侧两个小凸耳 + 右侧两个小凸耳。
            let inset = rect.width() * 0.10;
            let body = Rect::from_min_max(
                pos2(rect.left() + inset, rect.top()),
                pos2(rect.right() - inset, rect.bottom()),
            );
            painter.rect_filled(body, 2.0, fill);
            painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
            let ear = rect.height() * 0.18;
            let lx = rect.left() + inset;
            let rx = rect.right() - inset;
            for &ey in &[rect.top() + rect.height() * 0.28, rect.top() + rect.height() * 0.62] {
                line(pos2(lx, ey), pos2(lx - ear * 0.6, ey));
                line(pos2(lx - ear * 0.6, ey), pos2(lx - ear * 0.6, ey + ear));
                line(pos2(lx - ear * 0.6, ey + ear), pos2(lx, ey + ear));
                line(pos2(rx, ey), pos2(rx + ear * 0.6, ey));
                line(pos2(rx + ear * 0.6, ey), pos2(rx + ear * 0.6, ey + ear));
                line(pos2(rx + ear * 0.6, ey + ear), pos2(rx, ey + ear));
            }
        }
        ShapeGlyph::UmlNode => {
            // 部署节点：等距立方体（顶面菱形 + 两个侧面）。
            let top = vec![
                pos2(c.x, rect.top()),
                pos2(rect.right(), rect.top() + rect.height() * 0.20),
                pos2(c.x, rect.top() + rect.height() * 0.38),
                pos2(rect.left(), rect.top() + rect.height() * 0.20),
            ];
            poly_path(painter, top, stroke, fill);
            let body = vec![
                pos2(rect.left(), rect.top() + rect.height() * 0.20),
                pos2(c.x, rect.top() + rect.height() * 0.38),
                pos2(c.x, rect.bottom()),
                pos2(rect.left(), rect.bottom() - rect.height() * 0.20),
            ];
            poly_path(painter, body, stroke, fill);
            let right = vec![
                pos2(c.x, rect.top() + rect.height() * 0.38),
                pos2(rect.right(), rect.top() + rect.height() * 0.20),
                pos2(rect.right(), rect.bottom() - rect.height() * 0.20),
                pos2(c.x, rect.bottom()),
            ];
            poly_path(painter, right, stroke, shade(fill, -0.12));
        }
        ShapeGlyph::UmlAggregation | ShapeGlyph::UmlComposition => {
            // 菱形：聚合空心、组合实心。
            let diamond = norm(rect, &[
                (0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5),
            ]);
            if matches!(glyph, ShapeGlyph::UmlComposition) {
                poly_path(painter, diamond, stroke, stroke.color);
            } else {
                poly_path(painter, diamond, stroke, fill);
            }
        }
        ShapeGlyph::UmlGeneralization => {
            // 泛化：空心三角箭头。
            let tri = norm(rect, &[(0.5, 0.0), (1.0, 0.9), (0.0, 0.9)]);
            poly_path(painter, tri, stroke, fill);
        }
        ShapeGlyph::UmlDependency => {
            // 依赖：虚线 + 开放箭头。
            let y = c.y;
            let mut x = rect.left() + 2.0;
            while x < rect.right() - 2.0 {
                line(pos2(x, y), pos2((x + 7.0).min(rect.right() - 2.0), y));
                x += 11.0;
            }
            let tip = rect.right() - 2.0;
            line(pos2(tip, y), pos2(tip - rect.width() * 0.14, y - rect.height() * 0.14));
            line(pos2(tip, y), pos2(tip - rect.width() * 0.14, y + rect.height() * 0.14));
        }
        ShapeGlyph::UmlActor => {
            // 参与者：火柴人（头 + 身体 + 两臂 + 两腿）。
            let head = pos2(c.x, rect.top() + rect.height() * 0.18);
            let hr = rect.height() * 0.12;
            painter.add(egui::Shape::circle_stroke(head, hr, stroke));
            let body_top = head.y + hr;
            let body_bottom = rect.top() + rect.height() * 0.66;
            line(pos2(c.x, body_top), pos2(c.x, body_bottom));
            line(
                pos2(rect.left() + rect.width() * 0.18, rect.top() + rect.height() * 0.42),
                pos2(rect.right() - rect.width() * 0.18, rect.top() + rect.height() * 0.42),
            );
            line(pos2(c.x, body_bottom), pos2(rect.left() + rect.width() * 0.22, rect.bottom()));
            line(pos2(c.x, body_bottom), pos2(rect.right() - rect.width() * 0.22, rect.bottom()));
        }
        ShapeGlyph::UmlLifeline => {
            // 生命线：顶部小矩形 + 向下虚线。
            let box_r = Rect::from_center_size(
                pos2(c.x, rect.top() + rect.height() * 0.14),
                vec2(rect.width() * 0.52, rect.height() * 0.22),
            );
            painter.rect_filled(box_r, 2.0, fill);
            painter.rect_stroke(box_r, 2.0, stroke, egui::StrokeKind::Inside);
            let mut y = box_r.bottom() + 4.0;
            while y < rect.bottom() - 2.0 {
                line(pos2(c.x, y), pos2(c.x, (y + 5.0).min(rect.bottom() - 2.0)));
                y += 10.0;
            }
        }
        ShapeGlyph::UmlActivation => {
            // 激活条：细长填充矩形。
            let inset = rect.width() * 0.36;
            let bar = Rect::from_min_max(
                pos2(rect.left() + inset, rect.top()),
                pos2(rect.right() - inset, rect.bottom()),
            );
            painter.rect_filled(bar, 1.0, fill);
            painter.rect_stroke(bar, 1.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::UmlMessage => {
            // 消息：水平实线 + 实心箭头。
            let y = c.y;
            let tip = rect.right() - 2.0;
            line(pos2(rect.left() + 2.0, y), pos2(tip, y));
            let pts = [
                pos2(tip, y),
                pos2(tip - rect.width() * 0.16, y - rect.height() * 0.18),
                pos2(tip - rect.width() * 0.16, y + rect.height() * 0.18),
            ];
            painter.add(egui::Shape::convex_polygon(pts.to_vec(), stroke.color, Stroke::NONE));
        }
        ShapeGlyph::UmlUseCase => {
            // 用例：椭圆。
            painter.add(egui::Shape::ellipse_filled(c, r * 0.92, fill));
            painter.add(egui::Shape::ellipse_stroke(c, r * 0.92, stroke));
        }
        ShapeGlyph::UmlStart => {
            // 起始节点：实心圆。
            let rr = rect.width().min(rect.height()) * 0.30;
            painter.add(egui::Shape::circle_filled(c, rr, stroke.color));
        }
        ShapeGlyph::UmlEnd => {
            // 终止节点：同心双圆。
            let outer = rect.width().min(rect.height()) * 0.32;
            painter.add(egui::Shape::circle_stroke(c, outer, stroke));
            painter.add(egui::Shape::circle_filled(c, outer * 0.55, stroke.color));
        }
        ShapeGlyph::UmlDecision => {
            // 判断：菱形。
            let diamond = norm(rect, &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]);
            poly_path(painter, diamond, stroke, fill);
        }
        ShapeGlyph::UmlFork => {
            // 分叉 / 汇合：实心横条。
            let bar = Rect::from_min_max(
                pos2(rect.left(), c.y - rect.height() * 0.09),
                pos2(rect.right(), c.y + rect.height() * 0.09),
            );
            painter.rect_filled(bar, 0.0, stroke.color);
        }
        ShapeGlyph::UmlNote => {
            // 注记：卷角便签。
            let fold = rect.width().min(rect.height()) * 0.24;
            let body = vec![
                pos2(rect.left(), rect.top()),
                pos2(rect.right() - fold, rect.top()),
                pos2(rect.right(), rect.top() + fold),
                pos2(rect.right(), rect.bottom()),
                pos2(rect.left(), rect.bottom()),
            ];
            poly_path(painter, body, stroke, fill);
            line(pos2(rect.right() - fold, rect.top()), pos2(rect.right() - fold, rect.top() + fold));
            line(pos2(rect.right() - fold, rect.top() + fold), pos2(rect.right(), rect.top() + fold));
        }
        ShapeGlyph::UmlSwimlane => {
            // 泳道：矩形 + 一条竖向分隔线（左侧为标题栏）。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let x = rect.left() + rect.width() * 0.26;
            line(pos2(x, rect.top()), pos2(x, rect.bottom()));
        }
        ShapeGlyph::UmlPool => {
            // 池：矩形 + 左侧窄标题栏。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let head = Rect::from_min_max(
                rect.min,
                pos2(rect.left() + rect.width() * 0.16, rect.bottom()),
            );
            painter.rect_stroke(head, 2.0, stroke, egui::StrokeKind::Inside);
        }
        // —— UML 补充符号 ——
        ShapeGlyph::UmlState => {
            // 状态：圆角矩形 + 顶部状态名栏。
            painter.rect_filled(rect, 6.0, fill);
            painter.rect_stroke(rect, 6.0, stroke, egui::StrokeKind::Inside);
            let y = rect.top() + rect.height() * 0.30;
            line(pos2(rect.left(), y), pos2(rect.right(), y));
        }
        ShapeGlyph::UmlChoice => {
            // 选择节点（ChoiceNode，UML 2.5.1 §15）：纯菱形，与 Decision 同形；
            // 语义区别（动态选择 / 静态分支）靠标签与出边 guard，图形上不带叉。
            let d = norm(rect, &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]);
            poly_path(painter, d, stroke, fill);
        }
        ShapeGlyph::UmlHistory | ShapeGlyph::UmlDeepHistory => {
            // 历史状态：圆 + H（深历史带 *）。
            let rr = rect.width().min(rect.height()) * 0.34;
            painter.add(egui::Shape::circle_filled(c, rr, fill));
            painter.add(egui::Shape::circle_stroke(c, rr, stroke));
            let fs = (rr * 1.15).max(7.0);
            painter.text(c, egui::Align2::CENTER_CENTER, "H", egui::FontId::proportional(fs), stroke.color);
            if matches!(glyph, ShapeGlyph::UmlDeepHistory) {
                painter.text(
                    c + vec2(rr * 0.55, -rr * 0.5),
                    egui::Align2::CENTER_CENTER,
                    "*",
                    egui::FontId::proportional(fs * 0.8),
                    stroke.color,
                );
            }
        }
        ShapeGlyph::UmlBoundary => {
            // 边界对象：圆 + 左侧半圆弧（竖线分隔）。
            let rr = rect.width().min(rect.height()) * 0.28;
            let cc = c + vec2(rr * 0.3, 0.0);
            painter.add(egui::Shape::circle_filled(cc, rr, fill));
            painter.add(egui::Shape::circle_stroke(cc, rr, stroke));
            line(pos2(cc.x - rr, rect.top()), pos2(cc.x - rr, rect.bottom()));
        }
        ShapeGlyph::UmlControl => {
            // 控制对象：圆 + 中心小箭头。
            let rr = rect.width().min(rect.height()) * 0.30;
            painter.add(egui::Shape::circle_filled(c, rr, fill));
            painter.add(egui::Shape::circle_stroke(c, rr, stroke));
            let s = rr * 0.55;
            let tip = c.x + s;
            line(pos2(c.x - s, c.y), pos2(tip, c.y));
            line(pos2(tip, c.y), pos2(tip - s * 0.5, c.y - s * 0.4));
            line(pos2(tip, c.y), pos2(tip - s * 0.5, c.y + s * 0.4));
        }
        ShapeGlyph::UmlEntity => {
            // 实体对象：圆 + 双下划线。
            let rr = rect.width().min(rect.height()) * 0.28;
            let cc = pos2(c.x, c.y - rect.height() * 0.06);
            painter.add(egui::Shape::circle_filled(cc, rr, fill));
            painter.add(egui::Shape::circle_stroke(cc, rr, stroke));
            for dy in [0.0, 4.0] {
                line(
                    pos2(c.x - rr, cc.y + rr + 1.0 + dy),
                    pos2(c.x + rr, cc.y + rr + 1.0 + dy),
                );
            }
        }
        ShapeGlyph::UmlDestroy => {
            // 流终止节点（FlowFinalNode，UML 2.5.1 §15）：圆圈内带 X，只结束当前路径。
            // 裸 X 不是标准符号；标准画法必须有外圆。
            let rr = rect.width().min(rect.height()) * 0.32;
            painter.add(egui::Shape::circle_filled(c, rr, fill));
            painter.add(egui::Shape::circle_stroke(c, rr, stroke));
            let s = rr * 0.55;
            painter.line_segment([pos2(c.x - s, c.y - s), pos2(c.x + s, c.y + s)], stroke);
            painter.line_segment([pos2(c.x + s, c.y - s), pos2(c.x - s, c.y + s)], stroke);
        }
        ShapeGlyph::UmlSelfMessage => {
            // 自调用消息：竖直生命线 + 右凸回环箭头。
            let x0 = rect.left() + rect.width() * 0.30;
            line(pos2(x0, rect.top()), pos2(x0, rect.bottom()));
            let top = rect.top() + rect.height() * 0.24;
            let bot = rect.top() + rect.height() * 0.66;
            let xr = rect.right() - rect.width() * 0.12;
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: vec![pos2(x0, top), pos2(xr, top), pos2(xr, bot), pos2(x0, bot)],
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
            line(pos2(x0, bot), pos2(x0 + 6.0, bot - 4.0));
            line(pos2(x0, bot), pos2(x0 + 6.0, bot + 4.0));
        }
        ShapeGlyph::UmlPort => {
            // 端口：小方块 + 中心圆点。
            let box_r = rect.shrink(rect.width().min(rect.height()) * 0.18);
            painter.rect_filled(box_r, 1.0, fill);
            painter.rect_stroke(box_r, 1.0, stroke, egui::StrokeKind::Inside);
            painter.add(egui::Shape::circle_filled(c, box_r.width().min(box_r.height()) * 0.18, stroke.color));
        }
        ShapeGlyph::UmlProvidedInterface => {
            // 提供接口（棒棒糖）：竖杆 + 顶端圆。
            let cr = rect.width().min(rect.height()) * 0.20;
            let cc = pos2(c.x, rect.top() + cr + 2.0);
            painter.add(egui::Shape::circle_filled(cc, cr, stroke.color));
            line(pos2(c.x, cc.y + cr), pos2(c.x, rect.bottom() - 2.0));
        }
        ShapeGlyph::UmlRequiredInterface => {
            // 需求接口（插座）：竖杆 + 顶端半圆弧（开口朝上）。
            let rr = rect.width().min(rect.height()) * 0.24;
            let arc_c = pos2(c.x, rect.top() + rr + 2.0);
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 16.0; // 下半圆
                    pos2(arc_c.x + rr * a.cos(), arc_c.y + rr * a.sin())
                })
                .collect();
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts,
                closed: false,
                fill: Color32::TRANSPARENT,
                stroke: stroke.into(),
            }));
            line(pos2(c.x, arc_c.y + rr), pos2(c.x, rect.bottom() - 2.0));
        }
        ShapeGlyph::UmlArtifact => {
            // 工件：卷角文档 + 内部 «artifact» 小标记线。
            let fold = rect.width().min(rect.height()) * 0.24;
            let body = vec![
                rect.left_top(),
                pos2(rect.right() - fold, rect.top()),
                pos2(rect.right(), rect.top() + fold),
                rect.right_bottom(),
                rect.left_bottom(),
            ];
            poly_path(painter, body, stroke, fill);
            line(pos2(rect.right() - fold, rect.top()), pos2(rect.right() - fold, rect.top() + fold));
            line(pos2(rect.right() - fold, rect.top() + fold), pos2(rect.right(), rect.top() + fold));
            let ly = c.y + rect.height() * 0.12;
            line(pos2(rect.left() + 6.0, ly), pos2(rect.right() - 6.0, ly));
            line(pos2(rect.left() + 6.0, ly + 6.0), pos2(rect.right() - 18.0, ly + 6.0));
        }
        ShapeGlyph::UmlDevice => {
            // 设备（部署）：等距立方体。
            draw_iso_cube(painter, rect, stroke, fill);
        }
        ShapeGlyph::UmlExecutionEnv => {
            // 执行环境：立方体 + 内缩双线框。
            draw_iso_cube(painter, rect, stroke, fill);
            let inner = rect.shrink(rect.width().min(rect.height()) * 0.16);
            painter.rect_stroke(inner, 2.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::UmlInstance => {
            // 实例：矩形 + 名字下划线（底部双线示意实例名）。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let uy = rect.bottom() - rect.height() * 0.22;
            line(pos2(c.x - rect.width() * 0.24, uy), pos2(c.x + rect.width() * 0.24, uy));
            line(pos2(c.x - rect.width() * 0.24, uy + 4.0), pos2(c.x + rect.width() * 0.24, uy + 4.0));
        }
        ShapeGlyph::UmlDatatype | ShapeGlyph::UmlSignal => {
            // 构造型框（«datatype» / «signal»）：矩形 + 顶部构造型标记栏。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
            let tag_y = rect.top() + rect.height() * 0.32;
            line(pos2(rect.left(), tag_y), pos2(rect.right(), tag_y));
            // 顶部两个 « » 尖括号示意。
            let ty = rect.top() + rect.height() * 0.16;
            let lx = c.x - 10.0;
            let rx = c.x + 10.0;
            line(pos2(lx - 3.0, ty - 3.0), pos2(lx, ty));
            line(pos2(lx, ty), pos2(lx - 3.0, ty + 3.0));
            line(pos2(rx + 3.0, ty - 3.0), pos2(rx, ty));
            line(pos2(rx, ty), pos2(rx + 3.0, ty + 3.0));
            if matches!(glyph, ShapeGlyph::UmlSignal) {
                // signal 右上尖角标记。
                line(pos2(rect.right() - 12.0, rect.top()), pos2(rect.right(), rect.top()));
                line(pos2(rect.right(), rect.top()), pos2(rect.right(), rect.top() + 12.0));
            }
        }
        ShapeGlyph::UmlObject => {
            // 对象节点（活动）：普通矩形。
            painter.rect_filled(rect, 2.0, fill);
            painter.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
        }
        ShapeGlyph::UmlInterrupt => {
            // 接受时间事件（AcceptTimeEventAction，UML 2.5.1 §15）：沙漏。
            // 裸闪电不是标准节点画法；UML 里表示"等待时间点/延时"的是沙漏。
            let pts = norm(rect, &[
                (0.18, 0.08), (0.82, 0.08), (0.52, 0.5), (0.82, 0.92),
                (0.18, 0.92), (0.48, 0.5),
            ]);
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::UmlMerge => {
            // 合并节点（MergeNode）：菱形，与 Decision 同形。
            let d = norm(rect, &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]);
            poly_path(painter, d, stroke, fill);
        }
        ShapeGlyph::UmlJoin => {
            // 汇合节点（JoinNode）：横条，与 Fork 同形。
            let bar = Rect::from_min_max(
                pos2(rect.left(), c.y - rect.height() * 0.09),
                pos2(rect.right(), c.y + rect.height() * 0.09),
            );
            painter.rect_filled(bar, 0.0, stroke.color);
        }
        ShapeGlyph::UmlSendSignal => {
            // 发送信号动作（SendSignalAction）：凸五边形（右侧尖）。
            let pts = norm(rect, &[
                (0.0, 0.0), (0.68, 0.0), (1.0, 0.5), (0.68, 1.0), (0.0, 1.0),
            ]);
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::UmlAcceptEvent => {
            // 接受事件动作（AcceptEventAction）：凹五边形（右侧内凹）。
            let pts = norm(rect, &[
                (0.0, 0.0), (1.0, 0.0), (0.68, 0.5), (1.0, 1.0), (0.0, 1.0),
            ]);
            poly_path(painter, pts, stroke, fill);
        }
        ShapeGlyph::UmlSystemBoundary => {
            // 系统边界（用例图）：矩形框 + 顶部标题栏示意。
            painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
            let head = Rect::from_min_max(
                pos2(rect.left(), rect.top()),
                pos2(rect.right(), rect.top() + rect.height() * 0.14),
            );
            line(pos2(rect.left(), head.bottom()), pos2(rect.right(), head.bottom()));
        }
    }
}

/// 等距立方体（供 UmlDevice / UmlExecutionEnv 复用）。
fn draw_iso_cube(painter: &egui::Painter, rect: Rect, stroke: Stroke, fill: Color32) {
    let c = rect.center();
    let top = vec![
        pos2(c.x, rect.top()),
        pos2(rect.right(), rect.top() + rect.height() * 0.18),
        pos2(c.x, rect.top() + rect.height() * 0.36),
        pos2(rect.left(), rect.top() + rect.height() * 0.18),
    ];
    poly_path(painter, top, stroke, fill);
    let left = vec![
        pos2(rect.left(), rect.top() + rect.height() * 0.18),
        pos2(c.x, rect.top() + rect.height() * 0.36),
        pos2(c.x, rect.bottom()),
        pos2(rect.left(), rect.bottom() - rect.height() * 0.18),
    ];
    poly_path(painter, left, stroke, fill);
    let right = vec![
        pos2(c.x, rect.top() + rect.height() * 0.36),
        pos2(rect.right(), rect.top() + rect.height() * 0.18),
        pos2(rect.right(), rect.bottom() - rect.height() * 0.18),
        pos2(c.x, rect.bottom()),
    ];
    poly_path(painter, right, stroke, shade(fill, -0.12));
}

// 归一化轮廓（0..1，左上为原点）。
const HEART: &[(f32, f32)] = &[
    (0.5, 0.92), (0.12, 0.52), (0.06, 0.32), (0.14, 0.14), (0.34, 0.10), (0.5, 0.28),
    (0.66, 0.10), (0.86, 0.14), (0.94, 0.32), (0.88, 0.52),
];
const MOON: &[(f32, f32)] = &[
    (0.62, 0.06), (0.30, 0.12), (0.10, 0.36), (0.10, 0.64), (0.30, 0.88), (0.62, 0.94),
    (0.44, 0.78), (0.34, 0.5), (0.44, 0.22),
];
const DROP: &[(f32, f32)] = &[
    (0.5, 0.04), (0.72, 0.42), (0.86, 0.66), (0.80, 0.86), (0.5, 0.96), (0.20, 0.86),
    (0.14, 0.66), (0.28, 0.42),
];
const SHIELD: &[(f32, f32)] = &[
    (0.5, 0.04), (0.86, 0.18), (0.82, 0.62), (0.5, 0.96), (0.18, 0.62), (0.14, 0.18),
];
const LIGHTNING: &[(f32, f32)] = &[
    (0.58, 0.02), (0.20, 0.54), (0.46, 0.54), (0.34, 0.98), (0.82, 0.42), (0.54, 0.42),
];
const CROSS: &[(f32, f32)] = &[
    (0.38, 0.06), (0.62, 0.06), (0.62, 0.38), (0.94, 0.38), (0.94, 0.62), (0.62, 0.62),
    (0.62, 0.94), (0.38, 0.94), (0.38, 0.62), (0.06, 0.62), (0.06, 0.38), (0.38, 0.38),
];
const PLUS: &[(f32, f32)] = &[
    (0.40, 0.08), (0.60, 0.08), (0.60, 0.40), (0.92, 0.40), (0.92, 0.60), (0.60, 0.60),
    (0.60, 0.92), (0.40, 0.92), (0.40, 0.60), (0.08, 0.60), (0.08, 0.40), (0.40, 0.40),
];
const CHEVRON: &[(f32, f32)] = &[
    (0.30, 0.06), (0.70, 0.06), (0.94, 0.5), (0.70, 0.94), (0.30, 0.94), (0.54, 0.5),
];
const CROWN: &[(f32, f32)] = &[
    (0.04, 0.30), (0.24, 0.56), (0.5, 0.12), (0.76, 0.56), (0.96, 0.30), (0.86, 0.84),
    (0.14, 0.84),
];
const WAVE: &[(f32, f32)] = &[
    (0.02, 0.30), (0.30, 0.16), (0.52, 0.30), (0.74, 0.44), (0.98, 0.30), (0.98, 0.82),
    (0.74, 0.96), (0.52, 0.82), (0.30, 0.68), (0.02, 0.82),
];
const CLOUD: &[(f32, f32)] = &[
    (0.16, 0.78), (0.06, 0.58), (0.16, 0.38), (0.34, 0.34), (0.42, 0.16), (0.64, 0.12),
    (0.80, 0.28), (0.94, 0.44), (0.90, 0.68), (0.72, 0.82), (0.40, 0.86),
];
const PENTAGON_DOWN: &[(f32, f32)] = &[
    (0.0, 0.0), (1.0, 0.0), (1.0, 0.58), (0.5, 1.0), (0.0, 0.58),
];
const ARROW_RIGHT: &[(f32, f32)] = &[
    (0.0, 0.34), (0.62, 0.34), (0.62, 0.08), (1.0, 0.5), (0.62, 0.92), (0.62, 0.66), (0.0, 0.66),
];
const BRACE_LEFT: &[(f32, f32)] = &[
    (0.9, 0.0), (0.55, 0.0), (0.55, 0.40), (0.35, 0.48), (0.55, 0.56), (0.55, 1.0), (0.9, 1.0),
];
const BRACE_RIGHT: &[(f32, f32)] = &[
    (0.1, 0.0), (0.45, 0.0), (0.45, 0.40), (0.65, 0.48), (0.45, 0.56), (0.45, 1.0), (0.1, 1.0),
];
