use super::*;

/// 骨架画廊分组：家族名 + (骨架, 方向, 卡片名)。
pub(crate) const SKELETON_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 8] = [
    (
        "基础思维导图",
        &[
            (MindSkeleton::Basic(BasicStyle::Card), MindDir::Both, "实心卡片"),
            (
                MindSkeleton::Basic(BasicStyle::TaperLine),
                MindDir::Both,
                "锥形分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::RoundRule),
                MindDir::Both,
                "圆角分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SharpRule),
                MindDir::Both,
                "尖角分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::HollowCards),
                MindDir::Both,
                "空心卡片",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SketchEllipse),
                MindDir::Both,
                "手绘椭圆",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SpineRight),
                MindDir::Right,
                "竖干分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::LongLine),
                MindDir::Right,
                "长线分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::CapsuleRight),
                MindDir::Right,
                "空心胶囊",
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
        "树状图",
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
        ],
    ),
    (
        "其他",
        &[
            (MindSkeleton::Radial, MindDir::Both, "中心放射"),
            (MindSkeleton::Network, MindDir::Both, "网络"),
            (MindSkeleton::Star, MindDir::Both, "星形"),
            (MindSkeleton::CenterMap, MindDir::Both, "中心导图"),
        ],
    ),
];

/// 骨架所属的家族名，显示在下拉框左侧。
pub(crate) fn skeleton_family(s: MindSkeleton) -> &'static str {
    match s {
        MindSkeleton::Basic(_) => "基础思维导图",
        MindSkeleton::Bracket(_) => "括号图",
        MindSkeleton::Logic | MindSkeleton::LogicLine | MindSkeleton::ArcFan => {
            "思维导图(逻辑图)"
        }
        MindSkeleton::OrgDown
        | MindSkeleton::OrgUp
        | MindSkeleton::OrgRight
        | MindSkeleton::OrgLeft
        | MindSkeleton::OrgRound
        | MindSkeleton::OrgDouble
        | MindSkeleton::OrgAlign
        | MindSkeleton::OrgGroup => "组织结构图",
        MindSkeleton::FishboneRight
        | MindSkeleton::FishboneLeft
        | MindSkeleton::FishboneRib
        | MindSkeleton::FishboneFish
        | MindSkeleton::FishboneFishRib
        | MindSkeleton::FishboneSketch => "鱼骨图",
        MindSkeleton::TreeRight
        | MindSkeleton::TreeLeft
        | MindSkeleton::TreeDown
        | MindSkeleton::TreeUp
        | MindSkeleton::TreeBoth
        | MindSkeleton::TreeFan => "树状图",
        MindSkeleton::TimelineDown
        | MindSkeleton::TimelineUp
        | MindSkeleton::TimelineRight
        | MindSkeleton::TimelineLeft
        | MindSkeleton::TimelineCenter => "时间轴",
        MindSkeleton::BracketRight | MindSkeleton::BracketLeft => "括号图",
        MindSkeleton::TreeTableDown | MindSkeleton::TreeTableRight => "树形表格",
        MindSkeleton::Radial
        | MindSkeleton::Network
        | MindSkeleton::Star
        | MindSkeleton::CenterMap => "其他",
    }
}



