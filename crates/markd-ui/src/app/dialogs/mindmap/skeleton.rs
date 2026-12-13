use super::*;
use crate::render::{CircleStyle, MatrixStyle};

/// 选中基础样式时套用的预设：方向、间距，以及各样式特有的默认。
/// 主题配色由用户自己控制，切换骨架不应把用户选好的配色覆盖掉。
pub(crate) fn apply_basic_style_defaults(style: &mut MindStyle, kind: BasicStyle) {
    style.dir = if kind.two_sided() {
        MindDir::Both
    } else {
        MindDir::Right
    };
    style.branch_gap_h = if kind == BasicStyle::TaperLine {
        100.0
    } else {
        50.0
    };
    style.branch_gap_v = if kind == BasicStyle::TaperLine {
        // 锥形分支的一级孩子共用一条锥形主干，间距过大会把同侧分支拉得太散。
        80.0
    } else if kind.two_sided() {
        48.0
    } else {
        34.0
    };
    style.child_gap_h = 28.0;
    style.child_gap_v = if kind == BasicStyle::TaperLine {
        14.0
    } else if kind.two_sided() {
        10.0
    } else {
        20.0
    };
    // 所有基础样式统一走项目曲线算法，默认连线类型设为曲线。
    style.connector = MindConnector::Curve;
    // 切换骨架时恢复默认的自由布局，分支仍可直接拖动。
    style.free_layout = true;
    // 中心主题始终显式加粗。
    style.set_node_bold(0, true);
    // 锥形分支默认由粗渐细，其它基础样式先保持等宽。
    style.line_taper = kind == BasicStyle::TaperLine || kind == BasicStyle::Card;
    if kind == BasicStyle::Card {
        // 实心卡片参考配置：指定中心底色、3px 连线、第一个连线类型。
        style.fill = Some(egui::Color32::from_rgb(0xC7, 0x65, 0x4E));
        style.line_width = 3.0;
        style.connector = MindConnector::Curve;
    }
}

/// 骨架画廊分组：家族名 + (骨架, 方向, 卡片名)。
pub(crate) const SKELETON_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 11] = [
    (
        "基础思维导图",
        &[
            (
                MindSkeleton::Basic(BasicStyle::Card),
                MindDir::Both,
                "实心卡片",
            ),
            (
                MindSkeleton::Basic(BasicStyle::TaperLine),
                MindDir::Both,
                "锥形分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::RoundRule),
                MindDir::Both,
                "圆角托线",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SharpRule),
                MindDir::Both,
                "斜线托线",
            ),
            (
                MindSkeleton::Basic(BasicStyle::HollowCards),
                MindDir::Both,
                "空心线框",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SketchEllipse),
                MindDir::Both,
                "手绘椭圆",
            ),
        ],
    ),
    (
        "逻辑图",
        &[
            (
                MindSkeleton::Basic(BasicStyle::SpineRight),
                MindDir::Right,
                "主干分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::LongLine),
                MindDir::Right,
                "长线托线",
            ),
            (
                MindSkeleton::Basic(BasicStyle::CapsuleRight),
                MindDir::Right,
                "胶囊分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::CardRight),
                MindDir::Right,
                "向右卡片",
            ),
            (
                MindSkeleton::Basic(BasicStyle::BrushRight),
                MindDir::Right,
                "笔刷",
            ),
            (
                MindSkeleton::Basic(BasicStyle::HatchRight),
                MindDir::Right,
                "排线",
            ),
        ],
    ),
    (
        "括号图",
        &[
            (
                MindSkeleton::Bracket(BracketStyle::Card),
                MindDir::Right,
                "卡片",
            ),
            (
                MindSkeleton::Bracket(BracketStyle::Text),
                MindDir::Right,
                "文字",
            ),
            (
                MindSkeleton::Bracket(BracketStyle::Sketch),
                MindDir::Right,
                "手绘",
            ),
        ],
    ),
    (
        "树形图",
        &[
            (MindSkeleton::TreeRight, MindDir::Right, "向右"),
            (MindSkeleton::TreeLeft, MindDir::Right, "向左"),
            (MindSkeleton::TreeDown, MindDir::Right, "向下"),
            (MindSkeleton::TreeUp, MindDir::Right, "向上"),
            (MindSkeleton::TreeBoth, MindDir::Both, "双侧"),
            (MindSkeleton::TreeFan, MindDir::Right, "扇形"),
        ],
    ),
    (
        "时间轴",
        &[
            (MindSkeleton::TimelineRight, MindDir::Right, "经典"),
            (MindSkeleton::TimelineCenter, MindDir::Right, "圆形"),
            (MindSkeleton::TimelineDown, MindDir::Right, "空心"),
            (MindSkeleton::TimelineUp, MindDir::Right, "极简"),
            (MindSkeleton::TimelineLeft, MindDir::Right, "手绘"),
        ],
    ),
    (
        "组织结构图",
        &[
            (MindSkeleton::OrgDown, MindDir::Right, "经典"),
            (MindSkeleton::OrgRound, MindDir::Right, "圆角"),
            (MindSkeleton::OrgAlign, MindDir::Right, "左对齐"),
            (MindSkeleton::OrgGroup, MindDir::Right, "分组"),
            (MindSkeleton::OrgDouble, MindDir::Right, "双列"),
        ],
    ),
    (
        "鱼骨图",
        &[
            (MindSkeleton::FishboneRight, MindDir::Right, "经典"),
            (MindSkeleton::FishboneRib, MindDir::Right, "多刺"),
            (MindSkeleton::FishboneLeft, MindDir::Right, "反向"),
            (MindSkeleton::FishboneFish, MindDir::Right, "鱼形"),
            (MindSkeleton::FishboneFishRib, MindDir::Right, "鱼形多刺"),
            (MindSkeleton::FishboneSketch, MindDir::Right, "手绘"),
        ],
    ),
    (
        "树形表格",
        &[
            (MindSkeleton::TreeTableDown, MindDir::Right, "向下"),
            (MindSkeleton::TreeTableRight, MindDir::Right, "向右"),
            (MindSkeleton::TreeTableSketch, MindDir::Right, "手绘"),
        ],
    ),
    (
        "网格图",
        &[
            (MindSkeleton::Radial, MindDir::Both, "中心放射"),
            (MindSkeleton::Network, MindDir::Both, "网络"),
            (MindSkeleton::Star, MindDir::Both, "星形"),
            (MindSkeleton::CenterMap, MindDir::Both, "中心导图"),
        ],
    ),
    (
        "矩阵图",
        &[
            (
                MindSkeleton::Matrix(MatrixStyle::Classic),
                MindDir::Right,
                "矩阵图·彩色",
            ),
            (
                MindSkeleton::Matrix(MatrixStyle::Brace),
                MindDir::Right,
                "矩阵图·花括号",
            ),
            (
                MindSkeleton::Matrix(MatrixStyle::Card),
                MindDir::Right,
                "矩阵图·方框",
            ),
        ],
    ),
    (
        "圆形图",
        &[
            (
                MindSkeleton::Circle(CircleStyle::Fan),
                MindDir::Both,
                "扇形放射",
            ),
            (
                MindSkeleton::Circle(CircleStyle::Circle),
                MindDir::Both,
                "圆形",
            ),
            (
                MindSkeleton::Circle(CircleStyle::Bubble),
                MindDir::Both,
                "气泡",
            ),
        ],
    ),
];
