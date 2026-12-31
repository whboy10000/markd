//! 主界面：左侧导航栏（新建/打开 + 占位导航）+ 搜索 + 最近文档。

use super::*;

/// 左侧导航栏宽度：默认 284pt（对齐 sidebar.html 原型），仍可拖动调整。
const HOME_RAIL_DEFAULT_W: f32 = 284.0;
const HOME_RAIL_MIN_W: f32 = 240.0;
const HOME_RAIL_MAX_W: f32 = 530.0;

fn rail_width(_ctx: &egui::Context) -> f32 {
    HOME_RAIL_DEFAULT_W.clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W)
}
/// 参考图里的主按钮绿色。
const PRIMARY_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 174, 96);
/// 实心星标颜色。
const STAR_GOLD: egui::Color32 = egui::Color32::from_rgb(245, 166, 35);
/// 标签页里的标签图标蓝。
const TAG_BLUE: egui::Color32 = egui::Color32::from_rgb(64, 128, 255);

/// 文件列表行左侧图标尺寸、行高与图标到文件名的间距（pt）。
const FILE_ICON_SIZE: f32 = 18.0;
const FILE_ROW_H: f32 = 26.0;
/// 字体可见字形中心比逻辑行中心略低约 1pt，图标同步下移以对齐视觉中心。
const FILE_ICON_OPTICAL_NUDGE: f32 = 1.0;
const FILE_ICON_GAP: f32 = 8.0;
/// 表头与数据行共用的左侧起始留白（pt）：表头文字与行内图标都从这里起排。
const TABLE_LEAD: f32 = 8.0;

/// 主界面配色：页面底色、卡片、输入框、强调色都在这里取，浅色 / 深色各一套。
/// 强调色沿用编辑区工具条的靛蓝，首页和文档页看起来是同一个产品。
#[derive(Clone, Copy)]
struct HomePalette {
    /// 页面底色：比卡片深一档，让三块卡片从背景里浮出来。
    page: egui::Color32,
    card: egui::Color32,
    card_border: egui::Color32,
    /// 搜索框底色与描边。
    field: egui::Color32,
    field_border: egui::Color32,
    ink: egui::Color32,
    ink_soft: egui::Color32,
    muted: egui::Color32,
    primary: egui::Color32,
    primary2: egui::Color32,
    on_primary: egui::Color32,
    /// 选中态浅底（导航选中项、数量胶囊）。
    accent_soft: egui::Color32,
    hover: egui::Color32,
    /// 行间细分隔线。
    hairline: egui::Color32,
    /// 表头底色带。
    head_band: egui::Color32,
    /// 主界面左侧圆角浮动导航卡片（对齐 sidebar.html 原型）。
    side_surface: egui::Color32,
    side_border: egui::Color32,
    side_ink: egui::Color32,
    side_ink_soft: egui::Color32,
    side_muted: egui::Color32,
    side_hover: egui::Color32,
    side_accent: egui::Color32,
    side_active_from: egui::Color32,
    side_active_to: egui::Color32,
    side_active_border: egui::Color32,
    side_line: egui::Color32,
    side_icon: egui::Color32,
    side_chev: egui::Color32,
    side_chev_soft: egui::Color32,
    side_foot_bg: egui::Color32,
    side_avatar0: egui::Color32,
    side_avatar1: egui::Color32,
    side_avatar_ink: egui::Color32,
    side_arc: egui::Color32,
    side_arc_ring: egui::Color32,
}

/// 首页页面底色：CentralPanel 的整块底色也用它，卡片四周的留白才和页面同色。
pub(super) fn home_page_color(theme: &Theme) -> egui::Color32 {
    HomePalette::new(theme).page
}

impl HomePalette {
    fn new(theme: &Theme) -> Self {
        let rgba = egui::Color32::from_rgba_unmultiplied;
        if theme.kind.is_dark() {
            Self {
                page: egui::Color32::from_rgb(18, 19, 24),
                card: egui::Color32::from_rgb(29, 30, 37),
                card_border: rgba(255, 255, 255, 26),
                field: egui::Color32::from_rgb(38, 40, 49),
                field_border: rgba(255, 255, 255, 34),
                ink: egui::Color32::from_rgb(236, 239, 247),
                ink_soft: egui::Color32::from_rgb(198, 205, 220),
                muted: egui::Color32::from_rgb(140, 149, 170),
                primary: egui::Color32::from_rgb(129, 140, 248),
                primary2: egui::Color32::from_rgb(167, 139, 250),
                on_primary: egui::Color32::WHITE,
                accent_soft: rgba(129, 140, 248, 42),
                hover: rgba(255, 255, 255, 16),
                hairline: rgba(255, 255, 255, 18),
                head_band: rgba(255, 255, 255, 12),
                side_surface: egui::Color32::from_rgb(29, 30, 37),
                side_border: rgba(255, 255, 255, 30),
                side_ink: egui::Color32::from_rgb(236, 239, 247),
                side_ink_soft: egui::Color32::from_rgb(198, 205, 220),
                side_muted: egui::Color32::from_rgb(140, 149, 170),
                side_hover: rgba(255, 255, 255, 16),
                side_accent: egui::Color32::from_rgb(165, 168, 255),
                side_active_from: rgba(129, 140, 248, 46),
                side_active_to: rgba(129, 140, 248, 30),
                side_active_border: rgba(129, 140, 248, 72),
                side_line: rgba(255, 255, 255, 16),
                side_icon: egui::Color32::from_rgb(150, 160, 180),
                side_chev: egui::Color32::from_rgb(112, 122, 144),
                side_chev_soft: egui::Color32::from_rgb(126, 136, 158),
                side_foot_bg: egui::Color32::from_rgb(33, 34, 43),
                side_avatar0: egui::Color32::from_rgb(196, 142, 112),
                side_avatar1: egui::Color32::from_rgb(168, 112, 124),
                side_avatar_ink: egui::Color32::from_rgb(255, 240, 234),
                side_arc: rgba(124, 108, 255, 22),
                side_arc_ring: rgba(140, 130, 220, 34),
            }
        } else {
            Self {
                page: egui::Color32::from_rgb(246, 246, 251),
                card: egui::Color32::WHITE,
                card_border: rgba(15, 23, 42, 26),
                field: egui::Color32::from_rgb(246, 247, 251),
                field_border: rgba(15, 23, 42, 34),
                ink: egui::Color32::from_rgb(18, 24, 38),
                ink_soft: egui::Color32::from_rgb(71, 85, 105),
                muted: egui::Color32::from_rgb(125, 137, 158),
                primary: egui::Color32::from_rgb(79, 70, 229),
                primary2: egui::Color32::from_rgb(124, 58, 237),
                on_primary: egui::Color32::WHITE,
                accent_soft: rgba(79, 70, 229, 26),
                hover: rgba(15, 23, 42, 12),
                hairline: egui::Color32::from_rgb(238, 240, 246),
                head_band: egui::Color32::from_rgb(247, 248, 252),
                side_surface: egui::Color32::WHITE,
                side_border: rgba(214, 217, 235, 150),
                side_ink: egui::Color32::from_rgb(38, 43, 61),
                side_ink_soft: egui::Color32::from_rgb(93, 100, 120),
                side_muted: egui::Color32::from_rgb(154, 161, 181),
                side_hover: egui::Color32::from_rgb(243, 244, 250),
                side_accent: egui::Color32::from_rgb(91, 91, 214),
                side_active_from: egui::Color32::from_rgb(241, 240, 255),
                side_active_to: egui::Color32::from_rgb(235, 234, 255),
                side_active_border: rgba(123, 123, 240, 32),
                side_line: egui::Color32::from_rgb(236, 236, 244),
                side_icon: egui::Color32::from_rgb(124, 131, 153),
                side_chev: egui::Color32::from_rgb(176, 181, 201),
                side_chev_soft: egui::Color32::from_rgb(165, 171, 192),
                side_foot_bg: egui::Color32::from_rgb(252, 252, 255),
                side_avatar0: egui::Color32::from_rgb(255, 217, 184),
                side_avatar1: egui::Color32::from_rgb(244, 169, 168),
                side_avatar_ink: egui::Color32::from_rgb(139, 75, 76),
                side_arc: egui::Color32::from_rgb(243, 240, 255),
                side_arc_ring: rgba(140, 130, 220, 26),
            }
        }
    }
}

/// 绘制主界面左侧圆角浮动导航卡片（对齐 sidebar.html）：
/// 22px 圆角、白色表面、柔和投影、右上浅紫双层圆环装饰。
fn paint_home_sidebar_card(ui: &egui::Ui, rect: egui::Rect, pal: &HomePalette, dark: bool) {
    let painter = ui.painter();
    let radius = egui::CornerRadius::same(22);
    // 柔和投影：贴近原型 `0 18px 50px rgba(64,60,130,.09)` 的层次。
    let shadow_color = if dark {
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 70)
    } else {
        egui::Color32::from_rgba_unmultiplied(64, 60, 130, 26)
    };
    let shadow = egui::epaint::Shadow {
        offset: [0, 16],
        blur: 44,
        spread: 0,
        color: shadow_color,
    };
    painter.add(shadow.as_shape(rect, radius));
    painter.rect_filled(rect, radius, pal.side_surface);

    // 右上装饰：大圆渐变光斑 + 细圆环，全部裁在卡片圆角内。
    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let c1 = egui::pos2(rect.right() - 38.0, rect.top() + 38.0);
    clipped.circle_filled(c1, 134.0, pal.side_arc);
    let c2 = egui::pos2(rect.right() + 5.0, rect.top() + 55.0);
    clipped.circle_stroke(c2, 125.0, egui::Stroke::new(1.0, pal.side_arc_ring));

    painter.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, pal.side_border),
        egui::StrokeKind::Inside,
    );
}

