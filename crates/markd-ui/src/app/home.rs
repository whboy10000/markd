//! 主界面：左侧导航栏（新建/打开 + 占位导航）+ 搜索 + 最近文档。

use super::*;

/// 左侧导航栏宽度：物理 5 厘米。
/// pt 与厘米不是固定换算——同一 pt 数在不同 DPI、不同缩放档位的屏幕上
/// 物理宽度不同，所以按主显示器的真实毫米数运行时折算（见
/// `markd_platform::display`），并夹在合理区间防特殊显示器给出离谱值。
const HOME_RAIL_MIN_W: f32 = 330.0;
const HOME_RAIL_MAX_W: f32 = 530.0;

fn rail_width(ctx: &egui::Context) -> f32 {
    markd_platform::display::cm_to_pt_for_window(ctx, 5.0)
        .clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W)
}
/// 参考图里的主按钮绿色。
const PRIMARY_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 174, 96);

/// `HOME_NAV_SECTIONS` 展平后的导航下标（最近 0 / 星标 1 / 共享 2 / 工作空间 3）。
const HOME_NAV_STAR: usize = 1;
const HOME_NAV_SHARE: usize = 2;
const HOME_NAV_WORKSPACE: usize = 3;

/// 侧栏导航分组。`title` 为 `None` 的分组直接接在顶部，不显示分组标题。
/// 目前都是占位——点击只切换高亮，业务后续再接。
struct NavSection {
    title: Option<&'static str>,
    items: &'static [(&'static str, &'static str)],
}

const HOME_NAV_SECTIONS: &[NavSection] = &[
    NavSection {
        title: Some("常用"),
        items: &[("clock", "最近"), ("star", "星标"), ("share", "共享")],
    },
    NavSection {
        title: Some("位置"),
        items: &[
            ("home", "工作空间"),
            ("cloud", "云文件"),
            ("team", "团队空间"),
        ],
    },
    NavSection {
        title: Some("云盘"),
        items: &[
            ("folder", "我的云文档"),
            ("bulb", "知识库"),
            ("device", "我的设备"),
            ("tag", "标签"),
            ("trash", "回收站"),
        ],
    },
    NavSection {
        title: Some("本地"),
        items: &[("folder", "桌面"), ("folder", "文稿")],
    },
];
/// 画一个侧栏导航行：左侧线性图标 + 文案，整行可点。
/// 选中态铺浅底、图标转主色绿（参考图里选中项的样子）。
fn nav_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    width: f32,
    icon: &str,
    label: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if selected {
            theme.dim.gamma_multiply(0.28)
        } else if resp.hovered() {
            theme.dim.gamma_multiply(0.14)
        } else {
            egui::Color32::TRANSPARENT
        };
        if bg != egui::Color32::TRANSPARENT {
            painter.rect_filled(rect, egui::CornerRadius::same(6), bg);
        }
        let icon_rect = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(16.0, 0.0),
            egui::vec2(18.0, 18.0),
        );
        let tint = if selected { PRIMARY_GREEN } else { theme.dim };
        if icon == "cloud" {
            // 云文件图标用编译期嵌入的 SVG（assets/architecture-icons/cloud.svg）。
            icons.paint_ui(ui, icon_rect, "arch:cloud", 18.0, tint);
        } else if icon == "home" {
            // 工作空间图标用编译期嵌入的 SVG（assets/architecture-icons/home-3-line.svg）。
            icons.paint_ui(ui, icon_rect, "arch:home-3-line", 18.0, tint);
        } else {
            toolbar_icon(painter, icon_rect, tint, icon);
        }
        painter.text(
            egui::pos2(rect.left() + 34.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(15.0),
            theme.text,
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

/// 主界面左侧的图标+文字按钮（「新建」「打开」）。
/// 自绘而不是用 `egui::Button`，才能精确控制图标尺寸、图文间距和圆角。
fn home_action_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    icon_key: &str,
    label: &str,
    height: f32,
    fill: egui::Color32,
    hover_fill: egui::Color32,
    text_color: egui::Color32,
    bold: bool,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let bg = if resp.is_pointer_button_down_on() {
            fill.gamma_multiply(0.92)
        } else if resp.hovered() {
            hover_fill
        } else {
            fill
        };
        painter.rect_filled(rect, egui::CornerRadius::same(8), bg);
        let font = if bold {
            theme.bold_fmt(16.0, text_color).font_id
        } else {
            egui::FontId::proportional(16.0)
        };
        let galley = painter.layout_no_wrap(label.to_owned(), font, text_color);
        let icon_size = 18.0;
        let gap = 8.0;
        let total = icon_size + gap + galley.size().x;
        let start_x = rect.center().x - total * 0.5;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_size * 0.5, rect.center().y),
            egui::vec2(icon_size, icon_size),
        );
        icons.paint_ui(ui, icon_rect, icon_key, icon_size, text_color);
        let text_pos = egui::pos2(
            start_x + icon_size + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, text_color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 顶栏右侧的常见功能按钮：悬停铺浅底、图标转正文色。
fn top_icon_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    icon: &str,
    tint: egui::Color32,
    tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(8),
                theme.dim.gamma_multiply(0.14),
            );
        }
        let color = if resp.hovered() { theme.text } else { tint };
        if icon == "arch:mail-unread-line" {
            // 通知图标用编译期嵌入的 SVG（assets/architecture-icons/mail-unread-line.svg）。
            icons.paint_ui(ui, rect.shrink(7.0), icon, 22.0, color);
        } else {
            toolbar_icon(ui.painter(), rect.shrink(7.0), color, icon);
        }
    }
    resp.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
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

