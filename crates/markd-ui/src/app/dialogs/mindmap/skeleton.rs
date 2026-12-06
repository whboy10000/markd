use super::*;

/// 骨架画廊分组：家族名 + (骨架, 方向, 卡片名)。
pub(crate) const SKELETON_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 7] = [
    (
        "基础思维导图",
        &[
            (MindSkeleton::Basic(BasicStyle::Card), MindDir::Both, "经典卡片"),
            (
                MindSkeleton::Basic(BasicStyle::BranchCurve),
                MindDir::Both,
                "分支曲线",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SharpBranch),
                MindDir::Both,
                "直角分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SlantBranch),
                MindDir::Both,
                "斜角分支",
            ),
            (
                MindSkeleton::Basic(BasicStyle::SketchCard),
                MindDir::Both,
                "手绘卡片",
            ),
            (
                MindSkeleton::Basic(BasicStyle::EllipseFan),
                MindDir::Both,
                "椭圆放射",
            ),
            (
                MindSkeleton::Basic(BasicStyle::CardRight),
                MindDir::Right,
                "向右卡片",
            ),
            (
                MindSkeleton::Basic(BasicStyle::CurveRight),
                MindDir::Right,
                "向右曲线",
            ),
            (
                MindSkeleton::Basic(BasicStyle::HollowRight),
                MindDir::Right,
                "向右空心",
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

/// 主题样式「结构」下拉里的 8 个默认结构，顺序与参考图一致。
/// 每项为（结构名，方向选项）；方向列表首项是选中该结构时的默认方向。
pub(crate) const STRUCTURE_GROUPS: [(&str, &[(MindSkeleton, MindDir, &str)]); 8] = [
    (
        "逻辑图",
        &[
            (MindSkeleton::Logic, MindDir::Right, "向右"),
            (MindSkeleton::Logic, MindDir::Left, "向左"),
            (MindSkeleton::Logic, MindDir::Both, "双侧"),
        ],
    ),
    (
        "括号图",
        &[
            (MindSkeleton::BracketRight, MindDir::Right, "向右"),
            (MindSkeleton::BracketLeft, MindDir::Left, "向左"),
        ],
    ),
    (
        "组织结构图",
        &[
            (MindSkeleton::OrgDown, MindDir::Right, "向下"),
            (MindSkeleton::OrgUp, MindDir::Right, "向上"),
            (MindSkeleton::OrgRight, MindDir::Right, "向右"),
            (MindSkeleton::OrgLeft, MindDir::Right, "向左"),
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
        "树型表格",
        &[
            (MindSkeleton::TreeTableDown, MindDir::Right, "向下"),
            (MindSkeleton::TreeTableRight, MindDir::Right, "向右"),
        ],
    ),
    ("矩阵图", &[(MindSkeleton::Network, MindDir::Both, "居中")]),
];

/// 当前骨架落在哪个结构分组；逻辑直线并入逻辑图，其余放射类并入矩阵图。
fn structure_group_index(skeleton: MindSkeleton) -> usize {
    if matches!(
        skeleton,
        MindSkeleton::Radial | MindSkeleton::Star | MindSkeleton::CenterMap
    ) {
        return STRUCTURE_GROUPS.len() - 1;
    }
    STRUCTURE_GROUPS
        .iter()
        .position(|(_, options)| options.iter().any(|(s, _, _)| *s == skeleton))
        .unwrap_or(0)
}

/// 当前骨架所属结构分组的方向选项。
pub(crate) fn structure_options(
    skeleton: MindSkeleton,
) -> &'static [(MindSkeleton, MindDir, &'static str)] {
    STRUCTURE_GROUPS[structure_group_index(skeleton)].1
}

/// 结构下拉按钮：当前结构的缩略图 + 箭头。
pub(crate) fn mind_structure_dropdown(
    ui: &mut egui::Ui,
    skeleton: MindSkeleton,
    dir: MindDir,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(104.0, 28.0), egui::Sense::click());
    let visuals = if resp.hovered() {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    };
    ui.painter().rect(
        rect,
        6.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.center().x - 8.0, rect.center().y),
        egui::vec2(44.0, 18.0),
    );
    paint_mind_skeleton_glyph(ui.painter(), icon, skeleton, dir, theme);
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "⌄",
        egui::FontId::proportional(13.0),
        theme.dim,
    );
    let name = STRUCTURE_GROUPS[structure_group_index(skeleton)].0;
    resp.on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 结构列表：缩略图 + 名称，点选后切到该结构的默认方向。
pub(crate) fn mind_structure_menu(
    ui: &mut egui::Ui,
    style: &mut crate::render::MindStyle,
    theme: &Theme,
) {
    ui.set_min_width(210.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for (name, options) in STRUCTURE_GROUPS {
        let selected = options.iter().any(|(s, _, _)| *s == style.skeleton);
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(212.0, 34.0), egui::Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        if selected {
            ui.painter()
                .rect_filled(rect, 5.0, theme.accent.gamma_multiply(0.16));
            ui.painter().rect_stroke(
                rect,
                5.0,
                egui::Stroke::new(1.2, theme.accent),
                egui::StrokeKind::Inside,
            );
        }
        let (skeleton, dir, _) = options[0];
        let icon = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 10.0, rect.center().y - 9.0),
            egui::vec2(28.0, 18.0),
        );
        paint_mind_skeleton_glyph(ui.painter(), icon, skeleton, dir, theme);
        ui.painter().text(
            egui::pos2(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            style.skeleton = skeleton;
            style.dir = dir;
            style.clear_positions();
            ui.close();
        }
    }
}