/// 侧栏底部用户信息条：渐变头像 + 昵称 + 同步/空间副标题 + 在线状态点。
fn paint_home_sidebar_foot(
    painter: &egui::Painter,
    card_rect: egui::Rect,
    pal: &HomePalette,
    name: &str,
    plan: &str,
    online: bool,
) {
    let h = 56.0;
    let rect = egui::Rect::from_min_max(
        egui::pos2(card_rect.left(), card_rect.bottom() - h),
        card_rect.max,
    );
    let clipped = painter.with_clip_rect(card_rect);
    clipped.rect_filled(
        rect,
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 22,
            se: 22,
        },
        pal.side_foot_bg,
    );
    clipped.line_segment(
        [
            egui::pos2(rect.left() + 1.0, rect.top()),
            egui::pos2(rect.right() - 1.0, rect.top()),
        ],
        egui::Stroke::new(1.0, pal.side_line),
    );

    let avatar_center = egui::pos2(rect.left() + 20.0 + 15.0, rect.center().y);
    let avatar_rect = egui::Rect::from_center_size(avatar_center, egui::vec2(30.0, 30.0));
    paint_gradient_rounded(&clipped, avatar_rect, 15, pal.side_avatar0, pal.side_avatar1);
    let initial = name
        .chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "M".to_string());
    clipped.text(
        avatar_center,
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(12.0),
        pal.side_avatar_ink,
    );

    let text_x = avatar_rect.right() + 10.0;
    clipped.text(
        egui::pos2(text_x, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(12.5),
        pal.side_ink,
    );
    clipped.text(
        egui::pos2(text_x, rect.center().y + 8.0),
        egui::Align2::LEFT_CENTER,
        plan,
        egui::FontId::proportional(10.5),
        pal.side_muted,
    );

    let dot_center = egui::pos2(rect.right() - 24.0, rect.center().y);
    let (dot, halo) = if online {
        (
            egui::Color32::from_rgb(95, 211, 155),
            egui::Color32::from_rgb(232, 249, 241),
        )
    } else {
        (pal.side_muted, pal.side_hover)
    };
    clipped.circle_filled(dot_center, 6.5, halo);
    clipped.circle_filled(dot_center, 3.5, dot);
}

/// 列表行之间的细分隔线：比通用边框更浅，只用来分隔相邻两行。
fn row_hairline(ui: &mut egui::Ui, pal: &HomePalette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal.hairline);
}

/// 标题右侧的数量胶囊：强调色浅底 + 强调色数字。
fn count_pill(ui: &mut egui::Ui, pal: &HomePalette, text: &str) {
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, pal.primary);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 16.0, 20.0),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(10), pal.accent_soft);
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        pal.primary,
    );
}

/// 空状态：圆形图标底 + 标题 + 一句引导，居中摆在内容区里。
fn empty_state(ui: &mut egui::Ui, pal: &HomePalette, icon: &str, title: &str, hint: &str) {
    ui.add_space(44.0);
    ui.vertical_centered(|ui| {
        let (badge, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(badge.center(), 28.0, pal.accent_soft);
        toolbar_icon(ui.painter(), badge.shrink(17.0), pal.primary, icon);
        ui.add_space(14.0);
        ui.label(RichText::new(title).size(15.5).strong().color(pal.ink));
        ui.add_space(4.0);
        ui.label(RichText::new(hint).size(13.0).color(pal.muted));
    });
}

/// 文件列表行的文件图标：Markdown 使用编译期嵌入的 `markdown.svg` 彩色图标，
/// 其他文件回退到线性文件图标，避免把非 Markdown 文档也画成 Markdown。
fn paint_file_list_icon(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    rect: egui::Rect,
    name: &str,
) {
    if is_markdown_name(name) {
        icons.paint_color_icon(ui, rect, "arch:markdown");
    } else {
        icons.paint_ui(ui, rect.shrink(1.0), "arch:file-3-line", 16.0, theme.dim);
    }
}

/// 文件列表行的悬停底色：浅色主题固定 #F5F5F5，深色主题跟随代码块底色。
fn file_row_hover_bg(theme: &Theme) -> egui::Color32 {
    if theme.kind.is_dark() {
        theme.code_bg
    } else {
        egui::Color32::from_rgb(245, 245, 245)
    }
}

/// 在文件列表行内容绘制之前铺一层圆角悬停底色，覆盖整行宽度。
fn paint_file_row_hover(ui: &mut egui::Ui, theme: &Theme) {
    let cursor = ui.cursor().min;
    let row_rect = egui::Rect::from_min_size(
        egui::pos2(cursor.x, cursor.y - 4.0),
        egui::vec2(ui.available_width(), FILE_ROW_H + 10.0),
    );
    if ui.rect_contains_pointer(row_rect) {
        ui.painter().rect_filled(
            row_rect,
            egui::CornerRadius::same(6),
            file_row_hover_bg(theme),
        );
    }
}

/// `HOME_NAV_SECTIONS` 展平后的导航下标
/// （最近 0 / 星标 1 / 共享 2 / 工作空间 3 / 团队空间 4 / MarkdAI 5 / 云文件 6）。
const HOME_NAV_STAR: usize = 1;
const HOME_NAV_SHARE: usize = 2;
const HOME_NAV_WORKSPACE: usize = 3;
const HOME_NAV_TEAM: usize = 4;
/// 「位置」分组里的「MarkdAI」入口：点击直接打开 MarkdAI 标签页，不是首页子页面，
/// 不参与 `home_nav` 选中高亮。
const HOME_NAV_MARKDAI: usize = 5;
pub(super) const HOME_NAV_CLOUD: usize = 6;
/// 「云盘」分组里的「标签」入口。
const HOME_NAV_TAG: usize = 9;
/// 「云盘」分组展平后的下标范围：知识群 / 我的设备 / 标签 / 回收站。
const HOME_NAV_DRIVE_FIRST: usize = 7;
const HOME_NAV_DRIVE_LAST: usize = 10;
/// 「本地」分组：桌面 / 文稿。
pub(super) const HOME_NAV_DESKTOP: usize = 11;
pub(super) const HOME_NAV_DOCUMENTS: usize = 12;
/// 「云文件」分组下的子页面：云服务器（FTP）/ 光压网盘（光鸭云盘）。
const HOME_CLOUD_SUB_FTP: usize = 0;
const HOME_CLOUD_SUB_DRIVE: usize = 1;
/// 云文件分组第 3 项：Markd 云盘（设计文档 7.1，列表里放最前）。
pub(super) const HOME_CLOUD_SUB_MARKD: usize = 2;

/// 侧栏导航分组。`title` 为 `None` 的分组直接接在顶部，不显示分组标题。
/// 「位置 / 云盘 / 本地」是可折叠分组：标题行左侧图标 + 分组名 + 右侧折叠箭头，
/// 收起态与「云文件」行同款（向右箭头）。`collapsible` 里的下标对应 `home_nav_groups`。
struct NavSection {
    title: Option<&'static str>,
    collapsible: Option<(&'static str, usize)>,
    items: &'static [(&'static str, &'static str)],
}

const HOME_NAV_SECTIONS: &[NavSection] = &[
    NavSection {
        title: Some("常用"),
        collapsible: None,
        items: &[("clock", "最近"), ("star", "星标"), ("share", "共享")],
    },
    NavSection {
        title: Some("位置"),
        collapsible: Some(("arch:map-pin", 0)),
        items: &[
            ("home", "工作空间"),
            ("team", "团队空间"),
            ("ai", "MarkdAI"),
        ],
    },
    NavSection {
        title: Some("云盘"),
        collapsible: Some(("arch:cloud", 1)),
        items: &[
            ("cloud", "云文件"),
            ("bulb", "知识群"),
            ("device", "我的设备"),
            ("tag", "标签"),
            ("trash", "回收站"),
        ],
    },
    NavSection {
        title: Some("本地"),
        collapsible: Some(("device", 2)),
        items: &[("folder", "桌面"), ("folder", "文稿")],
    },
];
/// 主界面左侧导航行右缘与悬浮滚动条之间保留的空隙（pt）。
///
/// 滚动条是浮在内容上的（`floating_allocated_width = 0`），内容宽度会一直铺到
/// 滚动条底下；悬停/选中的圆角背景盒子若按满宽画，右边就会和滚动轮贴在一起。
/// 留出这段空隙，背景盒子与滚动条之间有清楚的分离感。
const NAV_SCROLLBAR_GUTTER: f32 = 0.0;

/// 导航行宽度：可用宽度扣掉右侧给悬浮滚动条留的空隙。
fn nav_row_width(available: f32) -> f32 {
    (available - NAV_SCROLLBAR_GUTTER).max(0.0)
}

/// 侧栏导航行高：对齐 sidebar.html 的 36px 行。
const SIDEBAR_ROW_H: f32 = 36.0;

/// 侧栏行底色：选中态铺左浅紫到右浅紫的渐变并带 3px 左侧竖条与内描边；
/// 悬停铺浅灰紫底；未选中保持透明。
fn paint_sidebar_row_bg(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &HomePalette,
    selected: bool,
    hovered: bool,
) {
    let radius = egui::CornerRadius::same(10);
    if selected {
        paint_gradient_rounded(painter, rect, 10, pal.side_active_from, pal.side_active_to);
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, pal.side_active_border),
            egui::StrokeKind::Inside,
        );
        let bar = egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + 9.0),
            egui::pos2(rect.left() + 3.0, rect.bottom() - 9.0),
        );
        painter.rect_filled(
            bar,
            egui::CornerRadius {
                nw: 0,
                sw: 0,
                ne: 3,
                se: 3,
            },
            pal.side_accent,
        );
    } else if hovered {
        painter.rect_filled(rect, radius, pal.side_hover);
    }
}

