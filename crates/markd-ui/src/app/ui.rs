//! 顶层界面：菜单栏、工具条、标签栏、侧栏与状态栏。

use super::*;

/// 浏览器式标签宽度：标签少时保持固定宽度，超出可用空间后所有标签等宽收缩，
/// 直到 [`TAB_CHIP_MIN_WIDTH`]；只有连最小宽度都放不下时才由调用方退回省略号。
pub(super) fn tab_chip_width(available: f32, count: usize) -> f32 {
    if count == 0 {
        return TAB_CHIP_WIDTH;
    }
    let gaps = TAB_CHIP_GAP * count.saturating_sub(1) as f32;
    let fit = ((available - gaps) / count as f32).max(0.0);
    fit.min(TAB_CHIP_WIDTH).max(TAB_CHIP_MIN_WIDTH)
}

/// 画一个 Chrome 式活动标签外形：顶部两角圆角、底边平直贴到标题栏底缘，
/// 底部左右各补一块向外鼓出的凹弧过渡，使标签与下方同色区域连成一体。
/// `strip` 的底边必须落在下方同色区域的顶边上。
pub(super) fn paint_active_tab_shape(
    painter: &egui::Painter,
    strip: egui::Rect,
    bg: egui::Color32,
    fillet: f32,
) {
    painter.rect_filled(
        strip,
        egui::CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        bg,
    );
    let bottom = strip.bottom();
    // 左下外鼓圆角：圆心在标签左外侧、底边上方 fillet 处。
    let left_center = egui::pos2(strip.left() - fillet, bottom - fillet);
    let mut left_pts = Vec::with_capacity(10);
    for k in 0..=8 {
        let a = std::f32::consts::FRAC_PI_2 * (k as f32 / 8.0);
        left_pts.push(egui::pos2(
            left_center.x + fillet * a.cos(),
            left_center.y + fillet * a.sin(),
        ));
    }
    left_pts.push(egui::pos2(strip.left(), bottom));
    painter.add(egui::Shape::convex_polygon(
        left_pts,
        bg,
        egui::Stroke::NONE,
    ));
    // 右下外鼓圆角：与左侧镜像。
    let right_center = egui::pos2(strip.right() + fillet, bottom - fillet);
    let mut right_pts = Vec::with_capacity(10);
    for k in 0..=8 {
        let a = std::f32::consts::PI - std::f32::consts::FRAC_PI_2 * (k as f32 / 8.0);
        right_pts.push(egui::pos2(
            right_center.x + fillet * a.cos(),
            right_center.y + fillet * a.sin(),
        ));
    }
    right_pts.push(egui::pos2(strip.right(), bottom));
    painter.add(egui::Shape::convex_polygon(
        right_pts,
        bg,
        egui::Stroke::NONE,
    ));
}