fn format_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.2} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}

struct RecentRow {
    path: PathBuf,
    name: String,
    date: String,
    size: String,
    bytes: u64,
}

fn is_markdown_name(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown")
}

/// 主界面右侧「工作空间」页：标题 + 路径 + 更改/刷新按钮 + 目录树。
fn workspace_page(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    nodes: &[FileNode],
    path: &Path,
    act: &mut Option<HomeAction>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("工作空间").size(17.0).strong().color(theme.text));
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(RichText::new(path.display().to_string()).size(13.0).color(theme.dim))
                .truncate(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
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
            ui.add_space(4.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("刷新").size(13.0).color(theme.dim))
                        .frame(false),
                )
                .on_hover_text("重新读取工作空间")
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *act = Some(HomeAction::OpenWorkspace);
            }
        });
    });
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
    if nodes.is_empty() {
        ui.add_space(16.0);
        ui.label(RichText::new("工作空间还是空的").size(15.0).color(theme.dim));
        ui.add_space(4.0);
        ui.label(
            RichText::new("把 Markdown 文档放进这个文件夹，或点右上角「更改」换一个位置。")
                .size(13.0)
                .color(theme.dim),
        );
        return;
    }
    workspace_rows(ui, theme, icons, nodes, 0, act);
}

/// 递归画工作空间目录树：文件夹可展开/收起，Markdown 点开编辑，其它文件交给系统程序打开。
fn workspace_rows(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    nodes: &[FileNode],
    depth: usize,
    act: &mut Option<HomeAction>,
) {
    for n in nodes {
        let full_w = ui.available_width();
        let row = ui
            .horizontal(|ui| {
                ui.set_min_height(28.0);
                ui.set_min_width(full_w.max(80.0));
                ui.add_space(4.0 + depth as f32 * 16.0);
                if n.is_dir {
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
                icons.show(ui, &icon, 18.0);
                ui.add_space(2.0);
                let md = is_markdown_name(&n.name);
                let color = if n.is_dir || md { theme.text } else { theme.dim };
                let mut text = RichText::new(&n.name).size(15.0).color(color);
                if n.is_dir {
                    text = text.strong();
                }
                ui.add(egui::Label::new(text).selectable(false).truncate());
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if row.clicked() {
            if n.is_dir {
                *act = Some(HomeAction::ToggleWorkspaceDir(n.path.clone()));
            } else if is_markdown_name(&n.name) {
                *act = Some(HomeAction::Recent(n.path.clone()));
            } else {
                *act = Some(HomeAction::OpenExternal(n.path.clone()));
            }
        }
        if n.is_dir && n.expanded {
            workspace_rows(ui, theme, icons, &n.children, depth + 1, act);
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
        let mut nav = self.home_nav;
        let mut search = std::mem::take(&mut self.home_search);
        let mut drawer_open = self.message_drawer_open;
        let recent = self.config.recent.clone();
        let home_tree = if nav == HOME_NAV_WORKSPACE {
            self.home_tree.clone()
        } else {
            Vec::new()
        };
        let workspace_path = workspace::resolve_workspace(self.config.workspace.as_deref());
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
            self.home_rail_width
                .clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W)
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
        let painter = ui.painter();
        let box_stroke = egui::Stroke::new(1.0, theme.border);
        for rect in [top_rect, left_rect, right_rect] {
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(8),
                box_stroke,
                egui::StrokeKind::Inside,
            );
        }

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

        // 左：只保留 Markd 文字（去掉原先的小图标）。
        let mut brand_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(brand_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        brand_ui.horizontal_centered(|ui| {
            ui.label(RichText::new("Markd").size(22.0).strong().color(theme.text));
        });

        // 中：搜索框（放大镜图标 + 输入框）。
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
            let frame = egui::Frame::new()
                .fill(theme.panel)
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(12, 7));
            frame.show(ui, |ui| {
                ui.set_width(search_w - 32.0);
                ui.horizontal_centered(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                    toolbar_icon(ui.painter(), icon_rect, theme.dim, "search");
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut search)
                            .frame(egui::Frame::NONE)
                            .hint_text(RichText::new("搜索文件、模板…").size(16.0))
                            .desired_width(ui.available_width()),
                    );
                });
            });
        });

        // 右：通知 / 右侧边栏 / 客服 / 调节设置 / 徽章 / 头像。
        let mut tools_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(tools_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        tools_ui.horizontal_centered(|ui| {
            ui.add_space(2.0);
            top_icon_button(
                ui,
                theme,
                icons,
                "badge",
                egui::Color32::from_rgb(244, 150, 30),
                "会员权益",
            );
            ui.add_space(2.0);
            let (sep_rect, _) =
                ui.allocate_exact_size(egui::vec2(11.0, 24.0), egui::Sense::hover());
            ui.painter().line_segment(
                [
                    egui::pos2(sep_rect.center().x, sep_rect.top() + 2.0),
                    egui::pos2(sep_rect.center().x, sep_rect.bottom() - 2.0),
                ],
                egui::Stroke::new(1.0, theme.border),
            );
            top_icon_button(ui, theme, icons, "sliders", theme.dim, "常用工具");
            top_icon_button(ui, theme, icons, "headset", theme.dim, "客服");
            top_icon_button(ui, theme, icons, "panel_right", theme.dim, "右侧边栏");
            if top_icon_button(ui, theme, icons, "arch:mail-unread-line", theme.dim, "通知")
                .clicked()
            {
                drawer_open = !drawer_open;
            }
        });

        // ---------------- 下半部分左侧：功能栏 ----------------
        // 左侧盒子内距四周均为物理 0.5 cm：两个按钮盒子到边框的左右/上边距都是 0.5 cm。
        let mut left_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect.shrink2(egui::vec2(outer_pad, outer_pad)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        // 新建 / 打开固定在最上方，不随下方导航列表滚动；两者统一用 #E9E9E9 底色。
        const ACTION_BG: egui::Color32 = egui::Color32::from_rgb(0xE9, 0xE9, 0xE9);
        const ACTION_BG_HOVER: egui::Color32 = egui::Color32::from_rgb(0xDD, 0xDD, 0xDD);
        const ACTION_FG: egui::Color32 = egui::Color32::from_rgb(0x1A, 0x1A, 0x1A);
        if home_action_button(
            &mut left_ui,
            theme,
            icons,
            "ui:add",
            "新建",
            36.0,
            ACTION_BG,
            ACTION_BG_HOVER,
            ACTION_FG,
            true,
        )
        .clicked()
        {
            act = Some(HomeAction::New);
        }
        left_ui.add_space(8.0);
        if home_action_button(
            &mut left_ui,
            theme,
            icons,
            "arch:folder-4-line",
            "打开",
            36.0,
            ACTION_BG,
            ACTION_BG_HOVER,
            ACTION_FG,
            false,
        )
        .clicked()
        {
            act = Some(HomeAction::OpenFile);
        }
        // 下边的「打开」盒子底下画一条横线，隔开下面的导航区。
        left_ui.add_space(10.0);
        let line_w = left_ui.available_width();
        let (line_rect, _) = left_ui.allocate_exact_size(egui::vec2(line_w, 1.0), egui::Sense::hover());
        left_ui.painter().rect_filled(line_rect, 0.0, theme.border);
        left_ui.add_space(8.0);

        // 下拉/滚动区域从横线下方开始，不再覆盖上边两个按钮盒子。
        apply_home_scroll_style(&mut left_ui, theme);
        egui::ScrollArea::vertical()
            .id_salt("home_nav_scroll")
            .auto_shrink([false, false])
            .show(&mut left_ui, |ui| {
                // 导航区：按分组排布，组与组之间用横线隔开，点击只挪高亮。
                let mut idx = 0usize;
                for (si, section) in HOME_NAV_SECTIONS.iter().enumerate() {
                    if si > 0 {
                        ui.add_space(8.0);
                        let line_w = ui.available_width();
                        let (line_rect, _) = ui
                            .allocate_exact_size(egui::vec2(line_w, 1.0), egui::Sense::hover());
                        ui.painter().rect_filled(line_rect, 0.0, theme.border);
                        ui.add_space(6.0);
                    } else {
                        ui.add_space(8.0);
                    }
                    if let Some(title) = section.title {
                        ui.label(RichText::new(title).size(13.0).strong().color(theme.dim));
                        ui.add_space(2.0);
                    }
                    for (icon, label) in section.items {
                        if nav_row(
                            ui,
                            theme,
                            icons,
                            ui.available_width(),
                            icon,
                            label,
                            nav == idx,
                        )
                        .clicked()
                        {
                            nav = idx;
                            if *label == "工作空间" {
                                act = Some(HomeAction::OpenWorkspace);
                            }
                        }
                        idx += 1;
                    }
                }
            });

        // ---------------- 下半部分右侧：显示区 ----------------
        let mut right_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect.shrink2(egui::vec2(12.0, 8.0)))
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );
        apply_home_scroll_style(&mut right_ui, theme);
        let workspace_active = nav == HOME_NAV_WORKSPACE;
        egui::ScrollArea::vertical()
            .id_salt("home_recent_scroll")
            .auto_shrink([false, false])
            .show(&mut right_ui, |ui| {
                if workspace_active {
                    workspace_page(ui, theme, icons, &home_tree, &workspace_path, &mut act);
                    return;
                }
                if nav == HOME_NAV_STAR || nav == HOME_NAV_SHARE {
                    ui.add_space((ui.available_height() * 0.35).max(40.0));
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("功能开发中，请稍后")
                                .size(16.0)
                                .color(theme.dim),
                        );
                    });
                    return;
                }
                ui.label(
                    RichText::new("最近文档")
                        .size(17.0)
                        .strong()
                        .color(theme.text),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(430.0);
                    for (label, kind) in [("来源", 3u8), ("打开时间排序", 0), ("文件大小", 2)]
                    {
                        if ui
                            .add_sized(
                                egui::vec2(90.0, 20.0),
                                egui::Button::new(RichText::new(label).size(15.0).color(theme.dim))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            sort = kind;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.separator();

                let mut rows: Vec<RecentRow> = Vec::new();
                let needle = search.trim().to_lowercase();
                for p in &recent {
                    let path = PathBuf::from(p);
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| p.clone());
                    if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    let meta = std::fs::metadata(&path).ok();
                    let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                    let date = meta
                        .as_ref()
                        .and_then(|m| m.modified().ok())
                        .map(|t| {
                            chrono::DateTime::<chrono::Local>::from(t)
                                .format("%Y/%m/%d")
                                .to_string()
                        })
                        .unwrap_or_else(|| "—".to_string());
                    rows.push(RecentRow {
                        path,
                        name,
                        date,
                        size: format_size(bytes),
                        bytes,
                    });
                }
                match sort {
                    1 => rows.sort_by(|a, b| a.name.cmp(&b.name)),
                    2 => rows.sort_by(|a, b| b.bytes.cmp(&a.bytes)),
                    // 日期是 YYYY/MM/DD，字符串倒序即时间倒序。
                    _ => rows.sort_by(|a, b| b.date.cmp(&a.date)),
                }
                if rows.is_empty() {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(if needle.is_empty() {
                            "还没有打开过文件"
                        } else {
                            "没有匹配的文件"
                        })
                        .color(theme.dim),
                    );
                }
                for row in &rows {
                    let exists = row.path.is_file();
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let icon_at = ui.cursor().min;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(icon_at, egui::vec2(18.0, 18.0)),
                            egui::CornerRadius::same(3),
                            PRIMARY_GREEN,
                        );
                        ui.painter().text(
                            icon_at + egui::vec2(9.0, 9.0),
                            egui::Align2::CENTER_CENTER,
                            "M",
                            egui::FontId::proportional(11.0),
                            egui::Color32::WHITE,
                        );
                        ui.add_space(22.0);
                        let color = if exists { theme.text } else { theme.dim };
                        let name = ui.add(
                            egui::Label::new(RichText::new(&row.name).size(16.0).color(color))
                                .sense(egui::Sense::click()),
                        );
                        if name.hovered() && exists {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if name.clicked() && exists {
                            act = Some(HomeAction::Recent(row.path.clone()));
                        }
                        ui.add_space((420.0 - row.name.chars().count() as f32 * 7.0).max(0.0));
                        ui.label(RichText::new("本地文件").size(14.0).color(theme.dim));
                        ui.add_space(90.0);
                        ui.label(RichText::new(&row.date).size(14.0).color(theme.dim));
                        ui.add_space(70.0);
                        ui.label(RichText::new(&row.size).size(14.0).color(theme.dim));
                        ui.add_space(24.0);
                        ui.label(RichText::new("⋯").size(16.0).color(theme.dim));
                    });
                    ui.separator();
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
            let next = (rail_w + resize_resp.drag_delta().x)
                .clamp(HOME_RAIL_MIN_W, HOME_RAIL_MAX_W);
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
                        .fill(theme.panel)
                        .stroke(egui::Stroke::new(1.0, theme.border))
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

        self.message_drawer_open = drawer_open;
        self.home_search = search;
        self.home_sort = sort;
        self.home_nav = nav;
        act
    }
}