/// 画一个侧栏导航行：左侧线性图标 + 文案，整行可点。
/// 选中态铺强调色浅渐变底 + 左侧 3px 指示条，图标与文字一起转强调色并加粗。
fn nav_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &HomePalette,
    icons: &mut crate::icons::IconCache,
    width: f32,
    icon: &str,
    label: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, SIDEBAR_ROW_H), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        paint_sidebar_row_bg(painter, rect, pal, selected, resp.hovered());
        let icon_rect = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(20.0, 0.0),
            egui::vec2(18.0, 18.0),
        );
        let tint = if selected {
            pal.side_accent
        } else if resp.hovered() {
            pal.side_ink
        } else {
            pal.side_icon
        };
        if icon == "cloud" {
            // 云文件图标用编译期嵌入的 SVG（assets/architecture-icons/cloud.svg）。
            icons.paint_ui(ui, icon_rect, "arch:cloud", 18.0, tint);
        } else if icon == "home" {
            // 工作空间图标用编译期嵌入的 SVG（assets/architecture-icons/home-3-line.svg）。
            icons.paint_ui(ui, icon_rect, "arch:home-3-line", 18.0, tint);
        } else if icon == "ai" {
            // MarkdAI 用工具条 / 开始页同一枚双星光图标（参考页 `I.ai`）。
            super::toolbar_reference_icons::paint_reference_icon(painter, icon_rect, tint, "ref_ai");
        } else {
            toolbar_icon(painter, icon_rect, tint, icon);
        }
        let (font, color) = if selected {
            (
                theme.bold_fmt(13.0, pal.side_accent).font_id,
                pal.side_accent,
            )
        } else {
            (
                egui::FontId::proportional(13.0),
                if resp.hovered() {
                    pal.side_ink
                } else {
                    pal.side_ink_soft
                },
            )
        };
        painter.text(
            egui::pos2(rect.left() + 40.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 主界面内的滚动条跟随主题：默认 egui 浮动滚动条取 `fg_stroke`（近黑），
/// 在浅色界面上会像一根黑条；这里改成按 `theme.dim` 的透明度分级着色，轨道用面板色。
fn apply_home_scroll_style(ui: &mut egui::Ui, theme: &Theme) {
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = theme.panel;
    visuals.widgets.inactive.fg_stroke.color = theme.dim.gamma_multiply(0.32);
    visuals.widgets.hovered.fg_stroke.color = theme.dim.gamma_multiply(0.55);
    visuals.widgets.active.fg_stroke.color = theme.dim.gamma_multiply(0.75);
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = true;
    scroll.floating_width = 3.0;
    scroll.bar_width = 8.0;
    scroll.floating_allocated_width = 0.0;
}

/// 主界面左侧两个主操作的样式：新建是品牌渐变实底，打开是描边次级按钮。
#[derive(Clone, Copy, PartialEq)]
enum HomeButtonStyle {
    Primary,
    Secondary,
}

/// 主界面左侧的图标+文字按钮（「新建」「打开」）。
/// 自绘而不是用 `egui::Button`，才能精确控制图标尺寸、图文间距和圆角。
fn home_action_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &HomePalette,
    icons: &mut crate::icons::IconCache,
    icon_key: &str,
    label: &str,
    height: f32,
    style: HomeButtonStyle,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let radius = 10;
        let pressed = resp.is_pointer_button_down_on();
        let hovered = resp.hovered();
        let fg = match style {
            HomeButtonStyle::Primary => {
                let (c0, c1) = if pressed {
                    (
                        pal.primary.gamma_multiply(0.86),
                        pal.primary2.gamma_multiply(0.86),
                    )
                } else if hovered {
                    (
                        lerp_color(pal.primary, egui::Color32::WHITE, 0.10),
                        lerp_color(pal.primary2, egui::Color32::WHITE, 0.10),
                    )
                } else {
                    (pal.primary, pal.primary2)
                };
                paint_gradient_rounded(&painter, rect, radius, c0, c1);
                pal.on_primary
            }
            HomeButtonStyle::Secondary => {
                let fill = if pressed {
                    pal.hover.gamma_multiply(1.8)
                } else if hovered {
                    pal.hover
                } else {
                    egui::Color32::TRANSPARENT
                };
                painter.rect_filled(rect, egui::CornerRadius::same(radius), fill);
                painter.rect_stroke(
                    rect,
                    egui::CornerRadius::same(radius),
                    egui::Stroke::new(1.0, pal.field_border),
                    egui::StrokeKind::Inside,
                );
                pal.ink
            }
        };
        let font = match style {
            HomeButtonStyle::Primary => theme.bold_fmt(15.5, fg).font_id,
            HomeButtonStyle::Secondary => egui::FontId::proportional(15.5),
        };
        let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
        let icon_size = 18.0;
        let gap = 8.0;
        let total = icon_size + gap + galley.size().x;
        let start_x = rect.center().x - total * 0.5;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_size * 0.5, rect.center().y),
            egui::vec2(icon_size, icon_size),
        );
        icons.paint_ui(ui, icon_rect, icon_key, icon_size, fg);
        let text_pos = egui::pos2(
            start_x + icon_size + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 消息抽屉标题栏里的小图标按钮（置顶 / 设置 / 关闭）。
fn drawer_icon_button(ui: &mut egui::Ui, theme: &Theme, icon: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(6),
                theme.dim.gamma_multiply(0.14),
            );
        }
        let color = if resp.hovered() {
            theme.text
        } else {
            theme.dim
        };
        if icon == "close_x" {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(18.0),
                color,
            );
        } else {
            toolbar_icon(ui.painter(), rect.shrink(6.0), color, icon);
        }
    }
    resp.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

struct RecentRow {
    path: PathBuf,
    name: String,
    /// 最近编辑时间（本地时区，精确到分钟）。
    date: String,
    modified: Option<std::time::SystemTime>,
    bytes: u64,
    /// 文件类型：本地文件 / 云盘文件 / 其他文件。
    file_type: &'static str,
    /// 文件位置：本地文件 / 云端文件。
    location: &'static str,
    /// 文件创建者：优先读取 Markdown front matter 的 author，缺省用当前系统用户。
    author: String,
}

/// 最近文档表格里的固定宽度单元格：内容一律左对齐。
fn left_cell<R>(ui: &mut egui::Ui, size: egui::Vec2, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            add(ui)
        },
    )
    .inner
}

/// 根据最近文档路径归类文件类型与文件位置。
fn recent_file_origin(path: &Path) -> (&'static str, &'static str) {
    let text = path.to_string_lossy();
    if text.starts_with("cloud://") || text.starts_with("drive://") || text.starts_with("wps://") {
        ("云盘文件", "云端文件")
    } else if text.starts_with("http://") || text.starts_with("https://") {
        ("其他文件", "云端文件")
    } else {
        ("本地文件", "本地文件")
    }
}

/// 从 Markdown front matter 里取 `author`，取不到则回退到当前系统用户名。
fn recent_author(path: &Path, file_type: &str) -> String {
    if file_type != "本地文件" {
        return "—".to_string();
    }
    use std::io::Read as _;
    if let Ok(file) = std::fs::File::open(path) {
        let mut head = String::new();
        if file.take(2048).read_to_string(&mut head).is_ok() {
            let mut lines = head.lines();
            if lines.next().map(str::trim) == Some("---") {
                for line in lines.take(40) {
                    let line = line.trim();
                    if line == "---" {
                        break;
                    }
                    if let Some(value) = line.strip_prefix("author:") {
                        let value = value.trim().trim_matches(['"', '\'']).trim();
                        if !value.is_empty() {
                            return value.to_string();
                        }
                    }
                }
            }
        }
    }
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "本地用户".to_string())
}

/// 从路径构造一行文件表格数据，最近页与星标页共用同一套列内容。
fn recent_row_from_path(p: &str) -> RecentRow {
    let path = PathBuf::from(p);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| p.to_string());
    let (file_type, location) = recent_file_origin(&path);
    let meta = std::fs::metadata(&path).ok();
    let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let date = mtime
        .map(|t| {
            chrono::DateTime::<chrono::Local>::from(t)
                .format("%Y/%m/%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "—".to_string());
    let author = recent_author(&path, file_type);
    RecentRow {
        path,
        name,
        date,
        modified: mtime,
        bytes,
        file_type,
        location,
        author,
    }
}

/// 文件表格五列的宽度：名称列自适应，其余四列固定，表头与数据行共用。
struct FileTableCols {
    name_w: f32,
    type_w: f32,
    location_w: f32,
    author_w: f32,
    edit_w: f32,
    gap: f32,
}

impl FileTableCols {
    fn from_width(width: f32) -> Self {
        const TYPE_COL_W: f32 = 108.0;
        const LOCATION_COL_W: f32 = 96.0;
        const AUTHOR_COL_W: f32 = 96.0;
        const EDIT_COL_W: f32 = 142.0;
        const COL_GAP: f32 = 8.0;
        let fixed_w = TYPE_COL_W + LOCATION_COL_W + AUTHOR_COL_W + EDIT_COL_W + COL_GAP * 4.0;
        let name_w = (width - fixed_w - 8.0).max(150.0);
        Self {
            name_w,
            type_w: TYPE_COL_W,
            location_w: LOCATION_COL_W,
            author_w: AUTHOR_COL_W,
            edit_w: EDIT_COL_W,
            gap: COL_GAP,
        }
    }
}

/// 文件表格表头：文件名字 / 文件类型 / 文件位置 / 文件创建者 / 最近编辑时间。
/// 整行铺一条浅色底带，把表头和数据行分开；返回「最近编辑时间」表头是否被点击。
fn file_table_header(
    ui: &mut egui::Ui,
    pal: &HomePalette,
    cols: &FileTableCols,
    type_filter: &mut u8,
    filter_salt: &str,
) -> bool {
    let mut edit_clicked = false;
    let (band, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
    if ui.is_rect_visible(band) {
        ui.painter()
            .rect_filled(band, egui::CornerRadius::same(7), pal.head_band);
    }
    let mut head = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(band.shrink2(egui::vec2(0.0, 5.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    head.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = cols.gap;
        ui.add_space(TABLE_LEAD);
        left_cell(ui, egui::vec2(cols.name_w, 20.0), |ui| {
            ui.label(RichText::new("文件名字").size(13.0).color(pal.muted));
        });
        let type_text = match *type_filter {
            1 => "本地文件",
            2 => "云盘文件",
            3 => "其他文件",
            _ => "文件类型",
        };
        // 文件类型表头去掉下拉按钮的灰色底盒，只保留文字与箭头，避免在表头里显得突兀。
        ui.scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            for v in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
            ] {
                v.weak_bg_fill = egui::Color32::TRANSPARENT;
                v.bg_fill = egui::Color32::TRANSPARENT;
                v.bg_stroke = egui::Stroke::NONE;
            }
            egui::ComboBox::from_id_salt(filter_salt)
                .selected_text(RichText::new(type_text).size(13.0).color(pal.muted))
                .width(cols.type_w)
                .show_ui(ui, |ui| {
                    ui.selectable_value(type_filter, 0, "全部文件");
                    ui.selectable_value(type_filter, 1, "本地文件");
                    ui.selectable_value(type_filter, 2, "云盘文件");
                    ui.selectable_value(type_filter, 3, "其他文件");
                });
        });
        left_cell(ui, egui::vec2(cols.location_w, 20.0), |ui| {
            ui.label(RichText::new("文件位置").size(13.0).color(pal.muted));
        });
        left_cell(ui, egui::vec2(cols.author_w, 20.0), |ui| {
            ui.label(RichText::new("文件创建者").size(13.0).color(pal.muted));
        });
        let edit_resp = left_cell(ui, egui::vec2(cols.edit_w, 20.0), |ui| {
            ui.add(
                egui::Button::new(RichText::new("最近编辑时间").size(13.0).color(pal.muted))
                    .frame(false),
            )
        });
        edit_clicked = edit_resp
            .on_hover_text("按最近编辑时间排序，最新编辑排在最前")
            .clicked();
    });
    edit_clicked
}

pub(super) fn is_markdown_name(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown")
}

/// 画一行文件表格：图标 + 文件名 + 星标/标签按钮 + 后面四列。
/// 「最近」页与「星标」页共用同一套行样式；`with_tag` 控制是否画「＋ 标签」按钮。
#[allow(clippy::too_many_arguments)]
fn file_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &HomePalette,
    icons: &mut crate::icons::IconCache,
    row: &RecentRow,
    cols: &FileTableCols,
    is_starred: bool,
    with_tag: bool,
    act: &mut Option<HomeAction>,
) {
    let exists = row.path.is_file();
    let color = if exists { pal.ink } else { pal.muted };
    paint_file_row_hover(ui, theme);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = cols.gap;
        ui.add_space(TABLE_LEAD);
        let icon_at = ui.cursor().min;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(
                icon_at.x + FILE_ICON_SIZE * 0.5,
                icon_at.y + FILE_ROW_H * 0.5 + FILE_ICON_OPTICAL_NUDGE,
            ),
            egui::vec2(FILE_ICON_SIZE, FILE_ICON_SIZE),
        );
        paint_file_list_icon(ui, theme, icons, icon_rect, &row.name);
        ui.add_space(FILE_ICON_SIZE + FILE_ICON_GAP);
        let cell_w = (cols.name_w - TABLE_LEAD - FILE_ICON_SIZE - FILE_ICON_GAP).max(120.0);
        let star_w = 22.0;
        let tag_w = if with_tag { 58.0 } else { 0.0 };
        let inner_gap = 4.0;
        let name_text_w = (cell_w - star_w - tag_w - inner_gap * 2.0 - 2.0).max(50.0);
        let (name, star_clicked, tag_clicked) =
            left_cell(ui, egui::vec2(cell_w, FILE_ROW_H), |ui| {
                ui.spacing_mut().item_spacing.x = inner_gap;
                let name = left_cell(ui, egui::vec2(name_text_w, FILE_ROW_H), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&row.name).size(15.0).color(color))
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                });
                let star = ui.add_sized(
                    [star_w, 22.0],
                    egui::Button::new(
                        RichText::new(if is_starred { "★" } else { "☆" })
                            .size(18.0)
                            .color(if is_starred { STAR_GOLD } else { pal.muted }),
                    )
                    .frame(false),
                );
                let star_clicked = star
                    .on_hover_text(if is_starred {
                        "取消星标"
                    } else {
                        "加星标"
                    })
                    .clicked();
                let mut tag_clicked = false;
                if with_tag {
                    let tag = ui.add_sized(
                        [tag_w, 22.0],
                        egui::Button::new(RichText::new("＋ 标签").size(13.0).color(pal.muted))
                            .frame(false),
                    );
                    tag_clicked = tag.on_hover_text("给这个文件添加标签").clicked();
                }
                (name, star_clicked, tag_clicked)
            });
        if name.hovered() && exists {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if name.clicked() && exists {
            *act = Some(HomeAction::Recent(row.path.clone()));
        }
        if star_clicked {
            *act = Some(HomeAction::ToggleStar(row.path.clone()));
        }
        if tag_clicked {
            *act = Some(HomeAction::OpenTagDialog(row.path.clone()));
        }
        // 文件类型前面带一个彩色小圆点：本地 / 云盘 / 其他一眼能分开。
        left_cell(ui, egui::vec2(cols.type_w, 20.0), |ui| {
            let dot = match row.file_type {
                "本地文件" => PRIMARY_GREEN,
                "云盘文件" => TAG_BLUE,
                _ => pal.muted,
            };
            let (dot_rect, _) =
                ui.allocate_exact_size(egui::vec2(12.0, 20.0), egui::Sense::hover());
            ui.painter().circle_filled(
                egui::pos2(dot_rect.left() + 4.0, dot_rect.center().y),
                3.5,
                dot,
            );
            ui.label(RichText::new(row.file_type).size(13.0).color(pal.ink_soft));
        });
        left_cell(ui, egui::vec2(cols.location_w, 20.0), |ui| {
            ui.label(RichText::new(row.location).size(13.0).color(pal.ink_soft));
        });
        left_cell(ui, egui::vec2(cols.author_w, 20.0), |ui| {
            ui.add(
                egui::Label::new(RichText::new(&row.author).size(13.0).color(pal.ink_soft))
                    .truncate(),
            );
        });
        left_cell(ui, egui::vec2(cols.edit_w, 20.0), |ui| {
            ui.label(RichText::new(&row.date).size(13.0).color(pal.muted));
        });
    });
    ui.add_space(7.0);
    row_hairline(ui, pal);
    ui.add_space(6.0);
}