/// 在 `rect` 上画一层从左透明过渡到 `bg` 的横向渐变，用于长标题右缘弱化。
fn paint_right_fade(painter: &egui::Painter, rect: egui::Rect, bg: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    let transparent = egui::Color32::from_rgba_premultiplied(0, 0, 0, 0);
    for (pos, color) in [
        (rect.left_top(), transparent),
        (rect.right_top(), bg),
        (rect.left_bottom(), transparent),
        (rect.right_bottom(), bg),
    ] {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(egui::Shape::mesh(mesh));
}

/// 标签页盒子与「+ 新建」盒子共用的底色：浅色主题为 #F3F3F3（theme.panel），
/// 两者必须完全一致，不能各自用 `border.gamma_multiply` 造成深浅不同步。
fn tab_chip_bg(theme: &crate::theme::Theme, hovered: bool) -> Color32 {
    if hovered {
        theme.panel.lerp_to_gamma(theme.border, 0.55)
    } else {
        theme.panel
    }
}

/// 标题栏右上角图标按钮的悬停底色：浅色沿用终端按钮的 #E9E9E9，深色跟随主题。
fn titlebar_icon_hover_bg(theme: &crate::theme::Theme) -> Color32 {
    if theme.kind.is_dark() {
        theme.border
    } else {
        Color32::from_rgb(0xE9, 0xE9, 0xE9)
    }
}

/// 画标题栏的 VIP 标志：金色六边形徽章 + 深棕「VIP」字样。
fn paint_titlebar_vip(painter: &egui::Painter, rect: egui::Rect, hovered: bool) {
    let c = rect.center();
    let w = rect.width() * 0.5;
    let h = rect.height() * 0.5;
    let pts = vec![
        egui::pos2(c.x - w, c.y),
        egui::pos2(c.x - w * 0.58, c.y - h),
        egui::pos2(c.x + w * 0.58, c.y - h),
        egui::pos2(c.x + w, c.y),
        egui::pos2(c.x + w * 0.58, c.y + h),
        egui::pos2(c.x - w * 0.58, c.y + h),
    ];
    let fill = if hovered {
        Color32::from_rgb(0xFF, 0xD6, 0x66)
    } else {
        Color32::from_rgb(0xF5, 0xBA, 0x49)
    };
    painter.add(egui::Shape::convex_polygon(
        pts,
        fill,
        egui::Stroke::new(1.0, Color32::from_rgb(0xFF, 0xEE, 0xB0)),
    ));
    painter.text(
        c,
        egui::Align2::CENTER_CENTER,
        "VIP",
        egui::FontId::new(8.0, egui::FontFamily::Name("markd-bold".into())),
        Color32::from_rgb(0x5A, 0x36, 0x00),
    );
}

/// 画标题栏的占位头像：靛紫圆形底 + 白色人像剪影 + 浅色描边（悬停亮起强调色环）。
fn paint_titlebar_avatar(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    theme: &crate::theme::Theme,
    hovered: bool,
) {
    let base = Color32::from_rgb(0x63, 0x66, 0xF1);
    let top = Color32::from_rgb(0x8B, 0x8D, 0xFF);
    painter.circle_filled(center, radius, base);
    // 左上淡紫高光，给圆形头像一点层次（仍是纯代码绘制，不依赖外部图片）。
    painter.circle_filled(
        egui::pos2(center.x - radius * 0.22, center.y - radius * 0.34),
        radius * 0.62,
        top.gamma_multiply(0.55),
    );
    let fg = Color32::from_rgb(0xFF, 0xFF, 0xFF);
    // 头
    painter.circle_filled(
        egui::pos2(center.x, center.y - radius * 0.18),
        radius * 0.29,
        fg,
    );
    // 肩：一个收敛在圆内的椭圆
    let mut shoulders = Vec::with_capacity(20);
    for k in 0..20 {
        let a = std::f32::consts::TAU * k as f32 / 20.0;
        shoulders.push(egui::pos2(
            center.x + radius * 0.56 * a.cos(),
            center.y + radius * 0.48 + radius * 0.38 * a.sin(),
        ));
    }
    painter.add(egui::Shape::convex_polygon(
        shoulders,
        fg,
        egui::Stroke::NONE,
    ));
    let ring = if hovered {
        theme.accent
    } else {
        theme.panel.lerp_to_gamma(Color32::WHITE, 0.45)
    };
    painter.circle_stroke(center, radius - 0.75, egui::Stroke::new(1.5, ring));
}

impl MarkdApp {
    /// 固定在窗口最顶部的单行菜单栏（VS Code 风格）。
    /// macOS 下这一行同时充当标题栏：系统红绿灯浮在左端，快捷按钮紧跟其右侧。
    pub(super) fn menubar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use egui::{Align2, FontId};
        ui.style_mut().interaction.selectable_labels = false;
        let pal = super::paint::ToolbarPalette::from_dark(self.theme.kind.is_dark());
        // 关闭工具条时没有卡片承接，活动标签仍要跟正文底色一致。
        let active_tab_bg = if self.config.show_toolbar {
            pal.card
        } else {
            self.theme.bg
        };
        let chosen: Option<Command> = None;
        // 标题栏上的点击默认不该抢走编辑区焦点：和工具条一样记下本次点击与
        // 点击前的弹窗快照，帧末再决定要不要把焦点还给活动块。否则点一下
        // 空白处/标签，TextEdit 失焦，后续重新聚焦可能把视口拉回文档开头。
        let mut clicked = false;
        let surfaces_before = self.focus_surfaces();
        let active_before = self.active;
        // 标题栏比默认高（约 1 cm）：用 horizontal_centered 让文档名、图标和拖动区
        // 在整行里垂直居中，跟 macOS 红绿灯的中心对齐；普通 horizontal 只按内容高度排，
        // 会把它们全部顶到上边缘。
        ui.horizontal_centered(|ui| {
            // 给 macOS 系统红绿灯按钮留出空间；其它平台只用常规边距。
            ui.add_space(if cfg!(target_os = "macos") { 78.0 } else { 4.0 });
            // 设置入口已移到「Markd」菜单与 Cmd/Ctrl+,，标题栏左侧不再放齿轮按钮。
            // 「首页」和「+ 新建」入口已收进这一行，编辑区上方不再重复放。
            // macOS 的菜单已移到屏幕左上角的系统菜单栏，窗口内不再重复显示。
            if !cfg!(target_os = "macos") {
                for (label, kind) in [
                    ("文件", MenuKind::File),
                    ("编辑", MenuKind::Edit),
                    ("段落", MenuKind::Paragraph),
                    ("格式", MenuKind::Format),
                    ("视图", MenuKind::View),
                    ("主题", MenuKind::Theme),
                    ("窗口", MenuKind::Window),
                    ("帮助", MenuKind::Help),
                ] {
                    if ui
                        .add(egui::Button::new(label).frame(false))
                        .on_hover_cursor(egui::CursorIcon::Default)
                        .clicked()
                    {
                        let active = self.menu == Some(kind);
                        self.menu = if active { None } else { Some(kind) };
                        self.menu_guard = self.menu.is_some();
                        clicked = true;
                    }
                }
                ui.separator();
            }
            // 标题栏只留一个入口：点它回到主界面（欢迎页 + 最近打开）。
            // 字号显式写 14：默认正文字号在这条 24pt 高的按钮里显得偏小。
            // 选中态底色用 theme.bg 与下方主界面页面同色，和活动标签的
            // 「一体化」画法保持同一视觉语言。
            // 占位仍然只占 24pt（标题栏这一行的排布不变），但按钮实际画在
            // 和活动标签完全相同的矩形里：顶部上移 2pt、底边贴到标题栏底缘。
            // 之前 add_sized(24) 让这块盒子只有 24pt，旁边的活动标签是 33.5pt，
            // 肉眼看就是两个盒子高度不一样。
            let (home_slot, _) =
                ui.allocate_exact_size(egui::vec2(HOME_BUTTON_WIDTH, 24.0), egui::Sense::hover());
            let home_rect = egui::Rect::from_min_max(
                egui::pos2(home_slot.left(), home_slot.top() - 2.0),
                egui::pos2(home_slot.right(), TITLEBAR_HEIGHT),
            );
            // 自己画底色和文字，不再用 Button：Button 放进 33.5pt 的 put 里会
            // 把整行交叉高度撑大，旁边的标签反而被挤下去，两块盒子又不对齐。
            if self.home {
                // 主界面激活时与活动标签同一套 Chrome 式外形：底部凹弧过渡
                // 与下方同色区域融为一体。
                paint_active_tab_shape(ui.painter(), home_rect, self.theme.bg, TAB_CHIP_GAP);
            } else {
                ui.painter().rect_filled(
                    home_rect,
                    egui::CornerRadius::same(7),
                    tab_chip_bg(&self.theme, false),
                );
            }
            let home_color = if self.home {
                self.theme.accent
            } else {
                self.theme.dim
            };
            let home_font = if self.home {
                self.theme.bold_fmt(14.0, home_color).font_id
            } else {
                FontId::proportional(14.0)
            };
            // 文字沿 24pt 占位区居中，和活动标签的文字基线保持在同一行。
            ui.painter().text(
                egui::pos2(home_rect.center().x, home_slot.center().y),
                Align2::CENTER_CENTER,
                "主界面",
                home_font,
                home_color,
            );
            let home_id = ui.scope_id().with("home_tab");
            let home_resp = ui.interact(home_rect, home_id, egui::Sense::click());
            if home_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("欢迎页与最近打开")
                .clicked()
            {
                self.home = true;
                // 回到主界面后快捷栏不能跟着留在标题栏 / 首页上。
                self.reset_selection_bar();
                clicked = true;
            }
            ui.add_space(TITLEBAR_HOME_GAP);
            // 已打开的文档排成一行圆角标签：名字，激活标签右侧带 ×。
            if !self.tabs.is_empty() {
                let mut to_switch: Option<usize> = None;
                let mut to_close: Option<usize> = None;
                let mut to_upload: Option<usize> = None;
                // 给右侧的「+ 新建」和终端图标留够位置；标签多时等宽收缩而不是直接隐藏。
                let budget =
                    (ui.available_width() - NEW_TAB_BUTTON_WIDTH - TITLEBAR_RIGHT_RESERVE).max(0.0);
                let count = self.tabs.len();
                let min_needed = count as f32 * (TAB_CHIP_MIN_WIDTH + TAB_CHIP_GAP) - TAB_CHIP_GAP;
                // 极端情况下连最小宽度都放不下：可见标签数按最小宽度算，剩余仍用省略号兜底。
                let visible = if min_needed <= budget {
                    count
                } else {
                    ((budget + TAB_CHIP_GAP) / (TAB_CHIP_MIN_WIDTH + TAB_CHIP_GAP))
                        .floor()
                        .max(0.0) as usize
                };
                let chip_w = tab_chip_width(budget, visible.max(1));
                // 标签之间用更紧的间隔（浏览器标签条观感），仅在这一段生效：
                // egui 的 item_spacing 是「加在 widget 之后」的，必须在添加标签
                // 之前改。用 scope 隔离，菜单栏其它按钮仍用全局默认 8pt。
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = TAB_CHIP_GAP;
                    for i in 0..visible {
                        let active = !self.home && i == self.active;
                        let label = self.tab_display_label(i);
                        let w = chip_w;
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
                        if active {
                            // 浏览器式一体化（Chrome 新标签页那种「连成一块」）：
                            // 活动标签用下方工具条卡片的底色（pal.card）填充，
                            // 顶部两角圆角，底边平直贴到标题栏底缘；
                            // 底部左右再各补一块向外鼓出的凹弧过渡（外扩半径
                            // 与标签间隔相同），把标签侧边平滑地接到下方同色
                            // 功能栏上，而不是悬空的圆角药丸或直角方盒。
                            let strip = egui::Rect::from_min_max(
                                egui::pos2(rect.left(), rect.top() - 2.0),
                                egui::pos2(rect.right(), TITLEBAR_HEIGHT),
                            );
                            paint_active_tab_shape(
                                ui.painter(),
                                strip,
                                active_tab_bg,
                                TAB_CHIP_GAP,
                            );
                        } else {
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(6),
                                tab_chip_bg(&self.theme, resp.hovered()),
                            );
                        }
                        let text_color = if active {
                            self.theme.text
                        } else {
                            self.theme.dim
                        };
                        // 标签左侧放编译期嵌入的 Material Markdown 彩色图标；文字紧跟在图标右侧。
                        // 标签被压窄时同步收紧左右留白，窄到放不下文字时就只留图标。
                        let compact = w < 92.0;
                        let icon_size = if w < 52.0 { 14.0 } else { 16.0 };
                        let pad_left = if compact { 6.0 } else { 12.0 };
                        let icon_rect = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + pad_left + icon_size * 0.5, rect.center().y),
                            egui::vec2(icon_size, icon_size),
                        );
                        match self.tabs[i].kind {
                            TabKind::Profile => {
                                // 个人中心标签：蓝色圆形底 + 白色人像（对齐 WPS 个人中心页签）。
                                ui.painter().circle_filled(
                                    icon_rect.center(),
                                    icon_size * 0.5,
                                    egui::Color32::from_rgb(42, 121, 255),
                                );
                                super::account::paint_person_icon(
                                    ui.painter(),
                                    icon_rect.shrink(icon_size * 0.22),
                                    egui::Color32::WHITE,
                                );
                            }
                            TabKind::MarkdAi => {
                                // MarkdAI 标签：靛蓝 → 紫渐变圆角方块 + 白色双星光。
                                super::markd_ai::paint_markd_ai_logo(
                                    ui.painter(),
                                    icon_rect,
                                    5,
                                    self.theme.kind.is_dark(),
                                );
                            }
                            TabKind::Document => {
                                self.icons.paint_color_icon(ui, icon_rect, "arch:markdown");
                            }
                        }
                        let show_text = w >= 52.0;
                        // 来源标记：从云盘工作副本打开的标签显示蓝色「云端」，普通本地路径显示灰色「本地」，
                        // 未保存的新建标签不标来源。窄标签只保留图标右下角的小圆点（颜色相同），悬停仍可看完整说明。
                        let tab_path = self.tabs[i].path.clone().or_else(|| {
                            self.tabs[i]
                                .state
                                .as_ref()
                                .and_then(|st| st.doc.path.clone())
                        });
                        let source_badge: Option<(&'static str, bool)> =
                            tab_path.as_ref().map(|p| {
                                if self.cloud.cloud_file_of_path(p).is_some() {
                                    ("云端", true)
                                } else {
                                    ("本地", false)
                                }
                            });
                        let base_text_x =
                            rect.left() + pad_left + icon_size + if compact { 4.0 } else { 6.0 };
                        let show_badge = source_badge.is_some() && w >= 96.0;
                        let badge_w = if show_badge { 28.0 } else { 0.0 };
                        let badge_gap = if show_badge { 5.0 } else { 0.0 };
                        if let Some((badge_label, is_cloud)) = source_badge {
                            let color = if is_cloud {
                                self.theme.accent
                            } else {
                                self.theme.dim
                            };
                            if show_badge {
                                let pill = egui::Rect::from_min_size(
                                    egui::pos2(base_text_x, rect.center().y - 8.0),
                                    egui::vec2(badge_w, 16.0),
                                );
                                let dark = self.theme.kind.is_dark();
                                let bg_alpha = if is_cloud {
                                    if dark { 52 } else { 24 }
                                } else if dark {
                                    38
                                } else {
                                    18
                                };
                                let bg = egui::Color32::from_rgba_unmultiplied(
                                    color.r(),
                                    color.g(),
                                    color.b(),
                                    bg_alpha,
                                );
                                ui.painter()
                                    .rect_filled(pill, egui::CornerRadius::same(4), bg);
                                ui.painter().text(
                                    pill.center(),
                                    egui::Align2::CENTER_CENTER,
                                    badge_label,
                                    FontId::proportional(9.5),
                                    color,
                                );
                            } else {
                                let dot =
                                    egui::pos2(icon_rect.right() - 1.5, icon_rect.bottom() - 1.5);
                                ui.painter().circle_filled(dot, 3.0, color);
                            }
                        }
                        let text_x = base_text_x + badge_w + badge_gap;
                        // 激活标签右侧并排两个按钮：小云（上传到云端）+ ×（关闭），文字要给它们让位
                        let reserve_right = if active {
                            if compact { 36.0 } else { 44.0 }
                        } else if compact {
                            4.0
                        } else {
                            10.0
                        };
                        let text_w = (rect.right() - reserve_right - text_x).max(0.0);
                        if show_text {
                            let text_right = text_x + text_w;
                            let galley = ui.painter().layout_no_wrap(
                                label,
                                FontId::proportional(14.0),
                                text_color,
                            );
                            let text_clip = egui::Rect::from_min_max(
                                egui::pos2(text_x, rect.top()),
                                egui::pos2(text_right, rect.bottom()),
                            );
                            let text_painter = ui.painter().with_clip_rect(text_clip);
                            text_painter.galley(
                                egui::pos2(text_x, rect.center().y - galley.size().y * 0.5),
                                galley.clone(),
                                text_color,
                            );
                            // 标题过长时不加省略号，而是在标签右缘用渐变弱化收尾，
                            // 让文字看起来延伸到标签外；鼠标悬停仍可看到完整标题。
                            if galley.size().x > text_w && text_w > 0.5 {
                                let tab_bg = if active {
                                    active_tab_bg
                                } else {
                                    tab_chip_bg(&self.theme, false)
                                };
                                let fade_w = 26.0_f32.min(text_w * 0.5);
                                let fade_rect = egui::Rect::from_min_max(
                                    egui::pos2(text_right - fade_w, rect.top()),
                                    egui::pos2(text_right, rect.bottom()),
                                );
                                paint_right_fade(ui.painter(), fade_rect, tab_bg);
                            }
                        }
                        if active {
                            // 叉号左边的小云按钮：点击把当前文档上传到当前云盘；成功后变绿并播放动画
                            let cloud_uid = self.tabs[i].uid;
                            let cloud_center_x = rect.right() - if compact { 26.0 } else { 31.0 };
                            let cloud_rect = egui::Rect::from_center_size(
                                egui::pos2(cloud_center_x, rect.center().y),
                                egui::vec2(18.0, 18.0),
                            );
                            let cid = ui.scope_id().with(("tab_cloud_upload", cloud_uid));
                            let cresp = ui.interact(cloud_rect, cid, egui::Sense::click());
                            let tab_rev = self.tab_doc_rev(i);
                            let upload_state = self.cloud.tab_upload_state_for(cloud_uid, tab_rev);
                            if paint_tab_cloud_button(
                                ui,
                                &self.theme,
                                &mut self.icons,
                                cloud_rect,
                                cresp.hovered(),
                                cresp.clicked(),
                                upload_state.as_ref(),
                                compact,
                            ) {
                                to_upload = Some(i);
                                clicked = true;
                            }
                            let cloud_tip = match &upload_state {
                                Some(markd_ui_cloud::state::TabUploadState::Uploading {
                                    ..
                                }) => "正在上传到云端…".to_string(),
                                Some(markd_ui_cloud::state::TabUploadState::Done { .. }) => {
                                    "本地与云端已对齐".to_string()
                                }
                                Some(markd_ui_cloud::state::TabUploadState::Partial {
                                    message,
                                    ..
                                }) => {
                                    format!("部分备份尚未完成：{message}")
                                }
                                Some(markd_ui_cloud::state::TabUploadState::Failed {
                                    message,
                                    ..
                                }) => {
                                    format!("上传失败：{message}")
                                }
                                None => {
                                    if let Some(notice) = self.cloud.is_read_only_notice() {
                                        notice.to_string()
                                    } else if self.cloud.is_official_primary()
                                        && self.cloud.official.is_none()
                                    {
                                        "上传到云端（需先登录 Markd 账号）".to_string()
                                    } else {
                                        let pid = self.cloud.primary_id().to_string();
                                        format!(
                                            "上传到主云盘「{}」",
                                            self.cloud.provider_label(&pid)
                                        )
                                    }
                                }
                            };
                            let _ = cresp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(cloud_tip);

                            let close_size = if compact { 14.0 } else { 16.0 };
                            let xr = egui::Rect::from_center_size(
                                egui::pos2(
                                    rect.right() - if compact { 10.0 } else { 12.0 },
                                    rect.center().y,
                                ),
                                egui::vec2(close_size, close_size),
                            );
                            let id = ui.scope_id().with(("tab_close", self.tabs[i].uid));
                            let xresp = ui.interact(xr, id, egui::Sense::click());
                            if xresp.hovered() {
                                ui.painter().rect_filled(
                                    xr,
                                    egui::CornerRadius::same(4),
                                    self.theme.border.gamma_multiply(0.5),
                                );
                            }
                            ui.painter().text(
                                xr.center(),
                                Align2::CENTER_CENTER,
                                "×",
                                FontId::proportional(16.0),
                                if xresp.hovered() {
                                    self.theme.text
                                } else {
                                    self.theme.dim
                                },
                            );
                            if xresp.clicked() {
                                to_close = Some(i);
                                clicked = true;
                            }
                        }
                        if resp.clicked() && to_close.is_none() {
                            to_switch = Some(i);
                            clicked = true;
                        }
                        let hover = match source_badge {
                            Some((_, true)) => format!("{}\n来源：云端打开", self.tab_label(i)),
                            Some((_, false)) => format!("{}\n来源：本地打开", self.tab_label(i)),
                            None => self.tab_label(i),
                        };
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(hover);
                    }
                    if visible < count {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::hover());
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            "…",
                            FontId::proportional(14.0),
                            self.theme.dim,
                        );
                    }
                }); // scope 结束：item_spacing 自动恢复，不影响菜单栏其它按钮
                if let Some(i) = to_close {
                    self.close_tab(i);
                } else if let Some(i) = to_upload {
                    self.upload_tab_to_cloud(i);
                } else if let Some(i) = to_switch {
                    self.switch_tab(i);
                }
                ui.add_space(6.0);
            }
            // 新建标签：标签条末尾的小方块，点击后直接开空白文档。
            let (plus_rect, plus_resp) = ui
                .allocate_exact_size(egui::vec2(NEW_TAB_BUTTON_WIDTH, 24.0), egui::Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(
                plus_rect,
                egui::CornerRadius::same(6),
                tab_chip_bg(&self.theme, plus_resp.hovered()),
            );
            painter.text(
                plus_rect.center(),
                Align2::CENTER_CENTER,
                "+",
                FontId::proportional(15.0),
                if plus_resp.hovered() {
                    self.theme.text
                } else {
                    self.theme.dim
                },
            );
            if plus_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("新建 Markdown 文档 (Cmd/Ctrl+N)")
                .clicked()
            {
                self.new_document();
                clicked = true;
            }

            // 右侧：VIP 标志 | 头像（功能占位；终端按钮已移至底部状态栏）
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // 这一段自己控制间距，保证从头像到终端、分隔线的位置精确可控。
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(TITLEBAR_RIGHT_PAD);
                let hover_bg = titlebar_icon_hover_bg(&self.theme);

                // 头像按钮（占位）：后期承载用户登录 / 用户中心。
                let (avatar_rect, avatar_resp) = ui.allocate_exact_size(
                    egui::vec2(TITLEBAR_AVATAR_W, TITLEBAR_AVATAR_H),
                    egui::Sense::click(),
                );
                if avatar_resp.hovered() {
                    ui.painter()
                        .rect_filled(avatar_rect, egui::CornerRadius::same(7), hover_bg);
                }
                let avatar_painter = ui.painter().clone();
                paint_titlebar_avatar(
                    &avatar_painter,
                    avatar_rect.center(),
                    11.0,
                    &self.theme,
                    avatar_resp.hovered(),
                );
                let avatar_tip = match &self.account.account {
                    Some(a) => format!(
                        "已登录：{}（{}，点击打开个人中心）",
                        a.user.username,
                        self.membership.tier_label()
                    ),
                    None => "登录 / 注册 Markd 账号".to_string(),
                };
                if avatar_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(avatar_tip)
                    .clicked()
                {
                    if self.account.account.is_some() {
                        self.open_profile_tab();
                    } else {
                        self.account.open_login();
                    }
                    clicked = true;
                }
                ui.add_space(TITLEBAR_VIP_AVATAR_GAP);

                // VIP 标志（占位）：后期承载会员机制。
                let (vip_rect, vip_resp) = ui.allocate_exact_size(
                    egui::vec2(TITLEBAR_VIP_W, TITLEBAR_VIP_H),
                    egui::Sense::click(),
                );
                if vip_resp.hovered() {
                    ui.painter()
                        .rect_filled(vip_rect, egui::CornerRadius::same(6), hover_bg);
                }
                let vip_badge =
                    egui::Rect::from_center_size(vip_rect.center(), egui::vec2(24.0, 16.0));
                paint_titlebar_vip(ui.painter(), vip_badge, vip_resp.hovered());
                let vip_tip = if self.account.account.is_none() {
                    "会员中心：登录后开通会员".to_string()
                } else if self.membership.is_member() {
                    format!("{} · 点击查看会员权益", self.membership.tier_label())
                } else {
                    "免费版 · 点击开通会员".to_string()
                };
                if vip_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(vip_tip)
                    .clicked()
                {
                    if self.account.account.is_some() {
                        self.open_member_center();
                    } else {
                        self.account.open_login();
                    }
                    clicked = true;
                }
                // 剩余空白 = 拖动区（双击 = 最大化）
                let r = ui.available_rect_before_wrap();
                let drag = ui.allocate_response(
                    egui::vec2(r.width().max(1.0), r.height().max(1.0)),
                    egui::Sense::click_and_drag(),
                );
                if drag.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                } else if drag.dragged() && !self.mindmap_dialog.open {
                    // 思维导图弹窗打开时，拖动它不能让主窗口跟着移动。
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                clicked |= drag.clicked();
            });
        });
        if let Some(c) = chosen {
            self.execute(c, ctx);
        }
        // 回主界面 / 切到别的标签 / 关掉当前页签由它们自己决定焦点归属，
        // 其余标题栏点击（尤其是空白拖动区）都把焦点还给编辑区，避免
        // TextEdit 失焦后重新聚焦时把视口拉回文档开头。
        if !self.home && self.active == active_before {
            self.restore_editor_focus(ctx, clicked, surfaces_before);
        }
    }

    /// 当前会主动抢走键盘焦点的弹窗 / 面板快照。
    ///
    /// 工具条点击后用前后对比判断：这次点击如果打开了这类界面，就让它们保留
    /// 焦点；否则把焦点还给编辑区，光标才能继续闪烁。
    fn focus_surfaces(&self) -> [bool; 33] {
        [
            self.find.open,
            self.palette.open,
            self.font_color_dialog.open,
            self.highlight_dialog.open,
            self.comment_dialog.open,
            self.ai_panel_open,
            self.table_dialog,
            self.link_dialog.open,
            self.video_dialog.open,
            self.attachment_dialog.open,
            self.pandoc_dialog.open,
            self.pdf_export_dialog.open,
            self.about,
            self.backup.open,
            self.graph.open,
            self.stats.open,
            self.terminal.open,
            self.settings.open,
            self.workspace_dialog,
            self.tag_dialog_path.is_some(),
            self.new_tag_dialog,
            self.exit_dialog,
            self.code_delete_confirm.is_some(),
            self.table_delete_confirm.is_some(),
            self.ctx_menu.is_some(),
            self.outline_ctx_menu.is_some(),
            self.rename_dialog.is_some(),
            self.delete_confirm.is_some(),
            self.new_dialog.is_some(),
            self.mindmap_dialog.open,
            self.git_graph_dialog.open,
            self.self_pdf.dialog_open(),
            self.account.dialog_open,
        ]
    }

    /// 工具条点击落地后恢复编辑区焦点。
    ///
    /// egui 会把点击非编辑控件解释成「键盘焦点离开 TextEdit」：光标停止闪烁，
    /// 而且 `view.rs` 在拿不到 `cursor_range` 时会把行尾误当成新光标写回。
    /// 只要这次点击没有打开会抢焦点的弹窗、也没有命令自己指定新焦点，
    /// 就通过 `focus_req` 让下一帧的活动块 TextEdit 重新拿到焦点。
    fn restore_editor_focus(
        &mut self,
        ctx: &egui::Context,
        clicked: bool,
        surfaces_before: [bool; 33],
    ) {
        // 代码块语言/设置浮层打开时，它内部的输入框与控制按钮需要保留焦点，
        // 不能把焦点抢回正文编辑区，否则在浮层输入行数时回车会落进文档正文。
        if clicked
            && !crate::render::code_popover_open(ctx)
            && self.focus_surfaces() == surfaces_before
            && self.editor.focus_req.is_none()
        {
            self.editor.focus_req = Some(self.editor.active);
        }
    }

    /// 切换标签页 / 关闭文档 / 收起 AI 面板前，若流式写入仍在进行则先回滚当前文档，
    /// 避免动画把文字写到切换后的另一篇文档里。
    pub(super) fn cancel_acp_stream_if_active(&mut self) {
        if !self.acp.has_streaming_work() {
            return;
        }
        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                self.config
                    .workspace
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let workspace_root = self.root.clone().unwrap_or_else(|| fallback_dir.clone());
        let workspace_index = self.current_workspace_index(&workspace_root);
        let mut host = acp::MarkdHost {
            doc: &mut self.doc,
            editor: &mut self.editor,
            outline: &mut self.outline,
            stats: &mut self.stats_cache,
            fallback_dir,
            workspace_root,
            workspace_index,
            wrote_current: false,
            backup: None,
        };
        self.acp
            .cancel_streaming(&mut host, "切换或关闭文档，写入已取消，当前文档已恢复");
        self.status = "已取消 AI 写入并恢复文档".to_string();
    }

    /// 离开 MarkdAI 标签页前，若内置智能体仍在流式写入则先回滚当前文档。
    pub(super) fn cancel_markd_ai_stream_if_active(&mut self) {
        if !self.markd_ai_acp.has_streaming_work() {
            return;
        }
        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                self.config
                    .workspace
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        // 流式写入作用在 MarkdAI 绑定的目标文档上：它可能暂存在别的标签页，
        // 也可能在切回文档后成了当前活动文档，取出目标状态再回滚。
        let (target_uid, mut target_state, target_was_active) = self.take_markd_ai_target_state();
        let has_target = target_uid.is_some();
        let workspace_root = self.root.clone().unwrap_or_else(|| fallback_dir.clone());
        let workspace_index = self.current_workspace_index(&workspace_root);
        let mut host = acp::MarkdHost {
            doc: &mut target_state.doc,
            editor: &mut target_state.editor,
            outline: &mut target_state.outline,
            stats: &mut target_state.stats,
            fallback_dir,
            workspace_root,
            workspace_index,
            wrote_current: false,
            backup: None,
        };
        self.markd_ai_acp
            .cancel_streaming(&mut host, "离开 MarkdAI 页面，写入已取消，当前文档已恢复");
        drop(host);
        if has_target {
            self.put_markd_ai_target_state(target_uid, target_state, target_was_active);
        }
        self.status = "已取消 MarkdAI 写入并恢复文档".to_string();
    }

    /// P1：状态栏任务胶囊的「取消任务」：对 MarkdAI 绑定的目标文档执行取消/回滚。
    pub(super) fn cancel_markd_ai_task_from_statusbar(&mut self) {
        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                self.config
                    .workspace
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let (target_uid, mut target_state, target_was_active) = self.take_markd_ai_target_state();
        let has_target = target_uid.is_some();
        let workspace_root = self.root.clone().unwrap_or_else(|| fallback_dir.clone());
        let workspace_index = self.current_workspace_index(&workspace_root);
        let mut host = acp::MarkdHost {
            doc: &mut target_state.doc,
            editor: &mut target_state.editor,
            outline: &mut target_state.outline,
            stats: &mut target_state.stats,
            fallback_dir,
            workspace_root,
            workspace_index,
            wrote_current: false,
            backup: None,
        };
        self.markd_ai_acp.cancel_current_task(&mut host);
        drop(host);
        if has_target {
            self.put_markd_ai_target_state(target_uid, target_state, target_was_active);
        }
        self.status = "已取消 MarkdAI 当前任务".to_string();
    }

    /// 右侧 ACP Agent 面板：连接外部编码 Agent、流式会话、权限确认与输入框。
    pub(super) fn ai_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                self.config
                    .workspace
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let outcome = {
            let workspace_root = self.root.clone().unwrap_or_else(|| fallback_dir.clone());
            let workspace_index = self.current_workspace_index(&workspace_root);
            let mut host = acp::MarkdHost {
                doc: &mut self.doc,
                editor: &mut self.editor,
                outline: &mut self.outline,
                stats: &mut self.stats_cache,
                fallback_dir,
                workspace_root,
                workspace_index,
                wrote_current: false,
                backup: Some(&mut self.backup),
            };
            let outcome = self.acp.show(
                ui,
                &ctx,
                &mut host,
                &mut self.ai_input,
                &mut self.ai_focus,
                &self.theme,
            );
            if outcome.close_requested && self.acp.has_streaming_work() {
                self.acp
                    .cancel_streaming(&mut host, "已关闭 AI 面板，写入已取消，当前文档已恢复");
                self.status = "已取消 AI 写入并恢复文档".to_string();
            }
            if host.wrote_current {
                self.status = "AI 已更新当前文档".to_string();
            }
            outcome
        };
        if let Some(sent) = outcome.sent {
            self.ai_last_sent = sent;
        }
        if outcome.close_requested {
            self.ai_panel_open = false;
            self.editor.focus_req = Some(self.editor.active);
        }
    }

    /// 菜单栏下方的格式工具条。
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.style_mut().interaction.selectable_labels = false;
        // 两段固定高度（选项卡行 + 按钮区）要严丝合缝拼满 TOOLBAR_HEIGHT，不留默认纵向 item_spacing。
        ui.spacing_mut().item_spacing.y = 0.0;
        let pal = super::paint::ToolbarPalette::from_dark(self.theme.kind.is_dark());
        let mut chosen: Option<Command> = None;
        // 没有业务的占位按钮（当前只有「工具」页两个比对入口）也要算一次
        // 工具条点击，好在帧末把编辑区焦点还回去。
        let mut placeholder_clicked = false;
        // 上半区（选项卡 / 撤销重做 / 折叠）不走 Command，单独记一次点击；
        // 下半区所有盒子都会写 chosen，帧末统一判断。
        let mut upper_clicked = false;
        let mut margin_popup_just_opened = false;
        let mut scroll_sync_popup_just_opened = false;
        let surfaces_before = self.focus_surfaces();
        let width = ui.available_width();
        let ppp = ctx.pixels_per_point();
        let top_y = ui.cursor().min.y;
        // 紧凑工具栏：减小组内间距（2→0）、胶囊左右内边距（4→2）与组间距（11→6），
        // 一屏能多放一个工具盒；高度与盒子尺寸不变，只收紧留白。
        let compact = self.config.compact_toolbar;
        let inner_gap = if compact { 0.0 } else { TOOL_GROUP_INNER_GAP };
        let pad_x = if compact { 2.0 } else { TOOL_GROUP_PAD_X };
        let group_gap = if compact { 6.0 } else { TOOL_GROUP_GAP };
        // 开始/高级页的格式按钮跟随主编辑区光标或选区：引用块里的加粗文字
        // 会让「引用」「加粗」同时保持蓝紫渐变激活态。源码模式没有块内光标，
        // 不参与联动。
        let fmt: super::toolbar_format::ToolbarFormatState = if self.config.source_mode {
            Default::default()
        } else {
            super::toolbar_format::current_format(&self.doc, &self.editor)
        };

        // 工具条底面直接用面板自己的纯色卡片（update.rs 里已经铺好底色与 1pt 描边），
        // 这里不再叠点阵、半透明卡片与模糊阴影——那些层叠会让整条功能栏发灰发糊。

        // 上半区（TOOLBAR_RESERVED_HEIGHT）：功能区选项卡。选中态用强调色文字，指示条由下面的
        // glider 按动画位置统一绘制，切换时平滑滑过去而不是生硬跳变。
        let mut active_tab_rect: Option<egui::Rect> = None;
        ui.allocate_ui_with_layout(
            egui::vec2(width, TOOLBAR_RESERVED_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                // 选项卡组整体在工具栏里水平居中；选项卡之间 4pt 间距，
                // 宽度按内容自然撑开（左右各 18pt 内边距）。
                ui.spacing_mut().item_spacing.x = 4.0;
                // 每个选项卡都带左侧图标（对齐参考网页），AI 额外带 NEW 胶囊徽标。
                let specs: [(&str, ToolbarTab, &str); 7] = [
                    ("开始", ToolbarTab::Start, "tab_start"),
                    ("插入", ToolbarTab::Insert, "tab_insert"),
                    ("图表", ToolbarTab::Charts, "tab_chart"),
                    ("高级", ToolbarTab::Advanced, "tab_advanced"),
                    ("视图", ToolbarTab::View, "tab_view"),
                    ("工具", ToolbarTab::Tools, "tab_tools"),
                    ("AI", ToolbarTab::AI, "tab_ai"),
                ];
                let font_size = 13.5;
                let icon_base = 15.0;
                let icon_gap = 7.0;
                let badge_gap = 7.0;
                let normal_font = egui::FontId::proportional(font_size);
                let bold_font =
                    egui::FontId::new(font_size, egui::FontFamily::Name("markd-bold".into()));
                // 先按同一套口径量出整行总宽，再把起点补到水平居中。
                let label_w_of = |label: &str| -> f32 {
                    let normal_w = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), normal_font.clone(), Color32::BLACK)
                        .size()
                        .x;
                    let bold_w = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), bold_font.clone(), Color32::BLACK)
                        .size()
                        .x;
                    normal_w.max(bold_w)
                };
                let ai_badge_w = {
                    let g = ui.painter().layout_no_wrap(
                        "NEW".to_string(),
                        egui::FontId::new(9.0, egui::FontFamily::Name("markd-bold".into())),
                        Color32::WHITE,
                    );
                    (g.size().x + 10.0).max(30.0)
                };
                let mut row_w = 0.0;
                for (i, (label, tab, _)) in specs.iter().enumerate() {
                    if i > 0 {
                        row_w += 4.0;
                    }
                    let extra_w = if *tab == ToolbarTab::AI {
                        badge_gap + ai_badge_w
                    } else {
                        0.0
                    };
                    row_w += 36.0 + icon_base + icon_gap + label_w_of(label) + extra_w;
                }
                ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                for (label, tab, icon) in specs {
                    let active = self.toolbar_tab == tab;
                    let tab_id = ui.make_persistent_id(("toolbar_tab", label));
                    // 量宽度时同时取常规与粗体里较宽的一份，切换选中态时
                    // 选项卡宽度不抖动，后面的选项卡也不会左右串位。
                    let normal_w = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), normal_font.clone(), Color32::BLACK)
                        .size()
                        .x;
                    let bold_w = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), bold_font.clone(), Color32::BLACK)
                        .size()
                        .x;
                    let label_w = normal_w.max(bold_w);
                    let has_badge = tab == ToolbarTab::AI;
                    let badge_galley = has_badge.then(|| {
                        ui.painter().layout_no_wrap(
                            "NEW".to_string(),
                            egui::FontId::new(9.0, egui::FontFamily::Name("markd-bold".into())),
                            Color32::WHITE,
                        )
                    });
                    let badge_w = badge_galley
                        .as_ref()
                        .map(|g| (g.size().x + 10.0).max(30.0))
                        .unwrap_or(0.0);
                    let extra_w = if has_badge { badge_gap + badge_w } else { 0.0 };
                    // 参考页 `.tab{padding:0 18px}`：左右各 18pt 内边距。
                    let tab_w = 36.0 + icon_base + icon_gap + label_w + extra_w;
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(tab_w, TOOLBAR_RESERVED_HEIGHT),
                        egui::Sense::click(),
                    );
                    let hovered = resp.hovered();
                    if active {
                        active_tab_rect = Some(rect);
                    }
                    // 交互对齐参考网页：悬停时图标上移 1pt 并提亮文字，
                    // 选中时图标放大到 1.12 倍并切到强调色，都用短动画过渡。
                    let hover_t =
                        ctx.animate_bool_with_time(tab_id.with("hover"), hovered && !active, 0.18);
                    let active_t = ctx.animate_bool_with_time(tab_id.with("on"), active, 0.24);
                    let normal_color = super::paint::lerp_color(pal.muted, pal.ink_soft, hover_t);
                    let color = super::paint::lerp_color(normal_color, pal.tab_on, active_t);
                    // 参考页选中态 font-weight:700；中文字体无 wght 轴，切真粗体字族。
                    let tab_font = if active {
                        bold_font.clone()
                    } else {
                        normal_font.clone()
                    };
                    let galley = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), tab_font, color);
                    let icon_size = icon_base * (1.0 + 0.12 * active_t);
                    let badge_h = 14.0;
                    let start_x =
                        rect.center().x - (icon_base + icon_gap + label_w + extra_w) * 0.5;
                    // 图标中心与文字排版盒都吸附到物理像素：选项卡在水平居中时起点常是
                    // 小数，未吸附会让图标竖线和 13.5pt 文字跨在半像素上发虚。
                    let icon_center = super::paint::snap_pos_to_pixels(
                        egui::pos2(start_x + icon_base * 0.5, rect.center().y - hover_t),
                        ppp,
                    );
                    super::paint::paint_toolbar_tab_icon(
                        ui.painter(),
                        icon_center,
                        icon_size,
                        color,
                        icon,
                    );
                    let text_x = start_x + icon_base + icon_gap;
                    let text_pos = super::paint::snap_pos_to_pixels(
                        egui::pos2(text_x, rect.center().y - galley.size().y * 0.5),
                        ppp,
                    );
                    ui.painter().galley(text_pos, galley.clone(), color);
                    if let Some(badge_galley) = badge_galley {
                        let badge_rect = egui::Rect::from_min_size(
                            egui::pos2(
                                text_x + galley.size().x + badge_gap,
                                rect.center().y - badge_h * 0.5,
                            ),
                            egui::vec2(badge_w, badge_h),
                        );
                        let badge_rect = super::paint::snap_rect_to_pixels(badge_rect, ppp);
                        super::paint::paint_gradient_rounded(
                            ui.painter(),
                            badge_rect,
                            7,
                            pal.primary2,
                            pal.primary,
                        );
                        let badge_text_pos = super::paint::snap_pos_to_pixels(
                            egui::pos2(
                                badge_rect.center().x - badge_galley.size().x * 0.5,
                                badge_rect.center().y - badge_galley.size().y * 0.5,
                            ),
                            ppp,
                        );
                        ui.painter()
                            .galley(badge_text_pos, badge_galley, Color32::WHITE);
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if self.toolbar_tab != tab {
                            self.font_color_dialog.open = false;
                            self.font_color_dialog.custom_open = false;
                            self.highlight_dialog.open = false;
                            self.margin_popup = None;
                            self.scroll_sync_popup = None;
                        }
                        self.toolbar_tab = tab;
                        upper_clicked = true;
                    }
                }

                // 选项卡行最右侧的折叠按钮：收起 / 展开下半工具区。
                let rest = ui.available_width();
                if rest > 34.0 {
                    ui.add_space(rest - 34.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                    // 不画底色：图标直接落在选项卡行上，与旁边工具融为一体。
                    // 反馈只靠图标提亮——悬停时 dim → text，不加圆角底板。
                    let chevron_rect = egui::Rect::from_center_size(
                        super::paint::snap_pos_to_pixels(rect.center(), ppp),
                        rect.size(),
                    );
                    toolbar_icon(
                        ui.painter(),
                        chevron_rect,
                        if resp.hovered() { pal.ink } else { pal.muted },
                        if self.toolbar_collapsed {
                            "chevron_down"
                        } else {
                            "chevron_up"
                        },
                    );
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if self.toolbar_collapsed {
                            "展开工具区"
                        } else {
                            "折叠工具区"
                        })
                        .clicked()
                    {
                        self.toolbar_collapsed = !self.toolbar_collapsed;
                        self.font_color_dialog.open = false;
                        self.font_color_dialog.custom_open = false;
                        self.highlight_dialog.open = false;
                        self.margin_popup = None;
                        self.scroll_sync_popup = None;
                        upper_clicked = true;
                    }
                }
            },
        );

        // 选项卡与工具区之间的横线，横跨整条工具条。用像素对齐实心条带代替 1pt line_segment：
        // epaint 的线会向上下各羽化半像素，在浅色卡片上呈现一条发灰的虚边。
        let line_y = top_y + TOOLBAR_RESERVED_HEIGHT;
        let line_rect = ui.clip_rect();
        super::paint::paint_crisp_bar(
            ui.painter(),
            egui::Rect::from_min_size(
                egui::pos2(line_rect.left(), line_y),
                egui::vec2(line_rect.width(), 1.0),
            ),
            pal.line,
        );

        // 滑动的渐变选项卡指示器：位置与宽度都走 egui 的数值动画，
        // 点不同选项卡时平滑过渡到新位置；渐变条带参考页的柔和紫晕。
        if let Some(r) = active_tab_rect {
            // 参考页 `.glider{left:offsetLeft+16px; width:offsetWidth-32px}`：
            // 指示条比选项卡左右各缩进 16pt，与内容居中对齐。
            let target_x = r.left() + 16.0;
            let target_w = r.width() - 32.0;
            let gx = ctx.animate_value_with_time(
                egui::Id::unique("markd_toolbar_glider_x"),
                target_x,
                0.28,
            );
            let gw = ctx.animate_value_with_time(
                egui::Id::unique("markd_toolbar_glider_w"),
                target_w,
                0.28,
            );
            let glider =
                egui::Rect::from_min_size(egui::pos2(gx, line_y - 3.0), egui::vec2(gw, 3.0));
            let mut glow = egui::epaint::RectShape::filled(
                glider
                    .translate(egui::vec2(0.0, -1.0))
                    .expand2(egui::vec2(2.0, 4.0)),
                egui::CornerRadius::same(4),
                pal.glow,
            );
            glow.blur_width = 8.0;
            ui.painter().add(egui::Shape::Rect(glow));
            super::paint::paint_gradient_rounded(
                ui.painter(),
                glider,
                2,
                pal.primary,
                pal.primary2,
            );
        }

        // 折叠时只剩选项卡行与这条底部分隔线；撤销/重做在折叠态仍要点得动，
        // 所以先执行上半区收集到的命令再返回，不画下半按钮区。
        if self.toolbar_collapsed {
            let clicked = upper_clicked || chosen.is_some() || placeholder_clicked;
            if let Some(c) = chosen {
                self.execute(c, ctx);
            }
            self.restore_editor_focus(ctx, clicked, surfaces_before);
            return;
        }

        // 下半区：每个功能占一个 1.5 cm × 1.7 cm 的独立盒子，上图标下文字；
        // 与上方分隔线留一条呼吸缝（TOOLBAR_BOX_TOP_GAP），底部留约 5pt。
        // 空白选项卡只占高度，不画按钮。
        // 盒子较多时可能超过窗口宽度：25 个 1.5 cm 盒子在 1280 宽窗口放不下。
        // 用横向滚动而不是换行——下半区高度只够放一行 TOOLBOX_HEIGHT 的盒子。
        ui.add_space(TOOLBAR_BOX_TOP_GAP);
        ui.allocate_ui_with_layout(
            egui::vec2(
                width,
                TOOLBAR_HEIGHT - TOOLBAR_RESERVED_HEIGHT - TOOLBAR_BOX_TOP_GAP,
            ),
            egui::Layout::left_to_right(egui::Align::LEFT).with_cross_justify(true),
            |ui| {
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.with_layout(
                            egui::Layout::left_to_right(egui::Align::LEFT).with_cross_justify(true),
                            |ui| {
                                let start = self.toolbar_tab == ToolbarTab::Start;
                                let insert = self.toolbar_tab == ToolbarTab::Insert;
                                // 原「代码和公式」页的 6 个按钮已并入「高级」页。
                                let advanced = self.toolbar_tab == ToolbarTab::Advanced;
                                let view = self.toolbar_tab == ToolbarTab::View;
                                let tools = self.toolbar_tab == ToolbarTab::Tools;
                                let charts = self.toolbar_tab == ToolbarTab::Charts;
                                let ai = self.toolbar_tab == ToolbarTab::AI;
                                // 各页分组结构严格对齐参考页 tabsData：每组按钮收进一个浅色胶囊。
                                let groups: &[usize] = if start {
                                    // 导航/折叠正文/段落；1-6 级标题；行内格式 6 个；列表/引用；AI助手
                                    &[3, 6, 6, 2, 1]
                                } else if insert {
                                    // 图片/书签/标签/表情/视频/文件；超链接/块嵌入/块引用/锚点/脚注；表格/活表/分隔线/换行；批注/内容提示/目录
                                    &[6, 5, 4, 3]
                                } else if charts {
                                    &[4]
                                } else if advanced {
                                    // 快照/关系图/统计；行内代码/代码块/代码组；行内公式/代码块公式/化学公式/公式识别；元数据/沙箱代码/备份恢复
                                    &[3, 3, 4, 3]
                                } else if view {
                                    // 第 1 组：源码/专注/打字机/即时渲染/全屏；第 2 组：边距 + 缩略图 + 状态栏 + 滚动同步
                                    &[5, 4]
                                } else if tools {
                                    // PDF导出/自研PDF/Pandoc/图片上云/图片瘦身/Base64 内联/链接检查；文档比对/英文比对；查找和替换；简繁/中英切换；出版排版/A4打印视图；文档加密
                                    &[7, 2, 1, 2, 2, 1]
                                } else if ai {
                                    // AI 续写/润色/翻译/总结
                                    &[4]
                                } else {
                                    &[]
                                };
                                if !groups.is_empty() {
                                    let count: usize = groups.iter().sum();
                                    // 组内 2pt 间距，每组左右各 4pt 内边距，组间 11pt；
                                    // 总宽必须与下方 add_space 排布严格一致，才能整组居中。
                                    let total = count as f32 * TOOLBOX_WIDTH
                                        + (count - groups.len()) as f32
                                            * inner_gap
                                        + groups.len() as f32
                                            * 2.0
                                            * pad_x
                                        + (groups.len() as f32 - 1.0)
                                            * group_gap;
                                    ui.add_space(((width - total) * 0.5).max(0.0));
                                    // 全部间距都用显式 add_space，item_spacing.x 归零后宽度才对得上。
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                }
                                let box_top =
                                    top_y + TOOLBAR_RESERVED_HEIGHT + TOOLBAR_BOX_TOP_GAP;
                                let group_capsule = |ui: &mut egui::Ui, n: usize| {
                                    super::paint::toolbar_group_capsule(
                                        ui, pal, box_top, n, inner_gap, pad_x,
                                    );
                                };

                                if start {
                                    // 第 1 组：导航窗格 + 折叠正文/展开正文 + 正文段落（对齐参考页 foldTitles）。
                                    group_capsule(ui, 3);
                                    {
                                        let outline_open = self.config.show_sidebar
                                            && self.side_tab == SideTab::Outline;
                                        let r = toolbar_box(
                                            ui,
                                            "ref_nav",
                                            "导航窗格",
                                            if outline_open {
                                                "收起导航窗格 (Cmd/Ctrl+Shift+N)"
                                            } else {
                                                "展开导航窗格 (Cmd/Ctrl+Shift+N)"
                                            },
                                        );
                                        if r.clicked() {
                                            self.toggle_nav_pane();
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(inner_gap);
                                    // 折叠正文：点击后整篇只显示标题，按钮变为激活态「展开正文」，图标换成朝下双箭头。
                                    {
                                        let folding_now = self.editor.body_fold.titles_only;
                                        let fold_label = if folding_now { "展开正文" } else { "折叠正文" };
                                        let fold_icon = if folding_now {
                                            "ref_fold_titles_open"
                                        } else {
                                            "ref_fold_titles"
                                        };
                                        let fold_tip = if folding_now {
                                            "展开所有正文；折叠时也可直接点击文章标题展开单节 (Cmd/Ctrl+Shift+T)"
                                        } else {
                                            "折叠正文：仅保留所有标题 (Cmd/Ctrl+Shift+T)"
                                        };
                                        let r = toolbar_box_active(
                                            ui,
                                            fold_icon,
                                            fold_label,
                                            fold_tip,
                                            folding_now,
                                        );
                                        if r.clicked() {
                                            self.toggle_body_fold_global(ui.ctx());
                                        }
                                    }
                                    ui.add_space(inner_gap);
                                    {
                                        let r = toolbar_box_active(
                                            ui,
                                            "ref_p",
                                            "正文段落",
                                            "正文段落 (Cmd/Ctrl+0)",
                                            fmt.paragraph,
                                        );
                                        if r.clicked() {
                                            chosen = Some(Command::Paragraph);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 2 组：一级到六级标题。
                                    group_capsule(ui, 6);
                                    for (i, (icon, label, hover, cmd)) in [
                                        ("ref_h1", "一级标题", "一级标题 (Cmd/Ctrl+1)", Command::H1),
                                        ("ref_h2", "二级标题", "二级标题 (Cmd/Ctrl+2)", Command::H2),
                                        ("ref_h3", "三级标题", "三级标题 (Cmd/Ctrl+3)", Command::H3),
                                        ("ref_h4", "四级标题", "四级标题 (Cmd/Ctrl+4)", Command::H4),
                                        ("ref_h5", "五级标题", "五级标题 (Cmd/Ctrl+5)", Command::H5),
                                        ("ref_h6", "六级标题", "六级标题 (Cmd/Ctrl+6)", Command::H6),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = toolbar_box_active(
                                            ui,
                                            icon,
                                            label,
                                            hover,
                                            fmt.is_heading((i + 1) as u8),
                                        );
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 3 组：行内格式（含高亮 / 字体颜色）。
                                    group_capsule(ui, 6);
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_b",
                                            "加粗",
                                            "加粗 (Cmd/Ctrl+B)：作用于选中文字；无选区时作用于整行",
                                            Command::Bold,
                                        ),
                                        (
                                            "ref_u",
                                            "下划线",
                                            "下划线 (Cmd/Ctrl+U)；颜色可在设置中调整",
                                            Command::Underline,
                                        ),
                                        ("ref_i", "斜体", "斜体 (Cmd/Ctrl+I)", Command::Italic),
                                        (
                                            "ref_s",
                                            "删除线",
                                            "删除线 (Ctrl+Shift+`)",
                                            Command::Strike,
                                        ),
                                        (
                                            "ref_high",
                                            "高亮",
                                            "高亮：点击展开调色板，选择默认高亮、底色或清除高亮",
                                            Command::Highlight,
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let active = match cmd {
                                            Command::Bold => fmt.bold,
                                            Command::Underline => fmt.underline,
                                            Command::Italic => fmt.italic,
                                            Command::Strike => fmt.strike,
                                            Command::Highlight => fmt.highlight,
                                            _ => false,
                                        };
                                        let r = toolbar_box_active(ui, icon, label, hover, active);
                                        if cmd == Command::Highlight {
                                            if r.clicked() && !r.double_clicked() {
                                                self.toggle_highlight_dialog();
                                                upper_clicked = true;
                                            }
                                            if self.highlight_dialog.open {
                                                let selected = self.selbar_active().highlight_color;
                                                let default_active =
                                                    fmt.highlight_default && selected.is_none();
                                                if let Some(action) =
                                                    highlight_picker::highlight_popup(
                                                        &r,
                                                        &self.theme,
                                                        &mut self.highlight_dialog,
                                                        selected,
                                                        default_active,
                                                    )
                                                {
                                                    self.handle_highlight_action(action);
                                                    upper_clicked = true;
                                                }
                                            }
                                        } else if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    ui.add_space(inner_gap);

                                    // 字体颜色：按钮下方展开调色板。
                                    let r = toolbar_box_active(
                                        ui,
                                        "ref_color",
                                        "字体颜色",
                                        "字体颜色：点击展开调色板；选中文字后点色块应用，点「自动」恢复默认",
                                        fmt.color,
                                    );
                                    if r.clicked() && !r.double_clicked() {
                                        self.toggle_font_color_dialog();
                                        upper_clicked = true;
                                    }
                                    if self.font_color_dialog.open {
                                        let action = font_color_picker::font_color_popup(
                                            &r,
                                            &self.theme,
                                            &mut self.font_color_dialog,
                                        );
                                        if let Some(action) = action {
                                            self.handle_font_color_action(action);
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 4 组：列表 + 引用。
                                    group_capsule(ui, 2);
                                    {
                                        let r = toolbar_box_active(
                                            ui,
                                            "ref_list",
                                            "列表",
                                            "列表：无序 / 有序 / 任务（Cmd/Ctrl+Option+U/O/X）",
                                            fmt.list,
                                        );
                                        if r.clicked() && !r.double_clicked() {
                                            self.open_list_picker(ui.ctx());
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(inner_gap);
                                    {
                                        let r = toolbar_box_active(
                                            ui,
                                            "ref_quote",
                                            "引用",
                                            "引用块 (Cmd/Ctrl+Option+Q)",
                                            fmt.quote,
                                        );
                                        if r.clicked() && !r.double_clicked() {
                                            chosen = Some(Command::Quote);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 5 组：AI 助手（与其它工具一致的普通胶囊按钮）。
                                    group_capsule(ui, 1);
                                    {
                                        let r = toolbar_box(
                                            ui,
                                            "ref_ai",
                                            "AI助手",
                                            "AI 助手 · 智能写作",
                                        );
                                        if r.clicked() {
                                            let ctx2 = ui.ctx().clone();
                                            if self.ai_panel_open {
                                                self.ai_panel_open = false;
                                                self.ai_focus = false;
                                                self.editor.focus_req = Some(self.editor.active);
                                            } else if self.ensure_feature(
                                                &ctx2,
                                                "ai.assistant",
                                                "AI 助手",
                                            ) {
                                                self.ai_panel_open = true;
                                                self.ai_focus = true;
                                            }
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(pad_x);
                                }

                                if insert {
                                    // 第 1 组：图片 / 书签 / 标签 / 表情 / 视频 / 文件。
                                    group_capsule(ui, 6);
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_image",
                                            "图片",
                                            "插入图片：本地图片写本地路径，网络图片上传图床后写公网 URL",
                                            None,
                                        ),
                                        (
                                            "ref_bookmark",
                                            "书签",
                                            "在当前光标所在行插入书签",
                                            Some(Command::Bookmark),
                                        ),
                                        (
                                            "ref_tag",
                                            "标签",
                                            "插入标签  #标签  ·  设置背景色",
                                            None,
                                        ),
                                        (
                                            "ref_emoji",
                                            "表情",
                                            "插入表情 · Emoji 选择器",
                                            None,
                                        ),
                                        (
                                            "ref_video",
                                            "视频",
                                            "插入 B 站视频：预览是播放器卡片，导出 HTML 后可直接播放",
                                            Some(Command::Video),
                                        ),
                                        (
                                            "ref_file",
                                            "文件",
                                            "插入文件（PDF/Word/Excel…）：可选本地文件或粘贴远程链接，预览是附件卡片",
                                            Some(Command::Attachment),
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = if label == "标签" {
                                            let picked = self.tag_pop.is_open();
                                            super::paint::toolbar_box_picked(
                                                ui,
                                                icon,
                                                label,
                                                hover,
                                                picked,
                                            )
                                        } else if label == "表情" {
                                            let picked = self.emoji_picker.is_open();
                                            super::paint::toolbar_box_picked(
                                                ui,
                                                icon,
                                                label,
                                                hover,
                                                picked,
                                            )
                                        } else {
                                            toolbar_box(ui, icon, label, hover)
                                        };
                                        if r.clicked() {
                                            match label {
                                                "图片" => {
                                                    self.image_dialog.open = true;
                                                    upper_clicked = true;
                                                }
                                                "标签" => self.tag_toolbar_click(r.rect, ui.ctx()),
                                                "表情" => {
                                                    self.toggle_emoji_picker(r.rect, ui.ctx())
                                                }
                                                _ => {
                                                    if let Some(cmd) = cmd {
                                                        chosen = Some(cmd);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 2 组：超链接 / 块嵌入 / 块引用 / 锚点 / 脚注（引用与定位一组）。
                                    group_capsule(ui, 5);
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_link",
                                            "超链接",
                                            "插入超链接 (Cmd/Ctrl+K)",
                                            Some(Command::Link),
                                        ),
                                        (
                                            "ref_embed",
                                            "块嵌入",
                                            "插入块嵌入：从当前文档 / 工作区挑选一个块，嵌入为随源块更新的卡片",
                                            None,
                                        ),
                                        (
                                            "ref_link",
                                            "块引用",
                                            "插入块引用：单击跳转到目标块，支持悬浮预览、别名与反向引用",
                                            None,
                                        ),
                                        (
                                            "ref_anchor",
                                            "锚点",
                                            "插入锚点：跳到本文或其它文件的某个标题（生成通用 Markdown 链接)",
                                            Some(Command::Anchor),
                                        ),
                                        (
                                            "ref_fn",
                                            "脚注",
                                            "插入脚注",
                                            Some(Command::Footnote),
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = if icon.starts_with("arch:") {
                                            super::paint::toolbar_box_svg(
                                                ui,
                                                &mut self.icons,
                                                icon,
                                                label,
                                                hover,
                                            )
                                        } else {
                                            toolbar_box(ui, icon, label, hover)
                                        };
                                        if r.clicked() {
                                            if label == "块嵌入" {
                                                self.open_embed_dialog();
                                                upper_clicked = true;
                                            } else if label == "块引用" {
                                                self.open_block_ref_dialog();
                                                upper_clicked = true;
                                            } else if let Some(cmd) = cmd {
                                                chosen = Some(cmd);
                                            }
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 3 组：表格 / 活表 / 分隔线 / 换行（活表紧跟表格）。
                                    group_capsule(ui, 4);
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_table",
                                            "表格",
                                            "插入表格 (Cmd/Ctrl+Option+T)",
                                            Some(Command::Table),
                                        ),
                                        (
                                            "ref_live",
                                            "活表",
                                            "插入活表 · 动态数据块模板",
                                            None,
                                        ),
                                        (
                                            "ref_hr",
                                            "分隔线",
                                            "插入分隔线 (Cmd/Ctrl+Option+-)",
                                            Some(Command::Rule),
                                        ),
                                        (
                                            "ref_newline",
                                            "换行",
                                            "换行：段落和表格单元格直接断行，标题/引用/列表插入 <br>",
                                            Some(Command::LineBreak),
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            if label == "活表" {
                                                self.live_table_picker.open();
                                            } else if let Some(cmd) = cmd {
                                                chosen = Some(cmd);
                                            }
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 4 组：批注 / 内容提示 / 目录。
                                    group_capsule(ui, 3);
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_comment",
                                            "批注",
                                            "给选中文字插入批注 (悬停显示)",
                                            Some(Command::Comment),
                                        ),
                                        (
                                            "ref_alert",
                                            "内容提示",
                                            "插入内容提示框：提醒 / 建议 / 重要 / 注意 / 警告",
                                            None,
                                        ),
                                        ("ref_toc", "目录", "目录", Some(Command::Toc)),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            if label == "内容提示" {
                                                self.callout_picker_open = true;
                                            } else if let Some(cmd) = cmd {
                                                chosen = Some(cmd);
                                            }
                                        }
                                    }
                                    ui.add_space(pad_x);
                                }

                                // 「图表」页：4 个入口收进一个胶囊（对齐参考页 4 个一组）。
                                if charts {
                                    group_capsule(ui, 4);
                                    // Mermaid 按钮、下拉菜单与模板都收进 markd-ui-mermaid，
                                    // 这里只接收选中的模板，与其它按钮一样走 chosen_tpl。
                                    let out = crate::mermaid::mermaid_button(
                                        ui,
                                        &self.theme,
                                        &mut self.icons,
                                        egui::vec2(TOOLBOX_WIDTH, TOOLBOX_HEIGHT),
                                    );
                                    let tip_anchor = out
                                        .response
                                        .rect
                                        .translate(egui::vec2(0.0, -2.0));
                                    let mermaid_resp = toolbar_tip::attach(
                                        ui.ctx(),
                                        out.response,
                                        tip_anchor,
                                        crate::mermaid::BUTTON_TOOLTIP,
                                    );
                                    if mermaid_resp.clicked() {
                                        self.open_mermaid_dialog();
                                    }
                                    for (icon, label, hover, cmd) in [
                                        (
                                            "flowchart",
                                            "架构图",
                                            "打开架构图编辑器",
                                            Command::ArchitectureDiagram,
                                        ),
                                        (
                                            "mindmap",
                                            "思维导图",
                                            "插入思维导图：可视化编辑大纲，确认后写入 Mermaid mindmap 围栏",
                                            Command::MindMap,
                                        ),
                                        (
                                            "git_graph",
                                            "Git 图",
                                            "插入 Git 图：编辑提交 / 分支事件，确认后写入 Mermaid gitGraph 围栏",
                                            Command::GitGraph,
                                        ),
                                    ]
                                    .into_iter()
                                    {
                                        ui.add_space(inner_gap);
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                }

                                // 「视图」页：左侧大盒子放源码 / 专注 / 打字机 / 阅读 / 即时渲染 + 全屏显示；
                                // 右侧大盒子（与左侧同一胶囊样式）放「边距」和「缩略图」两个按钮，彼此紧挨。
                                if view {
                                    // 第 1 组胶囊：6 个视图 / 全屏按钮。
                                    group_capsule(ui, 6);
                                    let current = self.current_view_mode();
                                    for (i, mode) in [
                                        ViewMode::Source,
                                        ViewMode::Focus,
                                        ViewMode::Typewriter,
                                        ViewMode::Reading,
                                        ViewMode::Render,
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = super::paint::toolbar_toggle_box(
                                            ui,
                                            &self.theme,
                                            mode.icon(),
                                            mode.label(),
                                            mode.hint(),
                                            current == mode,
                                        );
                                        if r.clicked() {
                                            if current != mode {
                                                self.set_view_mode(mode);
                                            }
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(inner_gap);
                                    let r = toolbar_box(
                                        ui,
                                        "ref_maximize",
                                        "全屏显示",
                                        "全屏显示 (F11)：隐藏菜单与工具栏，只保留正文；按 Esc 退出",
                                    );
                                    if r.clicked() {
                                        self.toggle_fullscreen(ctx);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 2 组胶囊：边距 + 文档缩略图 + 状态栏 + 滚动同步
                                    // （大盒子样式与左侧胶囊一致，彼此紧挨）。
                                    group_capsule(ui, 4);
                                    let margin_open = self.margin_popup.is_some();
                                    let r = super::paint::toolbar_box_picked(
                                        ui,
                                        "ref_margin",
                                        "边距",
                                        "调整边距：设置正文区域到编辑区左右边缘的距离",
                                        margin_open,
                                    );
                                    if r.clicked() {
                                        if margin_open {
                                            self.margin_popup = None;
                                        } else {
                                            self.margin_popup = Some(r.rect.center_bottom());
                                            self.scroll_sync_popup = None;
                                            margin_popup_just_opened = true;
                                        }
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    let r = super::paint::toolbar_box_picked(
                                        ui,
                                        "minimap",
                                        "缩略图",
                                        "滚动条缩略图：在编辑区右侧显示文档缩略图，点击或拖动可快速跳转，长文档定位更高效",
                                        self.config.show_minimap,
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ToggleMinimap);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    let r = super::paint::toolbar_box_picked(
                                        ui,
                                        "statusbar",
                                        "状态栏",
                                        "显示或隐藏底部状态栏（视图模式、光标行列、消息通知、写作统计等）",
                                        self.config.show_statusbar,
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ToggleStatusbar);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    let sync_open = self.scroll_sync_popup.is_some();
                                    let r = super::paint::toolbar_box_picked(
                                        ui,
                                        "scroll_sync",
                                        "滚动同步",
                                        "分屏预览时左右两侧的滚动位置：保持同步（一起滚动）或保持不同步（各自独立滚动）",
                                        sync_open,
                                    );
                                    if r.clicked() {
                                        if sync_open {
                                            self.scroll_sync_popup = None;
                                        } else {
                                            self.scroll_sync_popup = Some(r.rect.center_bottom());
                                            self.margin_popup = None;
                                            scroll_sync_popup_just_opened = true;
                                        }
                                        upper_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                }

                                // 「工具」页：7 / 2 / 1 / 2 / 2 / 1 六组胶囊。
                                if tools {
                                    // 第 1 组：导出（PDF 导出 / 自研PDF / Pandoc）、图片上云、图片瘦身、Base64 内联与链接检查。
                                    group_capsule(ui, 7);
                                    let r = toolbar_box(
                                        ui,
                                        "pdf",
                                        "PDF 导出",
                                        "配置页面、页边距、字号字体与页眉页脚，再导出 PDF（自动检测 Chrome / Edge）",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ExportPdf);
                                    }
                                    ui.add_space(inner_gap);
                                    // 自研 PDF 引擎入口：不依赖外部浏览器，按编辑态样式直接排版导出。
                                    if toolbar_box(
                                        ui,
                                        "self_pdf",
                                        "自研PDF",
                                        "自研 PDF 引擎：不依赖浏览器，弹窗配置页面/页眉页脚/背景水印后按所见即所得样式导出 PDF",
                                    )
                                    .clicked()
                                    {
                                        self.export_self_pdf(ctx);
                                    }
                                    ui.add_space(inner_gap);
                                    let r = toolbar_box(
                                        ui,
                                        "pandoc",
                                        "Pandoc 导出",
                                        "选择导出格式与保存位置（Word / PPT / HTML / PDF 等；PDF 缺失引擎时可一键安装 Typst）",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ExportWithPandoc);
                                    }
                                    ui.add_space(inner_gap);
                                    // 一键把当前文档里的本地图片全传到图床并换链接：
                                    // 换来的单个 MD 文件发给别人也能看到图。
                                    let r = toolbar_box(
                                        ui,
                                        "cloud",
                                        "图片上云",
                                        "一键上传当前文档的所有本地图片到图床，文档链接换成云端 URL；这样只发一个 MD 文件对方也能看图",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::UploadImages);
                                    }
                                    ui.add_space(inner_gap);
                                    // 一键瘦身：后台多线程把文档里的大图转高质量 WebP，
                                    // 自动更新 Markdown 引用（原图保留）。
                                    let r = toolbar_box(
                                        ui,
                                        "image",
                                        "图片瘦身",
                                        "把当前文档里较大的本地 PNG / JPG 批量转成有损 WebP（后台并行压缩），成功且更小才替换文档链接，原图保留",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::SlimImages);
                                    }
                                    ui.add_space(inner_gap);
                                    // 整篇一键 Base64 内联：单文件离线分享 / 发邮件时图片不丢；
                                    // 全部已内联时再点一次还原成资源目录里的本地图片。
                                    let r = toolbar_box(
                                        ui,
                                        "code",
                                        "Base64 内联",
                                        "整篇图片一键转为 Base64 内嵌进 Markdown（单文件离线分享不丢图）；再点一次还原为本地图片",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ToggleInlineImages);
                                    }
                                    ui.add_space(inner_gap);
                                    // 后台检查当前文档里的外部图片链接，404 等失效链接在预览里标红。
                                    let r = toolbar_box(
                                        ui,
                                        "link",
                                        "链接检查",
                                        "后台检查当前文档里的外部图片链接（HEAD 请求），404 等失效链接会在图片上标红提示",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::CheckImageLinks);
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 2 组：两个比对占位入口（点击只提示待接入）。
                                    group_capsule(ui, 2);
                                    if toolbar_box(
                                        ui,
                                        "doc_diff",
                                        "文档比对",
                                        "文档比对（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "en_diff",
                                        "英文比对",
                                        "英文比对（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 3 组：查找和替换。
                                    group_capsule(ui, 1);
                                    let r = toolbar_box(
                                        ui,
                                        "search",
                                        "查找和替换",
                                        "查找和替换 (Cmd/Ctrl+F；替换 Ctrl+H)",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Find);
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 4 组：语言转换占位入口（点击暂不执行任何操作）。
                                    group_capsule(ui, 2);
                                    if toolbar_box(
                                        ui,
                                        "zh_convert",
                                        "简繁切换",
                                        "简体 / 繁体一键切换（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "zh_en",
                                        "中英一键切换",
                                        "中文正文一键翻译为英文，代码与特殊字符保持不变（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 5 组：出版级排版与 A4 打印视图占位入口（点击暂不执行任何操作）。
                                    group_capsule(ui, 2);
                                    if toolbar_box(
                                        ui,
                                        "pub_typeset",
                                        "出版排版",
                                        "出版级排版：处理中英文全角/半角、中英混排、标点间距与严格对齐等视觉差异（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "pub_print",
                                        "A4打印视图",
                                        "A4 出版打印视图：精确页面排版、动态分页、页眉页脚、防孤行孤字，做到屏幕即纸面、打印即所见（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 6 组：文档加密占位入口（点击暂不执行任何操作）。
                                    group_capsule(ui, 1);
                                    if toolbar_box(
                                        ui,
                                        "doc_encrypt",
                                        "文档加密",
                                        "文档加密：为账号、密码等敏感笔记单独加密保存，支持每个文件独立设置密码（功能待接入）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                    }
                                    ui.add_space(pad_x);
                                }

                                // 「高级」页：3 / 3 / 4 / 3 四组胶囊（备份恢复/关系图/统计；行内代码/代码块/代码组；行内公式/代码块公式/化学公式/公式识别；元数据/沙箱代码/备份恢复）。
                                if advanced {
                                    group_capsule(ui, 3);
                                    for (i, (icon, label, cmd)) in [
                                        ("snapshot", "备份恢复", Command::Snapshot),
                                        ("graph", "关系图", Command::Graph),
                                        ("stats", "统计", Command::Stats),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = toolbar_box(ui, icon, label, label);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    group_capsule(ui, 3);
                                    // 图标 1:1 取参考页 I.code / I.codeBlock / I.codeGroup。
                                    for (i, (icon, label, hover, cmd)) in [
                                        (
                                            "ref_code",
                                            "行内代码",
                                            "插入行内代码 `...` (Cmd/Ctrl+Shift+`)",
                                            Command::Code,
                                        ),
                                        (
                                            "ref_code_block",
                                            "代码块",
                                            "插入代码块 ``` (Cmd/Ctrl+Option+C)",
                                            Command::CodeBlock,
                                        ),
                                        (
                                            "ref_code_group",
                                            "代码组",
                                            "插入多语言代码组",
                                            Command::CodeGroup,
                                        ),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let active = match cmd {
                                            Command::Code => fmt.inline_code,
                                            Command::CodeBlock => fmt.code_block,
                                            Command::CodeGroup => fmt.code_group,
                                            _ => false,
                                        };
                                        let r = toolbar_box_active(ui, icon, label, hover, active);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 公式组：行内公式 / 代码块公式 / 化学公式 / 公式识别，
                                    // 前三枚沿用网页上的 x²、∑ 与烧瓶 SVG，公式识别用扫描框 + Σ。
                                    group_capsule(ui, 4);
                                    if toolbar_box(
                                        ui,
                                        "ref_inline_formula",
                                        "行内公式",
                                        "行内公式 · 在正文中插入 $...$",
                                    )
                                    .clicked()
                                    {
                                        self.formula_studio
                                            .open(super::formula_studio::StudioKind::Inline);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "ref_block_formula",
                                        "数学公式",
                                        "数学公式 · LaTeX 可视化编辑与实时预览",
                                    )
                                    .clicked()
                                    {
                                        self.formula_studio
                                            .open(super::formula_studio::StudioKind::Block);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "ref_chem_formula",
                                        "化学公式",
                                        "化学公式 · 反应式可视化编辑与实时预览",
                                    )
                                    .clicked()
                                    {
                                        self.formula_studio
                                            .open(super::formula_studio::StudioKind::Chem);
                                        upper_clicked = true;
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "ref_formula_ocr",
                                        "公式识别",
                                        "公式识别：上传、粘贴或拖拽公式图片转 LaTeX",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                        self.formula_ocr.open(ctx);
                                    }
                                    ui.add_space(pad_x);
                                    ui.add_space(group_gap);

                                    // 第 4 组：元数据 / 沙箱代码 / 时光机（后两项能力尚未接入，点击只提示开发中）。
                                    group_capsule(ui, 3);
                                    if toolbar_box(
                                        ui,
                                        "ref_meta",
                                        "元数据",
                                        "元数据（YAML Front Matter）：编辑文档开头的元数据",
                                    )
                                    .clicked()
                                    {
                                        chosen = Some(Command::FrontMatter);
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "sandbox",
                                        "沙箱代码",
                                        "沙箱代码：调用云端服务执行代码（正在开发中）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                        self.notify(ctx, "正在开发中，请稍后".to_string());
                                    }
                                    ui.add_space(inner_gap);
                                    if toolbar_box(
                                        ui,
                                        "time_machine",
                                        "时光机",
                                        "时光机：回到文档的历史版本（正在开发中）",
                                    )
                                    .clicked()
                                    {
                                        placeholder_clicked = true;
                                        self.notify(ctx, "正在开发中，请稍后".to_string());
                                    }
                                    ui.add_space(pad_x);
                                }

                                // 「AI」页：4 个能力收进一组胶囊，与其它工具按钮保持同一套中性样式；
                                // 点击打开右侧 AI 面板并提示尚未接后端（保留交互，不假执行）。
                                if ai {
                                    group_capsule(ui, 4);
                                    for (i, (icon, label)) in [
                                        ("ai_spark", "AI 续写"),
                                        ("ai_wand", "AI 润色"),
                                        ("ai_globe", "AI 翻译"),
                                        ("ai_summary", "AI 总结"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        if i > 0 {
                                            ui.add_space(inner_gap);
                                        }
                                        let r = toolbar_box(
                                            ui,
                                            icon,
                                            label,
                                            &format!("{label}：打开右侧 AI 面板"),
                                        );
                                        if r.clicked() {
                                            let ctx2 = ui.ctx().clone();
                                            if self.ensure_feature(&ctx2, "ai.assistant", "AI 助手")
                                            {
                                                // 「AI 续写」优先走写作副驾驶（内联幽灵续写）；
                                                // 未配置续写通道或当前块不可续写时回退到右侧 AI 面板。
                                                let handled = label == "AI 续写"
                                                    && self.trigger_copilot_continue(&ctx2);
                                                if !handled {
                                                    self.ai_panel_open = true;
                                                    self.ai_focus = true;
                                                    self.status = format!(
                                                        "{label}：已打开右侧 AI 助手面板"
                                                    );
                                                }
                                            }
                                            upper_clicked = true;
                                        }
                                    }
                                    ui.add_space(pad_x);
                                }
                            },
                        );
                    });
            },
        );
        let clicked = upper_clicked || chosen.is_some() || placeholder_clicked;
        if let Some(c) = chosen {
            self.execute(c, ctx);
        }
        if self.toolbar_tab != ToolbarTab::View {
            self.margin_popup = None;
            self.scroll_sync_popup = None;
        }
        // 「视图 → 边距」悬浮调节面板：按钮是锚点，面板画在工具条之后的最上层。
        if let (Some(anchor), true) = (self.margin_popup, self.toolbar_tab == ToolbarTab::View) {
            let outcome = super::margin_popup::show(
                ctx,
                &self.theme,
                &mut self.config,
                (
                    self.editor.applied_margin_left,
                    self.editor.applied_margin_right,
                ),
                anchor,
                margin_popup_just_opened,
            );
            if outcome.changed {
                // 工具条先于编辑区绘制：这里立刻同步到 EditorState，同一帧就能看到新边距。
                self.editor.margin_left = self.config.editor_margin_left;
                self.editor.margin_right = self.config.editor_margin_right;
                self.config.save();
                ctx.request_repaint();
            }
            if outcome.close {
                self.margin_popup = None;
            }
        }
        // 「视图 → 滚动同步」悬浮选择面板：保持同步 / 保持不同步，默认保持同步。
        if let (Some(anchor), true) = (self.scroll_sync_popup, self.toolbar_tab == ToolbarTab::View)
        {
            let outcome = super::scroll_sync_popup::show(
                ctx,
                &self.theme,
                self.config.scroll_sync,
                anchor,
                scroll_sync_popup_just_opened,
            );
            if let Some(on) = outcome.selected {
                let cmd = if on {
                    Command::ScrollSyncOn
                } else {
                    Command::ScrollSyncOff
                };
                self.execute(cmd, ctx);
            }
            if outcome.close {
                self.scroll_sync_popup = None;
            }
        }
        self.restore_editor_focus(ctx, clicked, surfaces_before);
    }

    /// 全屏显示时右上角的轻量退出按钮（WPS 风格半透明胶囊）：
    /// 不占正文布局、不遮挡编辑，鼠标悬停加深；点它或按 Esc 都退出全屏。
    pub(super) fn fullscreen_exit_button(&mut self, ctx: &egui::Context) {
        let mut clicked = false;
        egui::Area::new(egui::Id::unique("fullscreen_exit"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
            .show(ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(118.0, 30.0), egui::Sense::click());
                let hovered = resp.hovered();
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    let bg = if hovered {
                        Color32::from_rgba_unmultiplied(28, 28, 32, 228)
                    } else {
                        Color32::from_rgba_unmultiplied(28, 28, 32, 160)
                    };
                    let radius = egui::CornerRadius::same(15);
                    painter.rect_filled(rect, radius, bg);
                    painter.rect_stroke(
                        rect,
                        radius,
                        egui::Stroke::new(
                            1.0,
                            Color32::from_white_alpha(if hovered { 76 } else { 40 }),
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 18.0, rect.center().y),
                        egui::vec2(15.0, 15.0),
                    );
                    super::paint::toolbar_icon(
                        painter,
                        icon_rect,
                        Color32::WHITE,
                        "fullscreen_exit",
                    );
                    painter.text(
                        egui::pos2(rect.left() + 32.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "退出全屏",
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                    painter.text(
                        egui::pos2(rect.right() - 12.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "Esc",
                        egui::FontId::proportional(10.0),
                        Color32::from_white_alpha(if hovered { 220 } else { 170 }),
                    );
                }
                if resp.clicked() {
                    clicked = true;
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("退出全屏显示 (Esc)");
            });
        if clicked {
            self.set_fullscreen(false, ctx);
        }
    }

    /// 大纲拖拽落点 → 搬动整节文档块，并把所有依赖块下标的编辑器状态映射到新位置。
    /// 整节移动只记一条撤销操作，Ctrl+Z 一步回到拖动前。
    pub(super) fn move_outline_section(&mut self, mv: sidebar::OutlineMove) {
        if self.readonly_blocks_edit() {
            return;
        }
        let old_folded_blocks: Vec<usize> = self
            .outline_folded
            .iter()
            .filter_map(|&i| self.outline.get(i).map(|it| it.block))
            .collect();
        self.doc.record();
        let Some(info) = self
            .doc
            .move_outline_section(mv.from_block, mv.to_block, mv.after)
        else {
            return;
        };
        let max_idx = self.doc.blocks.len().saturating_sub(1);
        let map = |i: usize| info.map_index(i).min(max_idx);
        let new_active = map(self.editor.active);
        self.editor.active = new_active;
        self.editor.blank_marker = self.editor.blank_marker.map(map);
        self.editor.enter_blanks = self.editor.enter_blanks.iter().map(|&i| map(i)).collect();
        let folded: std::collections::HashSet<usize> =
            self.editor.folded.iter().map(|&i| map(i)).collect();
        self.editor.folded = folded;
        self.editor.code_group_tab = self
            .editor
            .code_group_tab
            .drain()
            .map(|(i, tab)| (map(i), tab))
            .collect();
        self.editor.focus_req = self.editor.focus_req.map(map);
        self.editor.scroll_req = Some(new_active);
        self.editor.scroll_top = false;
        self.editor.sel = None;
        self.editor.last_sel = None;
        self.editor.cross_sel = None;
        self.editor.press_hit = None;
        self.editor.caret_req = None;
        self.editor.last_cursor = 0;
        self.editor.caret_blink_key = None;
        self.editor.select_req = None;
        self.editor.pending_caret = None;
        self.editor.body_fold.invalidate_structure();
        self.editor.table_draft = None;
        self.editor.table_draft_dirty = false;
        self.editor.table_cell = None;
        self.editor.table_inline_req = None;
        self.editor.table_drag_from = None;
        self.editor.table_sel = None;
        self.editor.table_text_sel = None;
        self.editor.table_focus = None;
        self.editor.table_focus_caret = None;
        self.editor.table_focus_range = None;
        self.editor.table_focus_select_all = false;
        self.on_changed();
        // 折叠的大纲项按「标题块跟着章节走」重新定位，不因重排整棵展开。
        self.outline_folded = old_folded_blocks
            .into_iter()
            .filter_map(|old_block| {
                let nb = map(old_block);
                self.outline.iter().position(|it| it.block == nb)
            })
            .collect();
        self.status = "已移动章节".to_string();
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().interaction.selectable_labels = false;
        // 页头不再写「文件 / 大纲」，也不放「收起」按钮：
        // 一键折叠/展开统一走大纲右键菜单。大纲紧接工具条下缘，工具条已有底部分隔线，
        // 这里再画一条会让顶部出现两条挨得很近的横线，大纲模式不再重复绘制。
        if self.config.show_sidebar_header && self.side_tab != SideTab::Outline {
            ui.separator();
        }
        let mut set_ws: Option<PathBuf> = None;
        if self.config.show_workspace_bar {
            ui.horizontal(|ui| {
                ui.label(RichText::new("工作区").small().color(self.theme.dim));
                let out = ui.text_edit_singleline(&mut self.workspace_input);
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui
                    .button("打开")
                    .on_hover_cursor(egui::CursorIcon::Default)
                    .clicked()
                    || (enter && out.lost_focus())
                {
                    set_ws = Some(PathBuf::from(self.workspace_input.trim()));
                }
                if ui
                    .button("+")
                    .on_hover_cursor(egui::CursorIcon::Default)
                    .clicked()
                {
                    self.new_document();
                }
            });
            ui.separator();
        }
        if let Some(p) = set_ws {
            self.set_workspace(p);
        }
        let mut actions = Vec::new();
        // 大纲面板自带滚动（虚拟化只排版视口内的行），不能再套一层 ScrollArea：
        // 外层会把可用高度放开成无限，内层就拿不到视口、算不出该排版哪几行。
        match self.side_tab {
            SideTab::Outline if self.config.show_outline => {
                let mut fold_toggles: Vec<usize> = Vec::new();
                let active_block = sidebar::outline_active_block(
                    &self.outline,
                    &mut self.editor.layout,
                    self.editor.scroll_offset,
                    128.0,
                );
                let out = sidebar::outline_panel_ex(
                    ui,
                    &self.outline,
                    &self.theme,
                    &mut actions,
                    &self.outline_folded,
                    &mut fold_toggles,
                    sidebar::OutlinePanelState { active_block },
                );
                if let Some(collapse) = out.toggle_all {
                    if collapse {
                        // 一键折叠大纲全部子标题（只操作大纲树，侧栏宽度不变）
                        for i in menu::foldable_outline_indices(&self.outline) {
                            self.outline_folded.insert(i);
                        }
                    } else {
                        self.outline_folded.clear();
                    }
                }
                for i in fold_toggles {
                    if !self.outline_folded.insert(i) {
                        self.outline_folded.remove(&i);
                    }
                }
                if let Some(mv) = out.move_section {
                    self.move_outline_section(mv);
                }
            }
            // 文件树，以及大纲被关闭时的回退（避免侧栏出现空白或提示文字）。
            _ => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    sidebar::file_tree(
                        ui,
                        &mut self.tree,
                        self.doc.path.as_deref(),
                        &self.theme,
                        &mut self.icons,
                        &mut actions,
                    )
                });
            }
        }
        for a in actions {
            match a {
                SideAction::Open(p) => self.open_file(p),
                SideAction::ToggleDir(p) => {
                    if !self.expanded.remove(&p) {
                        self.expanded.insert(p);
                    }
                    self.refresh_tree();
                }
                SideAction::Jump(i) => {
                    self.editor.active = i.min(self.doc.blocks.len().saturating_sub(1));
                    self.editor.scroll_req = Some(self.editor.active);
                    self.editor.scroll_top = true;
                }
                SideAction::Context(p) => {
                    // 右键：确保侧栏处于文件列表状态，并在指针处弹出菜单。
                    self.side_tab = SideTab::Files;
                    self.config.show_sidebar = true;
                    let pos = ui
                        .ctx()
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or(egui::Pos2::ZERO);
                    self.ctx_menu = Some((p, pos));
                    ui.ctx().request_repaint();
                }
                SideAction::OutlineContext(block) => {
                    let pos = ui
                        .ctx()
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or(egui::Pos2::ZERO);
                    self.outline_ctx_menu = Some((pos, block));
                    self.ctx_menu = None;
                    self.image_ctx_menu = None;
                    self.bookmark_ctx_menu = None;
                    self.editor.context_menu = None;
                    self.editor.context_menu_block = None;
                    ui.ctx().request_repaint();
                }
            }
        }
        self.outline_context_menu(ui.ctx());
    }

    pub(super) fn statusbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.style_mut().interaction.selectable_labels = false;
        // 间距全部由各组件显式控制，保证分组与竖线两侧留白精确对称。
        ui.style_mut().spacing.item_spacing.x = 0.0;
        let st = self.stats_cache.clone();
        let mut chosen: Option<Command> = None;
        let pal = ToolbarPalette::for_ui(ui);
        let mut stats_anchor: Option<egui::Rect> = None;
        let mut stats_clicked = false;
        let mut notify_anchor: Option<egui::Rect> = None;
        let mut notify_clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            // 状态栏左侧：源码 / 专注 / 打字机三个模式开关做成一个分段控件。
            if let Some(cmd) = mode_segmented(
                ui,
                &self.theme,
                &pal,
                &[
                    (
                        "源码",
                        "view_source",
                        self.config.source_mode,
                        Command::ToggleSource,
                    ),
                    (
                        "专注",
                        "view_focus",
                        self.config.focus_mode,
                        Command::ToggleFocus,
                    ),
                    (
                        "打字机",
                        "view_typewriter",
                        self.config.typewriter,
                        Command::ToggleTypewriter,
                    ),
                ],
            ) {
                chosen = Some(cmd);
            }

            // 分组竖线：把左侧视图模式与主题开关分成两组。
            status_vsep(ui, &pal);
            // 主题切换紧跟在「打字机」后面（幽灵按钮，与分段控件等高同字号）。
            if super::paint::theme_switch_button(ui, &self.theme).clicked() {
                chosen = Some(Command::ThemeNext);
            }
            // 小竖线把主题切换与本地备份分开，样式与其他状态栏分隔线一致。
            status_vsep(ui, &pal);
            // 本地备份：透明幽灵按钮（与状态栏底色一致、无边框），点击打开「备份中心」窗口。
            let backup_on = self.config.backup_mode != markd_core::workspace::BackupMode::Off;
            let backup_resp = local_backup_pill(ui, &self.theme, &pal, backup_on);
            if backup_resp.clicked() {
                self.backup.open_for_doc(&self.doc);
            }

            // P1：MarkdAI 任务胶囊（运行中显示计划进度 / 当前工具，点击打开任务面板，■ 取消）。
            let overview = self.markd_ai_acp.task_overview();
            if overview.running
                || overview.plan_total > 0
                || overview.streaming
                || overview.pending_write
            {
                status_vsep(ui, &pal);
                let mut label = if overview.streaming {
                    let pct = self
                        .markd_ai_acp
                        .streaming_status()
                        .map(|(_, p)| (p * 100.0).round() as i32)
                        .unwrap_or(0);
                    format!("AI 写入中 {pct}%")
                } else if overview.running {
                    match &overview.current_tool {
                        Some(tool) => format!("AI · {tool}"),
                        None => "AI 任务中".to_string(),
                    }
                } else if overview.pending_write {
                    "AI 待确认写入".to_string()
                } else {
                    "AI 任务".to_string()
                };
                if overview.plan_total > 0 {
                    label.push_str(&format!(" {}/{}", overview.plan_done, overview.plan_total));
                }
                label = if label.chars().count() > 26 {
                    format!("{}…", label.chars().take(26).collect::<String>())
                } else {
                    label
                };
                let capsule =
                    egui::Button::new(RichText::new(label).size(12.0).color(pal.tool_label))
                        .fill(Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE);
                if ui
                    .add(capsule)
                    .on_hover_text("查看 MarkdAI 任务面板")
                    .clicked()
                {
                    self.open_markd_ai_tab();
                }
                if overview.running {
                    let stop = egui::Button::new(RichText::new("■").size(11.0).color(pal.ink_soft))
                        .fill(Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE);
                    if ui.add(stop).on_hover_text("取消当前 AI 任务").clicked() {
                        self.cancel_markd_ai_task_from_statusbar();
                    }
                }
            }

            // P2-B：跨文档提案待确认状态胶囊，点击打开审阅窗口（并切到 MarkdAI）。
            let ws_pending = self.markd_ai_acp.pending_workspace_proposal_count();
            if ws_pending > 0 {
                status_vsep(ui, &pal);
                let label = format!("AI 提案 · {ws_pending} 篇待确认");
                let capsule =
                    egui::Button::new(RichText::new(label).size(12.0).color(pal.tool_label))
                        .fill(Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE);
                if ui
                    .add(capsule)
                    .on_hover_text("打开跨文档提案审阅窗口")
                    .clicked()
                {
                    self.markd_ai_acp.open_workspace_review(None);
                    self.open_markd_ai_tab();
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                // 最右：消息通知铃铛（编译期嵌入的 notification-line.svg）。
                // 点击后在按钮上方浮出最近消息卡片；未读时图标右上角带小红点。
                let notify_resp = super::status_notify::button(
                    ui,
                    &self.theme,
                    &pal,
                    &mut self.icons,
                    self.status_notify.unread(),
                    self.status_notify.open,
                );
                notify_anchor = Some(notify_resp.rect);
                if notify_resp.clicked() {
                    notify_clicked = true;
                }
                // 通知铃铛左侧：终端开关（原标题栏右上角，统一收拢到底部状态栏）。
                let terminal_resp = super::status_terminal::button(
                    ui,
                    &self.theme,
                    &pal,
                    &mut self.icons,
                    self.terminal.open,
                );
                if terminal_resp.clicked() {
                    self.terminal.toggle();
                }
                status_vsep(ui, &pal);
                // 光标行列位置（1 起）：每帧由编辑视图按活动块 / 源码偏移刷新。
                ui.label(
                    RichText::new(format!(
                        "行 {}，列 {}",
                        self.editor.cursor_line.max(1),
                        self.editor.cursor_col.max(1)
                    ))
                    .size(12.0)
                    .color(pal.ink_soft),
                );
                status_vsep(ui, &pal);
                // 写作统计收成一个「统计」按钮，点击后在上方弹出小窗展示三项数字。
                let stats_resp =
                    status_stats::button(ui, &self.theme, &pal, self.status_stats.open);
                stats_anchor = Some(stats_resp.rect);
                if stats_resp.clicked() {
                    stats_clicked = true;
                }
                status_vsep(ui, &pal);
                // 块定位：当前块 / 总块数。
                ui.label(
                    RichText::new(format!(
                        "块 {}/{}",
                        self.editor.active + 1,
                        self.doc.blocks.len(),
                    ))
                    .size(12.0)
                    .color(pal.ink_soft),
                );
                if self.doc.dirty {
                    status_vsep(ui, &pal);
                    // 未保存：琥珀色圆点 + 文字，比整段橙色字更像一个状态指示。
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        egui::pos2(dot.left() + 4.0, dot.center().y),
                        3.2,
                        Color32::from_rgb(245, 158, 11),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("未保存")
                            .size(12.0)
                            .color(Color32::from_rgb(217, 119, 6)),
                    );
                }
                if !self.status.is_empty() {
                    status_vsep(ui, &pal);
                    // 状态提示用柔和的次要色，不再用高饱和紫色抢视觉焦点；超长截断防挤压左侧按钮。
                    let status_txt: String = if self.status.chars().count() > 48 {
                        let head: String = self.status.chars().take(48).collect();
                        format!("{head}…")
                    } else {
                        self.status.clone()
                    };
                    ui.label(RichText::new(status_txt).size(12.0).color(pal.tool_label));
                }
                if self.pandoc.is_busy() || self.pdf.is_busy() || self.self_pdf.is_busy() {
                    ui.add_space(8.0);
                    ui.spinner();
                }
            });
        });
        if stats_clicked {
            self.status_stats.toggle();
        }
        if let Some(anchor) = stats_anchor {
            status_stats::show(ctx, &mut self.status_stats, anchor, &self.theme, &pal, &st);
        }
        if notify_clicked {
            self.status_notify.toggle();
        }
        if let Some(anchor) = notify_anchor {
            super::status_notify::show(ctx, &mut self.status_notify, anchor, &self.theme, &pal);
        }
        if let Some(c) = chosen {
            self.execute(c, ctx);
        }
    }
}

/// 状态栏「本地备份开/关」幽灵按钮：透明底、无边框（与状态栏背景完全一致），
/// 仅保留状态圆点 + 文字；悬停时与主题切换按钮一样铺柔和圆角底并转强调色。
fn local_backup_pill(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &ToolbarPalette,
    on: bool,
) -> egui::Response {
    let label = if on {
        "本地备份开"
    } else {
        "本地备份关"
    };
    let font = egui::FontId::proportional(12.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.tool_label)
        .size()
        .x;
    let h = 24.0;
    let pad_x = 8.0;
    let dot_d = 9.6;
    let gap = 6.0;
    let w = pad_x * 2.0 + dot_d + gap + text_w;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        let radius = egui::CornerRadius::same(6);
        if hovered {
            p.rect_filled(rect, radius, pal.hover_bg);
        }
        let fg = if hovered {
            theme.accent
        } else {
            pal.tool_label
        };
        let dot_c = egui::pos2(rect.left() + pad_x + dot_d * 0.5, rect.center().y);
        if on {
            p.circle_filled(dot_c, 4.8, Color32::from_rgb(34, 197, 94));
            p.circle_filled(
                dot_c,
                2.0,
                if theme.kind.is_dark() {
                    Color32::from_rgb(221, 226, 223)
                } else {
                    Color32::WHITE
                },
            );
        } else {
            // 空心灰环直接透出状态栏底色，避免依赖某个固定背景色。
            p.circle_stroke(
                dot_c,
                3.4,
                egui::Stroke::new(2.0, Color32::from_rgb(128, 136, 132)),
            );
        }
        p.text(
            egui::pos2(rect.left() + pad_x + dot_d + gap, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    resp.on_hover_text("本地备份设置")
}

/// 状态栏里的竖向细分隔线：固定 19px 宽槽位（中间 1px 线，两侧各 9px 留白），
/// 把相邻的信息组分开，比加底色或加粗更克制。
fn status_vsep(ui: &mut egui::Ui, pal: &ToolbarPalette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(19.0, 24.0), egui::Sense::hover());
    let line_c = rect.center().x;
    ui.painter().line_segment(
        [
            egui::pos2(line_c, rect.center().y - 5.5),
            egui::pos2(line_c, rect.center().y + 5.5),
        ],
        egui::Stroke::new(1.0, pal.pill_border),
    );
}

/// 状态栏左侧的模式开关：三段等高排布，整体不铺轨道底、选中段也不铺卡片底，
/// 与底部状态栏背景保持一致。所有段统一用 12pt 常规字重——切激活时文字宽度
/// 不变，后面的段不会左右跳动；选中段仅用主题强调色点亮图标与文字，未选中段
/// 用石板灰，悬停铺浅底。返回被点击那一段对应的命令。
fn mode_segmented(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &ToolbarPalette,
    items: &[(&str, &str, bool, Command)],
) -> Option<Command> {
    const H: f32 = 24.0;
    const TRACK_PAD: f32 = 2.0;
    const PAD_X: f32 = 9.0;
    const ICON: f32 = 15.0;
    const GAP: f32 = 5.0;
    let font = egui::FontId::proportional(12.0);
    // 先量出每段宽度再一次性分配整块，底盒才不会跟着内容一段段长出来。
    let widths: Vec<f32> = items
        .iter()
        .map(|(label, _, _, _)| {
            let text_w = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), pal.tool_label)
                .size()
                .x;
            PAD_X * 2.0 + ICON + GAP + text_w
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + TRACK_PAD * 2.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, H), egui::Sense::hover());
    let seg_r = egui::CornerRadius::same(4);
    let mut clicked = None;
    let mut x = rect.left() + TRACK_PAD;
    for ((label, icon, active, cmd), w) in items.iter().zip(widths) {
        let seg = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, H));
        let resp = ui.interact(seg, ui.scope_id().with(*label), egui::Sense::click());
        if ui.is_rect_visible(seg) {
            let painter = ui.painter();
            let inner = seg.shrink2(egui::vec2(TRACK_PAD, TRACK_PAD));
            // 常态（含激活态）不铺底盒，背景直接沿用状态栏底色；只在悬停时给一点
            // 轻反馈，方便确认可点击区域。
            if !*active && resp.hovered() {
                painter.rect_filled(inner, seg_r, pal.hover_bg);
            }
            let fg = if *active {
                theme.accent
            } else if resp.hovered() {
                theme.text
            } else {
                pal.tool_label
            };
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(seg.left() + TRACK_PAD + PAD_X + ICON * 0.5, seg.center().y),
                egui::vec2(ICON, ICON),
            );
            super::paint::paint_status_mode_icon(painter, icon_rect, icon, fg);
            painter.text(
                egui::pos2(icon_rect.right() + GAP, seg.center().y),
                egui::Align2::LEFT_CENTER,
                *label,
                font.clone(),
                fg,
            );
        }
        if resp.clicked() {
            clicked = Some(cmd.clone());
        }
        x += w;
    }
    clicked
}

/// 标签页叉号左边的小云上传按钮。
///
/// 状态：未上传（细线云朵，悬停变主题色）→ 上传中（主题色呼吸闪烁）→
/// 成功（变绿 + 弹性放大 + 绿色光环扩散 + 右下角绿色对勾，停留约 3 秒后淡回）→
/// 失败（红色 + 轻微抖动）。返回 `true` 表示本次点击。
fn paint_tab_cloud_button(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    icons: &mut crate::icons::IconCache,
    rect: egui::Rect,
    hovered: bool,
    clicked: bool,
    state: Option<&markd_ui_cloud::state::TabUploadState>,
    compact: bool,
) -> bool {
    use egui::epaint::Stroke;
    use markd_ui_cloud::state::TabUploadState;
    let now = ui.input(|i| i.time) as f32;
    let green = egui::Color32::from_rgb(22, 163, 74);
    let red = egui::Color32::from_rgb(209, 73, 73);
    let dim = theme.dim;
    let accent = theme.accent;
    let lerp = |a: egui::Color32, b: egui::Color32, t: f32| -> egui::Color32 {
        let t = t.clamp(0.0, 1.0);
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        egui::Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
    };

    let mut color = if hovered { theme.text } else { dim };
    let mut scale = 1.0_f32;
    let mut dx = 0.0_f32;
    let mut halo: Option<(f32, egui::Color32)> = None;
    let mut check_t: f32 = 0.0;

    match state {
        None => {}
        Some(TabUploadState::Uploading { .. }) => {
            // 主题色呼吸：0.45 ~ 1.0 之间波动
            let pulse = 0.5 + 0.5 * (now * 5.2).sin();
            let base = lerp(dim, accent, 0.75);
            color = lerp(base, accent, pulse).gamma_multiply(0.55 + 0.45 * pulse);
        }
        Some(TabUploadState::Done { at, animate, .. }) => {
            let e = if *animate {
                at.elapsed().as_secs_f32()
            } else {
                1.0
            };
            // 变绿：0.16 秒内从灰过渡到绿；对齐状态一直保持绿色，直到文档被修改。
            let g = (e / 0.16).clamp(0.0, 1.0);
            color = lerp(dim, green, g);
            if *animate {
                // 弹性放大：0.45 秒内 1.0 → 1.32 → 1.0
                if e < 0.45 {
                    let t = e / 0.45;
                    scale = 1.0 + 0.32 * (std::f32::consts::PI * t).sin() * (1.0 - t * 0.6);
                }
                // 绿色光环扩散：0.6 秒内半径 7→20、淡出
                if e < 0.6 {
                    let t = e / 0.6;
                    halo = Some((
                        7.0 + 13.0 * t,
                        egui::Color32::from_rgba_unmultiplied(
                            22,
                            163,
                            74,
                            ((1.0 - t) * 170.0) as u8,
                        ),
                    ));
                }
                // 对勾：0.10 秒后弹出
                check_t = ((e - 0.10) / 0.18).clamp(0.0, 1.0);
            } else {
                check_t = 1.0;
            }
        }
        Some(TabUploadState::Partial { at, .. }) => {
            // 主云盘已成功、备份未完成：琥珀色，轻微呼吸提示「部分同步中」。
            let amber = egui::Color32::from_rgb(217, 119, 6);
            let pulse = 0.5 + 0.5 * (now * 3.8).sin();
            let g = (at.elapsed().as_secs_f32() / 0.25).clamp(0.0, 1.0);
            color = lerp(dim, amber, g * (0.78 + 0.22 * pulse));
        }
        Some(TabUploadState::Failed { at, .. }) => {
            let e = at.elapsed().as_secs_f32();
            color = red;
            // 失败轻微左右抖动（0.35 秒内衰减）
            if e < 0.35 {
                dx = (e * 46.0).sin() * 2.0 * (1.0 - e / 0.35);
            }
        }
    }

    let bg = rect.translate(egui::vec2(dx, 0.0));
    if hovered {
        let hover_bg = match state {
            Some(TabUploadState::Done { .. }) => {
                egui::Color32::from_rgba_unmultiplied(22, 163, 74, 30)
            }
            Some(TabUploadState::Partial { .. }) => {
                egui::Color32::from_rgba_unmultiplied(217, 119, 6, 30)
            }
            _ => theme.border.gamma_multiply(0.5),
        };
        ui.painter()
            .rect_filled(bg, egui::CornerRadius::same(4), hover_bg);
    }

    let center = bg.center();
    let base_size = if compact { 12.5 } else { 14.0 };
    if let Some((r, c)) = halo {
        ui.painter().circle_stroke(
            center,
            r,
            Stroke::new(1.6 * (1.0 - (r - 7.0) / 13.0).clamp(0.2, 1.0), c),
        );
    }
    let size = base_size * scale;
    let icon_rect = egui::Rect::from_center_size(center, egui::vec2(size, size));
    icons.paint_ui(ui, icon_rect, "arch:cloud", size, color);

    // 成功：右下角叠一个绿色小圆 + 白色对勾
    if check_t > 0.0 {
        // 弹出：0 → 1 过程中轻微过冲后回落到 1
        let t = check_t.clamp(0.0, 1.0);
        let pop = 1.0 + 0.35 * (t * std::f32::consts::PI).sin() * (1.0 - t);
        let br = 5.0 * pop;
        let bc = egui::pos2(bg.right() - 3.0, bg.bottom() - 3.0);
        ui.painter().circle_filled(bc, br, green);
        // 白色对勾（两段折线）
        let s = br * 0.52;
        let stroke = Stroke::new((br * 0.32).max(1.1), egui::Color32::WHITE);
        let p1 = egui::pos2(bc.x - s * 0.95, bc.y + s * 0.02);
        let p2 = egui::pos2(bc.x - s * 0.18, bc.y + s * 0.72);
        let p3 = egui::pos2(bc.x + s * 0.95, bc.y - s * 0.62);
        ui.painter().line_segment([p1, p2], stroke);
        ui.painter().line_segment([p2, p3], stroke);
    }

    clicked
}