/// 右侧「星标」页：列出所有已加星标的文件，可点击打开或再次点星取消。
/// 表头与列内容和「最近」页保持一致（文件名字 / 文件类型 / 文件位置 / 文件创建者 / 最近编辑时间）。
fn starred_page(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &HomePalette,
    icons: &mut crate::icons::IconCache,
    starred: &[String],
    type_filter: &mut u8,
    sort: &mut u8,
    act: &mut Option<HomeAction>,
) {
    ui.label(RichText::new("星标").size(18.0).strong().color(pal.ink));
    ui.add_space(10.0);

    let cols = FileTableCols::from_width(ui.available_width());
    if file_table_header(ui, pal, &cols, type_filter, "home_starred_file_type_filter") {
        *sort = 0;
    }
    ui.add_space(8.0);

    if starred.is_empty() {
        empty_state(
            ui,
            pal,
            "star",
            "还没有星标文件",
            "在「最近」列表里点文件名旁的 ☆，就能把文件收藏到这里。",
        );
        return;
    }

    let wanted = match *type_filter {
        1 => "本地文件",
        2 => "云盘文件",
        3 => "其他文件",
        _ => "",
    };
    let mut rows: Vec<RecentRow> = starred
        .iter()
        .map(|s| recent_row_from_path(s))
        .filter(|row| wanted.is_empty() || row.file_type == wanted)
        .collect();
    match *sort {
        1 => rows.sort_by(|a, b| a.name.cmp(&b.name)),
        2 => rows.sort_by(|a, b| b.bytes.cmp(&a.bytes)),
        _ => rows.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.cmp(&b.name))
        }),
    }
    if rows.is_empty() {
        empty_state(
            ui,
            pal,
            "search",
            "没有匹配的文件",
            "换个文件类型筛选条件试试。",
        );
        return;
    }

    for row in &rows {
        file_row(ui, theme, pal, icons, row, &cols, true, false, act);
    }
}

/// 默认标签及颜色：红 / 橙 / 黄 / 绿 / 蓝 / 灰。
pub(super) const DEFAULT_TAGS: [(&str, egui::Color32); 6] = [
    ("红色", egui::Color32::from_rgb(255, 69, 58)),
    ("橙色", egui::Color32::from_rgb(255, 159, 10)),
    ("黄色", egui::Color32::from_rgb(255, 214, 10)),
    ("绿色", egui::Color32::from_rgb(50, 215, 75)),
    ("蓝色", egui::Color32::from_rgb(10, 132, 255)),
    ("灰色", egui::Color32::from_rgb(142, 142, 147)),
];

fn default_tag_color(tag: &str) -> Option<egui::Color32> {
    DEFAULT_TAGS
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, c)| *c)
}

/// 侧栏折叠按钮展开后的彩色标签子项：彩色圆点 + 标签名整行可点。
fn tag_nav_row(
    ui: &mut egui::Ui,
    pal: &HomePalette,
    width: f32,
    tag: &str,
    color: egui::Color32,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        paint_sidebar_row_bg(painter, rect, pal, selected, resp.hovered());
        painter.circle_filled(rect.left_center() + egui::vec2(29.0, 0.0), 5.0, color);
        painter.text(
            egui::pos2(rect.left() + 46.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            tag,
            egui::FontId::proportional(13.0),
            if selected {
                pal.side_accent
            } else if resp.hovered() {
                pal.side_ink
            } else {
                pal.side_ink_soft
            },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 「云文件」展开后的子导航行：左侧小图标 + 文案，整行可点。
fn cloud_sub_nav_row(
    ui: &mut egui::Ui,
    pal: &HomePalette,
    icons: &mut crate::icons::IconCache,
    width: f32,
    icon: &str,
    label: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        paint_sidebar_row_bg(painter, rect, pal, selected, resp.hovered());
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 29.0, rect.center().y),
            egui::vec2(16.0, 16.0),
        );
        let tint = if selected {
            pal.side_accent
        } else if resp.hovered() {
            pal.side_ink
        } else {
            pal.side_icon
        };
        icons.paint_ui(ui, icon_rect, icon, 16.0, tint);
        painter.text(
            egui::pos2(rect.left() + 46.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            if selected {
                pal.side_accent
            } else if resp.hovered() {
                pal.side_ink
            } else {
                pal.side_ink_soft
            },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 侧栏可折叠分组头（位置 / 云盘 / 本地）：无图标小号分组标题 + 右侧折叠箭头，
/// 悬停铺浅底；收起态箭头向右、展开向下，整行可点。
fn nav_section_header(
    ui: &mut egui::Ui,
    pal: &HomePalette,
    width: f32,
    title: &str,
    expanded: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let color = if resp.hovered() {
            painter.rect_filled(rect, egui::CornerRadius::same(9), pal.side_hover);
            pal.side_ink_soft
        } else {
            pal.side_muted
        };
        painter.text(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(11.5),
            color,
        );
        draw_collapse_chevron(painter, rect, pal, color, expanded);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 不可折叠的分组头（「常用」）：与折叠头同字号/行高，仅作标题展示。
fn nav_section_label(ui: &mut egui::Ui, pal: &HomePalette, width: f32, title: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.5),
        pal.side_muted,
    );
}

/// 在侧栏分组行 / 导航行右侧画折叠箭头：展开向下、收起向右。
fn draw_collapse_chevron(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &HomePalette,
    color: egui::Color32,
    expanded: bool,
) {
    let c = egui::pos2(rect.right() - 18.0, rect.center().y);
    let tint = if color == pal.side_accent {
        pal.side_accent
    } else if color == pal.side_muted {
        pal.side_chev
    } else {
        pal.side_chev_soft
    };
    let stroke = egui::Stroke::new(1.5, tint);
    if expanded {
        painter.line_segment(
            [egui::pos2(c.x - 3.5, c.y - 1.8), egui::pos2(c.x, c.y + 1.8)],
            stroke,
        );
        painter.line_segment(
            [egui::pos2(c.x, c.y + 1.8), egui::pos2(c.x + 3.5, c.y - 1.8)],
            stroke,
        );
    } else {
        painter.line_segment(
            [egui::pos2(c.x - 1.8, c.y - 3.5), egui::pos2(c.x + 1.8, c.y)],
            stroke,
        );
        painter.line_segment(
            [egui::pos2(c.x + 1.8, c.y), egui::pos2(c.x - 1.8, c.y + 3.5)],
            stroke,
        );
    }
}

/// 分组之间两端淡出的分隔线（对齐原型 `linear-gradient(90deg, transparent, #ececf4 12%, #ececf4 88%, transparent)`）。
fn sidebar_fade_divider(ui: &mut egui::Ui, pal: &HomePalette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    let left = rect.left() + 8.0;
    let right = rect.right() - 8.0;
    if right <= left {
        return;
    }
    let c = pal.side_line;
    let clear = egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 0);
    let span = right - left;
    let x0 = left;
    let x1 = left + span * 0.12;
    let x2 = left + span * 0.88;
    let x3 = right;
    let mut mesh = egui::Mesh::default();
    for (x, col) in [(x0, clear), (x1, c), (x2, c), (x3, clear)] {
        mesh.vertices.push(egui::epaint::Vertex::untextured(
            egui::pos2(x, rect.center().y),
            col,
        ));
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// 主界面右侧「标签」页：按标签分组列出所有打过标签的文件。
fn tags_page(
    ui: &mut egui::Ui,
    theme: &Theme,
    file_tags: &std::collections::BTreeMap<String, Vec<String>>,
    custom_tags: &[String],
    selected_tag: Option<&str>,
    act: &mut Option<HomeAction>,
) {
    let heading = selected_tag.unwrap_or("所有标签");
    ui.horizontal(|ui| {
        if let Some(tag) = selected_tag {
            let color = default_tag_color(tag).unwrap_or(TAG_BLUE);
            let (dot_rect, _) =
                ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 6.0, color);
        }
        ui.label(RichText::new(heading).size(17.0).strong().color(theme.text));
        // 「所有标签 / 当前标签」同一行最右侧的加号：打开新建标签弹窗。
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let plus = ui
                .add(
                    egui::Button::new(RichText::new("＋").size(20.0).color(theme.text))
                        .frame(false),
                )
                .on_hover_text("新建标签")
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if plus.clicked() {
                *act = Some(HomeAction::NewTag);
            }
        });
    });
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
    let mut groups: std::collections::BTreeMap<&str, Vec<&str>> = std::collections::BTreeMap::new();
    for (path, tags) in file_tags {
        for tag in tags {
            let tag = tag.trim();
            if !tag.is_empty() && selected_tag.is_none_or(|want| want == tag) {
                groups.entry(tag).or_default().push(path.as_str());
            }
        }
    }
    if let Some(tag) = selected_tag {
        // 选中的是默认标签或已创建的自定义标签时始终显示该标签分组，即使还没有文档。
        if default_tag_color(tag).is_some() || custom_tags.iter().any(|t| t.trim() == tag) {
            groups.entry(tag).or_default();
        }
    } else {
        // 「所有标签」页：新建但尚未绑定文档的标签也要显示（0 篇，暂无文档）。
        for tag in custom_tags {
            let tag = tag.trim();
            if !tag.is_empty() {
                groups.entry(tag).or_default();
            }
        }
    }
    if groups.is_empty() {
        ui.add_space(16.0);
        ui.label(RichText::new("还没有标签").size(15.0).color(theme.dim));
        ui.add_space(4.0);
        ui.label(
            RichText::new("在「最近」列表里点「＋ 标签」，给文件添加标签后会显示在这里。")
                .size(13.0)
                .color(theme.dim),
        );
        return;
    }
    if groups.is_empty() {
        ui.add_space(16.0);
        ui.label(
            RichText::new("这个标签下还没有文档")
                .size(15.0)
                .color(theme.dim),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("在「最近」列表里点「＋ 标签」，选择这个标签即可归档文档。")
                .size(13.0)
                .color(theme.dim),
        );
        return;
    }
    for (tag, paths) in groups {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let color = default_tag_color(tag).unwrap_or(TAG_BLUE);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 6.0, color);
            ui.add_space(4.0);
            ui.label(RichText::new(tag).size(15.5).strong().color(theme.text));
            ui.label(
                RichText::new(format!("({})", paths.len()))
                    .size(12.5)
                    .color(theme.dim),
            );
        });
        if paths.is_empty() {
            ui.label(RichText::new("暂无文档").size(13.0).color(theme.dim));
        }
        for path_str in paths {
            let path = PathBuf::from(path_str);
            let exists = path.is_file();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path_str.to_string());
            ui.horizontal(|ui| {
                ui.add_space(34.0);
                let color = if exists { theme.text } else { theme.dim };
                let resp = ui.add(
                    egui::Label::new(RichText::new(&name).size(14.0).color(color))
                        .truncate()
                        .sense(egui::Sense::click()),
                );
                if resp.hovered() && exists {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && exists {
                    *act = Some(HomeAction::Recent(path.clone()));
                }
            });
        }
        ui.add_space(8.0);
        ui.separator();
    }
}

#[derive(Clone, Copy)]
struct FolderCols {
    name_w: f32,
    modified_w: f32,
    size_w: f32,
    kind_w: f32,
}

impl FolderCols {
    fn from_width(width: f32) -> Self {
        let modified_w = 148.0;
        let size_w = 88.0;
        let kind_w = 100.0;
        let gaps = 4.0 * 8.0 + 8.0;
        let name_w = (width - modified_w - size_w - kind_w - gaps).max(180.0);
        Self {
            name_w,
            modified_w,
            size_w,
            kind_w,
        }
    }
}

fn format_file_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else if n < 1024 * 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", n as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn folder_file_kind(n: &FileNode) -> String {
    if n.is_dir {
        return "文件夹".to_string();
    }
    let ext = Path::new(&n.name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "md" | "markdown" => "Markdown 文件".to_string(),
        "txt" => "文本文件".to_string(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => "图片".to_string(),
        "pdf" => "PDF 文档".to_string(),
        "doc" | "docx" => "Word 文档".to_string(),
        "xls" | "xlsx" | "csv" => "表格".to_string(),
        "ppt" | "pptx" => "演示文稿".to_string(),
        "zip" | "rar" | "7z" | "tar" | "gz" => "压缩包".to_string(),
        "mp4" | "mov" | "mkv" | "avi" | "webm" => "视频".to_string(),
        "mp3" | "wav" | "flac" | "m4a" => "音频".to_string(),
        "" => "文件".to_string(),
        _ => format!("{} 文件", ext.to_uppercase()),
    }
}

/// 主界面右侧目录浏览页（工作空间 / 桌面 / 文稿）：标题 + 路径 + 刷新/更改按钮 + 目录树。
fn workspace_page(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    title: &str,
    nodes: &[FileNode],
    path: &Path,
    is_workspace: bool,
    act: &mut Option<HomeAction>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(17.0).strong().color(theme.text));
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(path.display().to_string())
                    .size(13.0)
                    .color(theme.dim),
            )
            .truncate(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if is_workspace
                && ui
                    .add(
                        egui::Button::new(RichText::new("更改").size(13.0).color(theme.text))
                            .frame(false),
                    )
                    .on_hover_text("设置工作空间位置")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                *act = Some(HomeAction::WorkspaceSettings);
            }
            if is_workspace {
                ui.add_space(4.0);
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("刷新").size(13.0).color(theme.dim))
                        .frame(false),
                )
                .on_hover_text(format!("重新读取{title}"))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *act = Some(if is_workspace {
                    HomeAction::OpenWorkspace
                } else {
                    HomeAction::RefreshLocalFolder
                });
            }
        });
    });
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
    if !path.is_dir() {
        ui.add_space(16.0);
        ui.label(
            RichText::new(format!("未找到{title}文件夹"))
                .size(15.0)
                .color(theme.dim),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(path.display().to_string())
                .size(13.0)
                .color(theme.dim),
        );
        return;
    }
    let cols = FolderCols::from_width(ui.available_width());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(4.0);
        left_cell(ui, egui::vec2(cols.name_w, 20.0), |ui| {
            ui.label(RichText::new("文件名称").size(14.0).color(theme.dim));
        });
        left_cell(ui, egui::vec2(cols.modified_w, 20.0), |ui| {
            ui.label(RichText::new("修改日期").size(14.0).color(theme.dim));
        });
        left_cell(ui, egui::vec2(cols.size_w, 20.0), |ui| {
            ui.label(RichText::new("文件大小").size(14.0).color(theme.dim));
        });
        left_cell(ui, egui::vec2(cols.kind_w, 20.0), |ui| {
            ui.label(RichText::new("文件种类").size(14.0).color(theme.dim));
        });
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
    if nodes.is_empty() {
        ui.add_space(16.0);
        ui.label(
            RichText::new(if is_workspace {
                "工作空间还是空的".to_string()
            } else {
                format!("{title}文件夹还是空的")
            })
            .size(15.0)
            .color(theme.dim),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(if is_workspace {
                "把 Markdown 文档放进这个文件夹，或点右上角「更改」换一个位置。".to_string()
            } else {
                format!("把文件放进「{title}」文件夹后会在这里显示。")
            })
            .size(13.0)
            .color(theme.dim),
        );
        return;
    }
    workspace_rows(ui, theme, icons, nodes, 0, act, cols);
}

/// 在图标左下角画一个圆形快捷方式角标（斜向箭头），贴合系统资源管理器的快捷方式样式。
fn paint_shortcut_badge(painter: &egui::Painter, icon_rect: egui::Rect, theme: &Theme) {
    let c = egui::pos2(icon_rect.left() + 4.5, icon_rect.bottom() - 4.5);
    let r = 5.0;
    painter.circle_filled(c, r, theme.bg);
    painter.circle_stroke(c, r, egui::Stroke::new(1.0, theme.dim));
    let stroke = egui::Stroke::new(1.25, theme.dim);
    let tail = egui::pos2(c.x - 2.1, c.y + 2.1);
    let tip = egui::pos2(c.x + 2.2, c.y - 2.2);
    painter.line_segment([tail, tip], stroke);
    painter.line_segment([tip, egui::pos2(tip.x - 2.3, tip.y)], stroke);
    painter.line_segment([tip, egui::pos2(tip.x, tip.y + 2.3)], stroke);
}

/// 递归画工作空间目录树：文件夹可展开/收起，Markdown 点开编辑，其它文件交给系统程序打开。
fn workspace_rows(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    nodes: &[FileNode],
    depth: usize,
    act: &mut Option<HomeAction>,
    cols: FolderCols,
) {
    for n in nodes {
        let full_w = ui.available_width();
        let meta = std::fs::metadata(&n.path).ok();
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|t| {
                chrono::DateTime::<chrono::Local>::from(t)
                    .format("%Y/%m/%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "—".to_string());
        let size = if n.is_dir {
            "—".to_string()
        } else {
            meta.as_ref()
                .map(|m| format_file_size(m.len()))
                .unwrap_or_else(|| "—".to_string())
        };
        let kind = folder_file_kind(n);
        // .lnk 指向文件夹时 is_dir=true 但路径本身仍是文件、无法 read_dir；只有真实
        // 目录（包括可跟随的目录符号链接）才显示展开箭头并递归展开。
        let can_expand = n.is_dir && meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let row = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.set_min_height(28.0);
                ui.set_min_width(full_w.max(80.0));
                ui.add_space(4.0);
                left_cell(ui, egui::vec2(cols.name_w, 28.0), |ui| {
                    ui.add_space(depth as f32 * 16.0);
                    if can_expand {
                        let (arrow_rect, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 20.0), egui::Sense::hover());
                        let c = arrow_rect.center();
                        let (dx, dy) = (4.5, 3.8);
                        let pts: Vec<egui::Pos2> = if n.expanded {
                            vec![
                                egui::pos2(c.x - dx, c.y - dy),
                                egui::pos2(c.x + dx, c.y - dy),
                                egui::pos2(c.x, c.y + dy),
                            ]
                        } else {
                            vec![
                                egui::pos2(c.x - dy, c.y - dx),
                                egui::pos2(c.x - dy, c.y + dx),
                                egui::pos2(c.x + dy, c.y),
                            ]
                        };
                        ui.painter().add(egui::Shape::convex_polygon(
                            pts,
                            theme.dim,
                            egui::Stroke::NONE,
                        ));
                    } else {
                        ui.add_space(16.0);
                    }
                    let icon = if n.is_dir {
                        crate::icons::folder_icon(&n.name, n.expanded)
                    } else {
                        crate::icons::file_icon(&n.name).to_string()
                    };
                    let icon_resp = icons.show(ui, &icon, 20.0);
                    if n.is_shortcut {
                        paint_shortcut_badge(ui.painter(), icon_resp.rect, theme);
                    }
                    ui.add_space(2.0);
                    let md = is_markdown_name(&n.name);
                    let color = if n.is_dir || md {
                        theme.text
                    } else {
                        theme.dim
                    };
                    let mut text = RichText::new(&n.name).size(15.0).color(color);
                    if n.is_dir {
                        text = text.strong();
                    }
                    ui.add(egui::Label::new(text).selectable(false).truncate());
                });
                left_cell(ui, egui::vec2(cols.modified_w, 24.0), |ui| {
                    ui.label(RichText::new(&modified).size(13.5).color(theme.dim));
                });
                left_cell(ui, egui::vec2(cols.size_w, 24.0), |ui| {
                    ui.label(RichText::new(&size).size(13.5).color(theme.dim));
                });
                left_cell(ui, egui::vec2(cols.kind_w, 24.0), |ui| {
                    ui.label(RichText::new(&kind).size(13.5).color(theme.dim));
                });
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if row.clicked() {
            if can_expand {
                *act = Some(HomeAction::ToggleWorkspaceDir(n.path.clone()));
            } else if !n.is_dir && is_markdown_name(&n.name) {
                *act = Some(HomeAction::Recent(n.path.clone()));
            } else {
                // .lnk 文件夹快捷方式与普通快捷方式交给系统按关联打开。
                *act = Some(HomeAction::OpenExternal(n.path.clone()));
            }
        }
        if row.secondary_clicked() {
            let pos = row
                .interact_pointer_pos()
                .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos()))
                .unwrap_or(egui::Pos2::ZERO);
            *act = Some(HomeAction::WorkspaceFileMenu(n.path.clone(), pos));
        }
        if can_expand && n.expanded {
            workspace_rows(ui, theme, icons, &n.children, depth + 1, act, cols);
        }
    }
}

impl MarkdApp {
    /// 主界面：只保留新建、打开、搜索与最近文档。
    ///
    /// 版式按参考图分成三块带描边的盒子：上方整行搜索框、下方左侧功能栏、
    /// 下方右侧显示区。先落成可视的盒子边界，细节后续再调。
    pub(super) fn home_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) -> Option<HomeAction> {
        let mut act = None;
        let mut sort = self.home_sort;
        let mut type_filter = self.home_type_filter;
        let mut recent_hidden = self.home_recent_hidden;
        let mut tags_expanded = self.home_tags_expanded;
        let mut cloud_expanded = self.home_cloud_expanded;
        let mut nav_groups = self.home_nav_groups;
        let mut cloud_sub = self.home_cloud_sub;
        let mut tag_filter = self.home_tag_filter.clone();
        let mut nav = self.home_nav;
        let mut search = std::mem::take(&mut self.home_search);
        let mut drawer_open = self.message_drawer_open;
        // 顶栏账号入口的本帧矩形与点击结果（闭包里只记局部变量，函数末尾再落到 self.account）。
        let mut account_btn: Option<(egui::Rect, bool)> = None;
        let recent = self.config.recent.clone();
        let starred = self.config.starred.clone();
        let file_tags = self.config.file_tags.clone();
        let custom_tags = self.config.custom_tags.clone();
        let folder_view: Option<(&str, PathBuf, bool)> = match nav {
            HOME_NAV_WORKSPACE => Some((
                "工作空间",
                workspace::resolve_workspace(self.config.workspace.as_deref()),
                true,
            )),
            HOME_NAV_DESKTOP => Some(("桌面", workspace::desktop_dir(), false)),
            HOME_NAV_DOCUMENTS => Some(("文稿", workspace::documents_dir(), false)),
            _ => None,
        };
        let home_tree = if folder_view.is_some() {
            self.home_tree.clone()
        } else {
            Vec::new()
        };
        // 侧栏底部用户信息（真实账号昵称 / 云盘配额，未登录或未连接时降级显示）。
        let sidebar_user = self
            .account
            .account
            .as_ref()
            .map(|a| a.user.display_name().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                std::env::var("USER")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "本地用户".to_string())
            });
        let sidebar_plan = match self.cloud.quota.as_ref() {
            Some(q) => match q.quota_bytes {
                Some(total) => format!("空间已同步 · {}", format_file_size(total)),
                None => format!("空间已同步 · 已用 {}", format_file_size(q.bytes_used)),
            },
            None if self.account.account.is_some() => "空间已同步 · 云盘待连接".to_string(),
            None => "本地工作空间".to_string(),
        };
        let sidebar_online = !self.cloud.sync_state.offline;
        let sidebar_avatar_name = sidebar_user.clone();
        let ftp_state = &mut self.home_ftp;
        let guangya_state = &mut self.home_guangyapan;
        let cloud_state = &mut self.cloud;
        let mut cloud_open_settings = false;
        let mut cloud_login = false;
        // 云文件里双击 .md 时，无感下载到工作空间（未配置则默认 ~/Markd）。
        let ftp_workspace_dir = workspace::resolve_workspace(self.config.workspace.as_deref());
        let theme = &self.theme;
        let icons = &mut self.icons;

        // 左/右外距 0.5 cm：CentralPanel 已自带 8pt 内缩，这里把差额补足，
        // 让左侧盒子到窗口左缘的留白约为物理 0.5 cm。
        let avail = ui.available_rect_before_wrap();
        let outer_pad = markd_platform::display::cm_to_pt_for_window(ctx, 0.5).clamp(12.0, 36.0);
        let outer_extra = (outer_pad - 8.0).max(0.0);
        let full = egui::Rect::from_min_max(
            egui::pos2(avail.left() + outer_extra, avail.top()),
            egui::pos2(avail.right() - outer_extra, avail.bottom()),
        );
        let gap = 8.0;
        let rail_w = if self.home_rail_width > 0.0 {
            self.home_rail_width.clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W)
        } else {
            rail_width(ctx)
        };
        let top_h = 64.0;
        let top_rect = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), top_h));
        let lower_top = top_rect.bottom() + gap;
        let lower_rect = egui::Rect::from_min_max(egui::pos2(full.left(), lower_top), full.max);
        let left_rect =
            egui::Rect::from_min_size(lower_rect.min, egui::vec2(rail_w, lower_rect.height()));
        let right_rect = egui::Rect::from_min_max(
            egui::pos2(left_rect.right() + gap, lower_rect.top()),
            lower_rect.max,
        );

        // 占住整块可用区域，避免 CentralPanel 认为内容只有局部高度。
        ui.allocate_space(avail.size());
        let pal = HomePalette::new(theme);
        let painter = ui.painter();
        // 页面底色比卡片深一档，三块卡片才有「浮起来」的层次；卡片本身只靠实底 + 细描边，
        // 不叠模糊阴影，边界保持干净。
        painter.rect_filled(avail, 0.0, pal.page);
        let box_stroke = egui::Stroke::new(1.0, pal.card_border);
        for rect in [top_rect, right_rect] {
            painter.rect_filled(rect, egui::CornerRadius::same(8), pal.card);
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(8),
                box_stroke,
                egui::StrokeKind::Inside,
            );
        }
        // 左侧改成圆角浮动导航卡片（对齐 sidebar.html 原型）。
        paint_home_sidebar_card(ui, left_rect, &pal, theme.kind.is_dark());

        // ---------------- 上半部分：品牌 + 搜索 + 常用功能 ----------------
        // 参考图拆成左（Markd 图标与文字）、中（搜索框）、右（通知/侧栏/客服/
        // 设置/徽章/头像）三列，列宽按顶栏总宽自适应。
        let inner_top = top_rect.shrink2(egui::vec2(16.0, 8.0));
        let brand_w = 175.0_f32.min(inner_top.width() * 0.24);
        let right_w = 230.0_f32.min(inner_top.width() * 0.36);
        let brand_rect =
            egui::Rect::from_min_size(inner_top.min, egui::vec2(brand_w, inner_top.height()));
        let tools_rect = egui::Rect::from_min_size(
            egui::pos2(inner_top.right() - right_w, inner_top.top()),
            egui::vec2(right_w, inner_top.height()),
        );
        let mid_rect = egui::Rect::from_min_max(
            egui::pos2(brand_rect.right() + 8.0, inner_top.top()),
            egui::pos2(tools_rect.left() - 8.0, inner_top.bottom()),
        );

        // 左：品牌——渐变圆角方块里一个 M，后面跟 Markd 字标。
        let logo = egui::Rect::from_center_size(
            egui::pos2(brand_rect.left() + 16.0, brand_rect.center().y),
            egui::vec2(32.0, 32.0),
        );
        paint_gradient_rounded(ui.painter(), logo, 10, pal.primary, pal.primary2);
        ui.painter().text(
            logo.center(),
            egui::Align2::CENTER_CENTER,
            "M",
            theme.bold_fmt(18.0, pal.on_primary).font_id,
            pal.on_primary,
        );
        let word_rect = egui::Rect::from_min_max(
            egui::pos2(logo.right() + 10.0, brand_rect.top()),
            brand_rect.max,
        );
        let mut brand_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(word_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        brand_ui.horizontal_centered(|ui| {
            ui.label(RichText::new("Markd").size(21.0).strong().color(pal.ink));
        });

        // 中：搜索框（放大镜图标 + 输入框），聚焦时描边换成强调色并加一圈细环。
        let mut mid_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(mid_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        mid_ui.horizontal_centered(|ui| {
            // 宽度比原来收窄一点（620 → 600），给右侧功能区留出间隙。
            let base_w = (mid_rect.width() - 16.0).clamp(240.0, 600.0);
            // 左缘尽量对齐下面右侧盒子的左边框，空间不够时再退回中列范围内。
            let max_x = (mid_rect.right() - base_w).max(mid_rect.left());
            let search_x = right_rect.left().clamp(mid_rect.left(), max_x);
            let search_w = base_w.min((mid_rect.right() - search_x).max(240.0));
            ui.add_space((search_x - mid_rect.left()).max(0.0));
            let (field, _) =
                ui.allocate_exact_size(egui::vec2(search_w, 38.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(field, egui::CornerRadius::same(10), pal.field);
            let mut field_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(field.shrink2(egui::vec2(14.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let mut focused = false;
            field_ui.horizontal_centered(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                toolbar_icon(ui.painter(), icon_rect, pal.muted, "search");
                ui.add_space(8.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut search)
                        .frame(egui::Frame::NONE)
                        .hint_text(RichText::new("搜索文件、模板…").size(15.0).color(pal.muted))
                        .desired_width(ui.available_width()),
                );
                focused = resp.has_focus();
            });
            if focused {
                ui.painter().rect_stroke(
                    field,
                    egui::CornerRadius::same(10),
                    egui::Stroke::new(1.5, pal.primary),
                    egui::StrokeKind::Inside,
                );
                ui.painter().rect_stroke(
                    field.expand(2.5),
                    egui::CornerRadius::same(12),
                    egui::Stroke::new(2.0, pal.primary.gamma_multiply(0.22)),
                    egui::StrokeKind::Outside,
                );
            } else {
                ui.painter().rect_stroke(
                    field,
                    egui::CornerRadius::same(10),
                    egui::Stroke::new(1.0, pal.field_border),
                    egui::StrokeKind::Inside,
                );
            }
        });

        // 右：通知 / 右侧边栏 / 客服 / 调节设置 / 徽章 / 头像。
        let mut tools_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(tools_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        tools_ui.horizontal_centered(|ui| {
            ui.add_space(2.0);
            // 最右侧是账号入口：未登录为渐变「登录」胶囊，已登录为头像 + 昵称胶囊。
            let (account_rect, account_clicked) =
                super::account::home_account_button(ui, theme, self.account.account.as_ref());
            account_btn = Some((account_rect, account_clicked));
        });

        // ---------------- 下半部分左侧：圆角浮动导航卡片 ----------------
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        let sidebar_pad_x = 12.0;
        let button_h = 34.0;
        let footer_h = 56.0;
        left_ui.add_space(14.0);
        let (btn_row_rect, _) = left_ui
            .allocate_exact_size(egui::vec2(left_rect.width(), button_h), egui::Sense::hover());
        let btn_gap = 8.0;
        let btn_w = ((left_rect.width() - sidebar_pad_x * 2.0 - btn_gap) * 0.5).max(40.0);
        let new_rect = egui::Rect::from_min_size(
            egui::pos2(left_rect.left() + sidebar_pad_x, btn_row_rect.top()),
            egui::vec2(btn_w, button_h),
        );
        let open_rect = egui::Rect::from_min_size(
            egui::pos2(new_rect.right() + btn_gap, btn_row_rect.top()),
            egui::vec2(btn_w, button_h),
        );
        {
            let mut new_ui = left_ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(new_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            if home_action_button(
                &mut new_ui,
                theme,
                &pal,
                icons,
                "ui:add",
                "新建",
                button_h,
                HomeButtonStyle::Primary,
            )
            .clicked()
            {
                act = Some(HomeAction::New);
            }
            let mut open_ui = left_ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(open_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            if home_action_button(
                &mut open_ui,
                theme,
                &pal,
                icons,
                "arch:folder-4-line",
                "打开",
                button_h,
                HomeButtonStyle::Secondary,
            )
            .clicked()
            {
                act = Some(HomeAction::OpenFile);
            }
        }
        left_ui.add_space(4.0);

        // 导航滚动区：按钮与底部用户信息条固定，中间导航列表独立滚动。
        let scroll_h = (left_rect.height() - 14.0 - button_h - 4.0 - footer_h).max(80.0);
        apply_home_scroll_style(&mut left_ui, theme);
        egui::ScrollArea::vertical()
            .id_salt("home_nav_scroll")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(&mut left_ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: sidebar_pad_x as i8,
                        right: sidebar_pad_x as i8,
                        top: 0,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        // 导航区：按分组排布，组间两端淡出分隔线；行高 36 / 圆角 10 /
                        // 13pt 字号，选中态为浅紫渐变底 + 左侧 3px 指示条。
                        let mut idx = 0usize;
                        for (si, section) in HOME_NAV_SECTIONS.iter().enumerate() {
                            let section_first = idx;
                            idx += section.items.len();
                            if si > 0 {
                                ui.add_space(12.0);
                                sidebar_fade_divider(ui, &pal);
                                ui.add_space(11.0);
                            } else {
                                ui.add_space(4.0);
                            }
                            let row_w = nav_row_width(ui.available_width());
                            if let Some((_icon, group)) = section.collapsible {
                                let expanded = nav_groups[group];
                                let title = section.title.unwrap_or("");
                                let resp = nav_section_header(ui, &pal, row_w, title, expanded);
                                if resp.clicked() {
                                    nav_groups[group] = !expanded;
                                }
                                if !expanded {
                                    continue;
                                }
                            } else if let Some(title) = section.title {
                                nav_section_label(ui, &pal, row_w, title);
                            }
                            ui.add_space(4.0);
                            // 分组体：左侧缩进 14px，条目间距 2px。
                            idx = section_first;
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: 14,
                                    right: 0,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for (icon, label) in section.items {
                                        let row_w = nav_row_width(ui.available_width());
                                        let sub_row_w = nav_row_width(ui.available_width() + 14.0);
                                        let is_cloud = *label == "云文件";
                                        let selected = if is_cloud {
                                            nav == idx
                                        } else {
                                            idx != HOME_NAV_MARKDAI
                                                && nav == idx
                                                && (*label != "标签" || tag_filter.is_none())
                                        };
                                        let resp = nav_row(
                                            ui, theme, &pal, icons, row_w, icon, label, selected,
                                        );
                                        if *label == "标签" {
                                            let chev =
                                                if selected { pal.side_accent } else { pal.side_chev_soft };
                                            draw_collapse_chevron(
                                                ui.painter(),
                                                resp.rect,
                                                &pal,
                                                chev,
                                                tags_expanded,
                                            );
                                        } else if is_cloud {
                                            let chev =
                                                if selected { pal.side_accent } else { pal.side_chev_soft };
                                            draw_collapse_chevron(
                                                ui.painter(),
                                                resp.rect,
                                                &pal,
                                                chev,
                                                cloud_expanded,
                                            );
                                        }
                                        if resp.clicked() {
                                            if idx == HOME_NAV_MARKDAI {
                                                // 打开 MarkdAI 内置标签页；不高亮该行、不改 home_nav，
                                                // 回到主界面时仍停在原来的首页子页面。
                                                act = Some(HomeAction::OpenMarkdAi);
                                            } else if *label == "标签" {
                                                nav = idx;
                                                tag_filter = None;
                                                tags_expanded = !tags_expanded;
                                            } else if is_cloud {
                                                nav = idx;
                                                tag_filter = None;
                                                cloud_expanded = !cloud_expanded;
                                            } else {
                                                nav = idx;
                                                tag_filter = None;
                                                if *label == "工作空间" {
                                                    act = Some(HomeAction::OpenWorkspace);
                                                } else if *label == "桌面" {
                                                    act = Some(HomeAction::OpenLocalFolder(
                                                        HOME_NAV_DESKTOP,
                                                    ));
                                                } else if *label == "文稿" {
                                                    act = Some(HomeAction::OpenLocalFolder(
                                                        HOME_NAV_DOCUMENTS,
                                                    ));
                                                }
                                            }
                                        }
                                        if is_cloud && cloud_expanded {
                                            let start_y = ui.cursor().min.y;
                                            let end_y = start_y + 3.0 * 32.0 + 2.0 * 2.0;
                                            let line_x = ui.cursor().min.x + 8.0;
                                            ui.painter().line_segment(
                                                [
                                                    egui::pos2(line_x, start_y),
                                                    egui::pos2(line_x, end_y),
                                                ],
                                                egui::Stroke::new(1.0, pal.side_line),
                                            );
                                            for (sub, sub_icon, sub_label) in [
                                                (HOME_CLOUD_SUB_MARKD, "arch:cloud", "Markd 云盘"),
                                                (HOME_CLOUD_SUB_FTP, "arch:cloud", "云服务器"),
                                                (HOME_CLOUD_SUB_DRIVE, "arch:folder-4-line", "光压网盘"),
                                            ] {
                                                let child_sel =
                                                    nav == HOME_NAV_CLOUD && cloud_sub == sub;
                                                if cloud_sub_nav_row(
                                                    ui, &pal, icons, sub_row_w, sub_icon,
                                                    sub_label, child_sel,
                                                )
                                                .clicked()
                                                {
                                                    nav = HOME_NAV_CLOUD;
                                                    cloud_sub = sub;
                                                    tag_filter = None;
                                                }
                                            }
                                        }
                                        if *label == "标签" && tags_expanded {
                                            // 用户自己输入的标签也列在默认色之后，保持之前自定义标签可用。
                                            let mut custom: Vec<String> = file_tags
                                                .values()
                                                .flatten()
                                                .chain(custom_tags.iter())
                                                .filter(|t| default_tag_color(t).is_none())
                                                .cloned()
                                                .collect();
                                            custom.sort();
                                            custom.dedup();
                                            let total = DEFAULT_TAGS.len() + custom.len();
                                            let start_y = ui.cursor().min.y;
                                            let end_y = start_y
                                                + total as f32 * 32.0
                                                + total.saturating_sub(1) as f32 * 2.0;
                                            let line_x = ui.cursor().min.x + 8.0;
                                            ui.painter().line_segment(
                                                [
                                                    egui::pos2(line_x, start_y),
                                                    egui::pos2(line_x, end_y),
                                                ],
                                                egui::Stroke::new(1.0, pal.side_line),
                                            );
                                            for (tag, color) in DEFAULT_TAGS {
                                                let child_sel = nav == HOME_NAV_TAG
                                                    && tag_filter.as_deref() == Some(tag);
                                                if tag_nav_row(
                                                    ui, &pal, sub_row_w, tag, color, child_sel,
                                                )
                                                .clicked()
                                                {
                                                    nav = HOME_NAV_TAG;
                                                    tag_filter = Some(tag.to_string());
                                                }
                                            }
                                            for tag in custom {
                                                let child_sel = nav == HOME_NAV_TAG
                                                    && tag_filter.as_deref() == Some(tag.as_str());
                                                if tag_nav_row(
                                                    ui, &pal, sub_row_w, &tag, TAG_BLUE, child_sel,
                                                )
                                                .clicked()
                                                {
                                                    nav = HOME_NAV_TAG;
                                                    tag_filter = Some(tag);
                                                }
                                            }
                                        }
                                        idx += 1;
                                    }
                                });
                        }
                    });
            });

        // 底部用户信息条固定贴底（不随导航滚动）。
        paint_home_sidebar_foot(
            ui.painter(),
            left_rect,
            &pal,
            &sidebar_avatar_name,
            &sidebar_plan,
            sidebar_online,
        );

        // ---------------- 下半部分右侧：显示区 ----------------
        // 整个右侧区域都留给文件列表 / 内容，底部不再保留汇总提示栏。
        let right_inner = right_rect.shrink2(egui::vec2(12.0, 8.0));
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_inner)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        apply_home_scroll_style(&mut right_ui, theme);
        egui::ScrollArea::vertical()
            .id_salt("home_recent_scroll")
            .auto_shrink([false, false])
            .show(&mut right_ui, |ui| {
                if let Some((title, path, is_workspace)) = folder_view.clone() {
                    workspace_page(
                        ui,
                        theme,
                        icons,
                        title,
                        &home_tree,
                        &path,
                        is_workspace,
                        &mut act,
                    );
                    return;
                }
                if nav == HOME_NAV_STAR {
                    starred_page(
                        ui,
                        theme,
                        &pal,
                        icons,
                        &starred,
                        &mut type_filter,
                        &mut sort,
                        &mut act,
                    );
                    return;
                }
                if nav == HOME_NAV_CLOUD {
                    if cloud_sub == HOME_CLOUD_SUB_MARKD {
                        for a in markd_ui_cloud::cloud_page(ui, theme, icons, cloud_state) {
                            match a {
                                markd_ui_cloud::CloudPageAction::ManageProviders => cloud_open_settings = true,
                                markd_ui_cloud::CloudPageAction::LoginOfficial => cloud_login = true,
                                markd_ui_cloud::CloudPageAction::None => {}
                            }
                        }
                    } else if cloud_sub == HOME_CLOUD_SUB_DRIVE {
                        home_guangyapan::guangya_page(ui, ctx, theme, icons, guangya_state);
                    } else {
                        home_ftp::ftp_page(ui, ctx, theme, icons, ftp_state, &ftp_workspace_dir);
                    }
                    return;
                }
                if nav == HOME_NAV_TEAM {
                    for a in markd_ui_cloud::team_space_page(ui, theme, cloud_state) {
                        match a {
                            markd_ui_cloud::CloudPageAction::ManageProviders => cloud_open_settings = true,
                            markd_ui_cloud::CloudPageAction::LoginOfficial => cloud_login = true,
                            markd_ui_cloud::CloudPageAction::None => {}
                        }
                    }
                    return;
                }
                if nav == HOME_NAV_TAG {
                    tags_page(
                        ui,
                        theme,
                        &file_tags,
                        &custom_tags,
                        tag_filter.as_deref(),
                        &mut act,
                    );
                    return;
                }
                let drive_item = (HOME_NAV_DRIVE_FIRST..=HOME_NAV_DRIVE_LAST).contains(&nav);
                if matches!(nav, HOME_NAV_SHARE | HOME_NAV_CLOUD) || drive_item {
                    let msg = if nav == HOME_NAV_CLOUD || drive_item {
                        "正在开发中，请稍后"
                    } else {
                        "功能开发中，请稍后"
                    };
                    empty_state(
                        ui,
                        &pal,
                        "bulb",
                        msg,
                        "这块功能还在打磨，先回「最近」看看手头的文档。",
                    );
                    return;
                }
                // 先把行数据算出来：标题右侧的数量胶囊要按筛选后的结果计数。
                let needle = search.trim().to_lowercase();
                let wanted = match type_filter {
                    1 => "本地文件",
                    2 => "云盘文件",
                    3 => "其他文件",
                    _ => "",
                };
                let mut rows: Vec<RecentRow> = Vec::new();
                for p in &recent {
                    let row = recent_row_from_path(p);
                    if !needle.is_empty() && !row.name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if !wanted.is_empty() && row.file_type != wanted {
                        continue;
                    }
                    rows.push(row);
                }
                match sort {
                    1 => rows.sort_by(|a, b| a.name.cmp(&b.name)),
                    2 => rows.sort_by(|a, b| b.bytes.cmp(&a.bytes)),
                    // 默认按最近编辑时间倒序，最新编辑的排在最前。
                    _ => rows.sort_by(|a, b| {
                        b.modified
                            .cmp(&a.modified)
                            .then_with(|| a.name.cmp(&b.name))
                    }),
                }

                ui.horizontal(|ui| {
                    ui.label(RichText::new("最近文档").size(18.0).strong().color(pal.ink));
                    ui.add_space(8.0);
                    if !recent_hidden {
                        count_pill(ui, &pal, &rows.len().to_string());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("清空最近").size(13.0).color(pal.muted),
                                )
                                .frame(false),
                            )
                            .on_hover_text("清空最近打开的记录")
                            .clicked()
                        {
                            act = Some(HomeAction::ClearRecent);
                        }
                        ui.add_space(6.0);
                        let hide_label = if recent_hidden {
                            "显示最近"
                        } else {
                            "隐藏最近"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(hide_label).size(13.0).color(pal.muted),
                                )
                                .frame(false),
                            )
                            .on_hover_text(if recent_hidden {
                                "重新显示最近的文件"
                            } else {
                                "一键隐藏最近的文件"
                            })
                            .clicked()
                        {
                            recent_hidden = !recent_hidden;
                        }
                    });
                });
                ui.add_space(10.0);
                if recent_hidden {
                    empty_state(
                        ui,
                        &pal,
                        "clock",
                        "最近文件已隐藏",
                        "点右上角「显示最近」重新显示最近打开的文档。",
                    );
                    return;
                }

                // 列宽：名称列自适应，其余四列固定宽度，表头与数据行共用同一组列宽。
                let cols = FileTableCols::from_width(ui.available_width());
                if file_table_header(ui, &pal, &cols, &mut type_filter, "home_file_type_filter") {
                    sort = 0;
                }
                ui.add_space(8.0);

                if rows.is_empty() {
                    if needle.is_empty() && type_filter == 0 {
                        empty_state(
                            ui,
                            &pal,
                            "file",
                            "还没有打开过文件",
                            "点左侧「新建」开始写作，或「打开」导入已有的 Markdown 文档。",
                        );
                    } else {
                        empty_state(
                            ui,
                            &pal,
                            "search",
                            "没有匹配的文件",
                            "换个关键词或文件类型筛选条件试试。",
                        );
                    }
                    return;
                }
                for row in &rows {
                    let path_key = row.path.to_string_lossy().to_string();
                    let is_starred = starred.iter().any(|s| s == &path_key);
                    file_row(
                        ui, theme, &pal, icons, row, &cols, is_starred, true, &mut act,
                    );
                }
            });

        // 左栏与右栏之间的分隔条：拖动调整功能栏宽度。
        let resize_rect = egui::Rect::from_min_max(
            egui::pos2(left_rect.right() - 2.0, left_rect.top()),
            egui::pos2(right_rect.left() + 2.0, left_rect.bottom()),
        );
        let resize_resp = ui.interact(
            resize_rect,
            ui.scope_id().with("home_rail_resize"),
            egui::Sense::drag(),
        );
        if resize_resp.hovered() || resize_resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resize_resp.dragged() {
            let next =
                (rail_w + resize_resp.drag_delta().x).clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W);
            self.home_rail_width = next;
            ctx.request_repaint();
        }

        // ---------------- 右侧消息抽屉 ----------------
        // 点击顶栏通知按钮后，从窗口右侧缓缓滑出覆盖在内容区之上。
        let drawer_t = ctx.animate_bool_with_time(
            egui::Id::unique("home_message_drawer_anim"),
            drawer_open,
            0.22,
        );
        if drawer_t > 0.001 {
            let drawer_w = 340.0_f32.min(full.width() * 0.42);
            let margin = 8.0;
            let open_x = full.right() - margin - drawer_w;
            let closed_x = full.right() + 4.0;
            let x = closed_x + (open_x - closed_x) * drawer_t;
            let y = lower_top;
            let h = (full.bottom() - y - margin).max(120.0);
            egui::Area::new(egui::Id::unique("home_message_drawer_area"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(x, y))
                .show(ctx, |ui| {
                    let frame = egui::Frame::new()
                        .fill(pal.card)
                        .stroke(egui::Stroke::new(1.0, pal.card_border))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(14));
                    frame.show(ui, |ui| {
                        ui.set_min_size(egui::vec2(drawer_w - 28.0, h - 28.0));
                        ui.set_max_width(drawer_w - 28.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("消息").size(18.0).strong().color(theme.text));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if drawer_icon_button(ui, theme, "close_x", "关闭").clicked()
                                    {
                                        drawer_open = false;
                                    }
                                    drawer_icon_button(ui, theme, "gear", "消息设置");
                                    drawer_icon_button(ui, theme, "pin", "置顶");
                                },
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);
                        let colors = [
                            egui::Color32::from_rgb(220, 140, 70),
                            egui::Color32::from_rgb(150, 90, 220),
                            egui::Color32::from_rgb(80, 120, 230),
                            egui::Color32::from_rgb(70, 160, 230),
                            egui::Color32::from_rgb(70, 180, 220),
                            egui::Color32::from_rgb(120, 110, 230),
                        ];
                        apply_home_scroll_style(ui, theme);
                        egui::ScrollArea::vertical()
                            .id_salt("message_drawer_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (i, color) in colors.into_iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let (avatar, _) = ui.allocate_exact_size(
                                            egui::vec2(36.0, 36.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            avatar,
                                            egui::CornerRadius::same(9),
                                            color,
                                        );
                                        ui.add_space(10.0);
                                        ui.vertical(|ui| {
                                            ui.add_space(2.0);
                                            let w1 = 110.0 + (i % 3) as f32 * 22.0;
                                            let (l1, _) = ui.allocate_exact_size(
                                                egui::vec2(w1, 10.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                l1,
                                                egui::CornerRadius::same(5),
                                                theme.dim.gamma_multiply(0.36),
                                            );
                                            ui.add_space(8.0);
                                            let w2 = 200.0 - (i % 2) as f32 * 34.0;
                                            let (l2, _) = ui.allocate_exact_size(
                                                egui::vec2(w2, 8.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                l2,
                                                egui::CornerRadius::same(4),
                                                theme.dim.gamma_multiply(0.22),
                                            );
                                        });
                                    });
                                    ui.add_space(18.0);
                                }
                            });
                    });
                });
        }

        if cloud_open_settings {
            self.settings.open_cloud_page(ctx);
        }
        if cloud_login {
            self.account.open_login();
        }
        self.message_drawer_open = drawer_open;
        self.home_search = search;
        self.home_sort = sort;
        self.home_type_filter = type_filter;
        self.home_recent_hidden = recent_hidden;
        self.home_tags_expanded = tags_expanded;
        self.home_cloud_expanded = cloud_expanded;
        self.home_nav_groups = nav_groups;
        self.home_cloud_sub = cloud_sub;
        self.home_tag_filter = tag_filter;
        self.home_nav = nav;
        if let Some((_rect, clicked)) = account_btn {
            if clicked {
                if self.account.account.is_some() {
                    // 已登录：像 WPS 一样新开「个人中心」标签页。
                    self.open_profile_tab();
                } else {
                    self.account.open_login();
                }
            }
        }
        act
    }
}
