//! 顶层界面：菜单栏、工具条、标签栏、侧栏与状态栏。

use super::*;

impl MarkdApp {
    /// 固定在窗口最顶部的单行菜单栏（VS Code 风格）。
    /// macOS 下这一行同时充当标题栏：系统红绿灯浮在左端，快捷按钮紧跟其右侧。
    pub(super) fn menubar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use egui::{Align2, FontId};
        ui.style_mut().interaction.selectable_labels = false;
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
            let home_btn = if self.home {
                egui::Button::selectable(
                    true,
                    RichText::new("主界面")
                        .strong()
                        .size(14.0)
                        .color(self.theme.accent),
                )
                .fill(self.theme.bg)
            } else {
                egui::Button::selectable(
                    false,
                    RichText::new("主界面").size(14.0).color(self.theme.dim),
                )
            };
            if ui
                .add_sized(egui::vec2(HOME_BUTTON_WIDTH, 24.0), home_btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("欢迎页与最近打开")
                .clicked()
            {
                self.home = true;
                clicked = true;
            }
            ui.add_space(4.0);
            // 已打开的文档排成一行圆角标签：名字，激活标签右侧带 ×。
            if !self.tabs.is_empty() {
                ui.add_space(6.0);
                let mut to_switch: Option<usize> = None;
                let mut to_close: Option<usize> = None;
                // 给右侧的「+ 新建」和终端图标留够位置，放不下的标签用省略号收口。
                let budget = (ui.available_width() - NEW_TAB_BUTTON_WIDTH - 60.0).max(0.0);
                let mut used = 0.0;
                // 标签之间用更紧的间隔（浏览器标签条观感），仅在这一段生效：
                // egui 的 item_spacing 是「加在 widget 之后」的，必须在添加标签
                // 之前改。用 scope 隔离，菜单栏其它按钮仍用全局默认 8pt。
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = TAB_CHIP_GAP;
                    for i in 0..self.tabs.len() {
                        let active = !self.home && i == self.active;
                        let label = self.tab_display_label(i);
                        let w = TAB_CHIP_WIDTH;
                        if used + w > budget {
                            let (r, _) = ui
                                .allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::hover());
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                "…",
                                FontId::proportional(14.0),
                                self.theme.dim,
                            );
                            break;
                        }
                        used += w + TAB_CHIP_GAP;
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
                        if active {
                            // 浏览器式一体化（Chrome 新标签页那种「连成一块」）：
                            // 活动标签不用悬空灰药丸，而是直接用下方内容区的底色
                            // （theme.bg）填充，并向下延伸到标题栏底缘——页签看上去
                            // 是从页面里「长出来」的，而不是贴在标题栏上的一块贴纸。
                            // 四个角都留圆角：顶角圆，底角略大一点（sw/se），让页签
                            // 两侧柔和地收进页面。底边恰好止于 TITLEBAR_HEIGHT
                            // （不能再探入页面）：圆角挖出的部分必须露出标题栏底色
                            // theme.panel 才看得见；若探进页面，四周同为 theme.bg，
                            // 圆角就完全隐形了。底边与页面顶边同色，依然无缝。
                            let strip = egui::Rect::from_min_max(
                                egui::pos2(rect.left(), rect.top() - 2.0),
                                egui::pos2(rect.right(), TITLEBAR_HEIGHT),
                            );
                            ui.painter().rect_filled(
                                strip,
                                egui::CornerRadius {
                                    nw: 7,
                                    ne: 7,
                                    sw: 8,
                                    se: 8,
                                },
                                self.theme.bg,
                            );
                        } else {
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(6),
                                self.theme.border.gamma_multiply(0.25),
                            );
                        }
                        let text_color = if active {
                            self.theme.text
                        } else {
                            self.theme.dim
                        };
                        // 不再画标签左侧的小圆点：活动/非活动已经由「从页面里长出来的
                        // 白底页签」和文字颜色区分，多一个点只是重复表达，新建标签时
                        // 那颗蓝点尤其显眼。文字因此左移到页签内边距（12pt）。
                        let text_w = w - if active { 36.0 } else { 20.0 };
                        // 14pt 中文字符宽约 8.2pt（粗略估计，用于截断计数）。
                        let mut shown: String =
                            label.chars().take((text_w / 8.2) as usize).collect();
                        if shown.chars().count() < label.chars().count() {
                            shown.pop();
                            shown.push('…');
                        }
                        ui.painter().text(
                            egui::pos2(rect.left() + 12.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            shown,
                            FontId::proportional(14.0),
                            text_color,
                        );
                        if active {
                            let xr = egui::Rect::from_min_size(
                                egui::pos2(rect.right() - 18.0, rect.center().y - 7.0),
                                egui::vec2(14.0, 14.0),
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
                                FontId::proportional(14.0),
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
                        let hover = self.tab_label(i);
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(hover);
                    }
                }); // scope 结束：item_spacing 自动恢复，不影响菜单栏其它按钮
                if let Some(i) = to_close {
                    self.close_tab(i);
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
                if plus_resp.hovered() {
                    self.theme.border.gamma_multiply(0.45)
                } else {
                    self.theme.border.gamma_multiply(0.22)
                },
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

            // 右侧：终端图标
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                // 保存按钮已移除，保存仍可通过菜单 / Cmd+S 触发。
                // 终端开关：Codicon 线性图标。面板收起时显示 panel（底部停靠），
                // 展开时显示 panel-close（面板 + ×），16px、无背景无边框，
                // 悬停只把前景色调亮。
                let (icon_rect, icon_resp) =
                    ui.allocate_exact_size(egui::vec2(22.0, 18.0), egui::Sense::click());
                let icon_tint = if icon_resp.hovered() {
                    self.theme.text.lerp_to_gamma(egui::Color32::WHITE, 0.3)
                } else {
                    self.theme.text
                };
                let icon_key = if self.terminal.open {
                    "ui:panel-close"
                } else {
                    "ui:panel"
                };
                self.icons
                    .paint_ui(ui, icon_rect, icon_key, 16.0, icon_tint);
                if icon_resp.on_hover_text("终端 (Cmd/Ctrl+J)").clicked() {
                    self.terminal.toggle();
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
                } else if drag.dragged() {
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
            self.restore_editor_focus(clicked, surfaces_before);
        }
    }

    /// 当前会主动抢走键盘焦点的弹窗 / 面板快照。
    ///
    /// 工具条点击后用前后对比判断：这次点击如果打开了这类界面，就让它们保留
    /// 焦点；否则把焦点还给编辑区，光标才能继续闪烁。
    fn focus_surfaces(&self) -> [bool; 22] {
        [
            self.find.open,
            self.palette.open,
            self.table_dialog,
            self.link_dialog.open,
            self.video_dialog.open,
            self.attachment_dialog.open,
            self.html_dialog.open,
            self.pandoc_dialog.open,
            self.about,
            self.snapshots.open,
            self.graph.open,
            self.stats.open,
            self.terminal.open,
            self.settings.open,
            self.workspace_dialog,
            self.exit_dialog,
            self.code_delete_confirm.is_some(),
            self.table_delete_confirm.is_some(),
            self.ctx_menu.is_some(),
            self.rename_dialog.is_some(),
            self.delete_confirm.is_some(),
            self.new_dialog.is_some(),
        ]
    }

    /// 工具条点击落地后恢复编辑区焦点。
    ///
    /// egui 会把点击非编辑控件解释成「键盘焦点离开 TextEdit」：光标停止闪烁，
    /// 而且 `view.rs` 在拿不到 `cursor_range` 时会把行尾误当成新光标写回。
    /// 只要这次点击没有打开会抢焦点的弹窗、也没有命令自己指定新焦点，
    /// 就通过 `focus_req` 让下一帧的活动块 TextEdit 重新拿到焦点。
    fn restore_editor_focus(&mut self, clicked: bool, surfaces_before: [bool; 22]) {
        if clicked && self.focus_surfaces() == surfaces_before && self.editor.focus_req.is_none() {
            self.editor.focus_req = Some(self.editor.active);
        }
    }

    /// 菜单栏下方的格式工具条。
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.style_mut().interaction.selectable_labels = false;
        let mut chosen: Option<Command> = None;
        let mut chosen_tpl: Option<&'static str> = None;
        // 没有业务的占位按钮（当前只有「工具」页两个比对入口）也要算一次
        // 工具条点击，好在帧末把编辑区焦点还回去。
        let mut placeholder_clicked = false;
        // 上半区（选项卡 / 撤销重做 / 折叠）不走 Command，单独记一次点击；
        // 下半区所有盒子都会写 chosen 或 chosen_tpl，帧末统一判断。
        let mut upper_clicked = false;
        let surfaces_before = self.focus_surfaces();
        let width = ui.available_width();
        let top_y = ui.cursor().min.y;

        // 上半 0.7 cm：功能区选项卡。选中的字加粗并在底部画一条强调线。
        ui.allocate_ui_with_layout(
            egui::vec2(width, TOOLBAR_RESERVED_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                // 选项卡行只留选项卡本身：之前的撤销/重做 + 文件/输出/导航快捷图标
                // 已按用户要求从工具栏移除（功能仍走快捷键与菜单），这里恢复整行居中。
                // 关掉 item_spacing 让居中公式与实际占用一致。
                ui.spacing_mut().item_spacing.x = 0.0;
                let tabs_total = 6.0 * 52.0;
                ui.add_space(((width - tabs_total) * 0.5).max(0.0));
                for (label, tab) in [
                    ("开始", ToolbarTab::Start),
                    ("插入", ToolbarTab::Insert),
                    ("高级", ToolbarTab::Advanced),
                    ("视图", ToolbarTab::View),
                    ("工具", ToolbarTab::Tools),
                    ("AI", ToolbarTab::AI),
                ] {
                    let active = self.toolbar_tab == tab;
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(52.0, TOOLBAR_RESERVED_HEIGHT),
                        egui::Sense::click(),
                    );
                    let color = if active {
                        self.theme.accent
                    } else {
                        self.theme.dim
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(if active { 13.0 } else { 12.0 }),
                        color,
                    );
                    if active {
                        ui.painter().line_segment(
                            [
                                egui::pos2(rect.left() + 4.0, rect.bottom() - 2.0),
                                egui::pos2(rect.right() - 4.0, rect.bottom() - 2.0),
                            ],
                            egui::Stroke::new(2.0, self.theme.accent),
                        );
                    }
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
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
                    // 常驻一个浅色圆角底，让它是「按钮」而不是飘在选项卡行里的裸线；
                    // 悬停再加深底色并把图标提亮，和标题栏其它小图标同一套反馈。
                    let bg = if resp.hovered() {
                        self.theme.dim.gamma_multiply(0.6)
                    } else {
                        self.theme.dim.gamma_multiply(0.35)
                    };
                    ui.painter()
                        .rect_filled(rect.shrink(3.0), egui::CornerRadius::same(5), bg);
                    toolbar_icon(
                        ui.painter(),
                        rect,
                        if resp.hovered() {
                            self.theme.text
                        } else {
                            self.theme.dim
                        },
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
                        upper_clicked = true;
                    }
                }
            },
        );

        // 选项卡与工具区之间的横线，横跨整条工具条。
        let line_y = top_y + TOOLBAR_RESERVED_HEIGHT;
        let line_rect = ui.clip_rect();
        ui.painter().line_segment(
            [
                egui::pos2(line_rect.left(), line_y),
                egui::pos2(line_rect.right(), line_y),
            ],
            egui::Stroke::new(1.0, self.theme.border),
        );

        // 折叠时只剩选项卡行与这条底部分隔线；撤销/重做在折叠态仍要点得动，
        // 所以先执行上半区收集到的命令再返回，不画下半按钮区。
        if self.toolbar_collapsed {
            let clicked =
                upper_clicked || chosen.is_some() || chosen_tpl.is_some() || placeholder_clicked;
            if let Some(c) = chosen {
                self.execute(c, ctx);
            }
            if let Some(tpl) = chosen_tpl {
                editor::insert_template(&mut self.doc, &mut self.editor, tpl);
            }
            self.restore_editor_focus(clicked, surfaces_before);
            return;
        }

        // 下半 2.5 cm：每个功能占一个 1.5 cm × 1.7 cm 的独立盒子，上图标下文字。
        // 空白选项卡只占高度，不画按钮。
        // 盒子较多时可能超过窗口宽度：25 个 1.5 cm 盒子在 1280 宽窗口放不下。
        // 用横向滚动而不是换行——下半区 2.5 cm 只够放一行 1.7 cm 的盒子。
        ui.allocate_ui_with_layout(
            egui::vec2(width, TOOLBAR_HEIGHT - TOOLBAR_RESERVED_HEIGHT),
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
                                let tools = self.toolbar_tab == ToolbarTab::Tools;
                                // 盒子作为一组居中：横向布局不会替我们做主轴整体居中，
                                // 所以按当前页的盒子数量算好总宽，先在左侧补空；放不下时补空为 0。
                                let count = if start {
                                    17 // 7 标题 + 6 行内格式（含高亮）+ 3 列表 + 引用
                                } else if insert {
                                    16
                                } else if advanced {
                                    9 // 原高级 3 个 + 并入的代码/公式 6 个
                                } else if tools {
                                    6 // PDF / Pandoc / 文档比对 / 英文比对 / YAML Front Matter / 查找和替换
                                } else {
                                    0
                                };
                                if count > 0 {
                                    let spacing = ui.spacing().item_spacing.x;
                                    let total = count as f32 * TOOLBOX_WIDTH
                                        + (count as f32 - 1.0) * spacing;
                                    ui.add_space(((width - total) * 0.5).max(0.0));
                                }

                                if start {
                                    for (icon, label, hover, cmd) in [
                                        (
                                            "paragraph",
                                            "正文段落",
                                            "正文段落 (Cmd/Ctrl+0)",
                                            Command::Paragraph,
                                        ),
                                        ("h1", "一级标题", "一级标题 (Cmd/Ctrl+1)", Command::H1),
                                        ("h2", "二级标题", "二级标题 (Cmd/Ctrl+2)", Command::H2),
                                        ("h3", "三级标题", "三级标题 (Cmd/Ctrl+3)", Command::H3),
                                        ("h4", "四级标题", "四级标题 (Cmd/Ctrl+4)", Command::H4),
                                        ("h5", "五级标题", "五级标题 (Cmd/Ctrl+5)", Command::H5),
                                        ("h6", "六级标题", "六级标题 (Cmd/Ctrl+6)", Command::H6),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }

                                    for (icon, label, hover, cmd) in [
                                        (
                                            "bold",
                                            "加粗",
                                            "加粗 (Cmd/Ctrl+B)：作用于选中文字；无选区时作用于整行",
                                            Command::Bold,
                                        ),
                                        (
                                            "underline",
                                            "下划线",
                                            "下划线 (Cmd/Ctrl+U)",
                                            Command::Underline,
                                        ),
                                        ("italic", "斜体", "斜体 (Cmd/Ctrl+I)", Command::Italic),
                                        (
                                            "strike",
                                            "删除线",
                                            "删除线 (Ctrl+Shift+`)",
                                            Command::Strike,
                                        ),
                                        // 与原生菜单「格式 → 高亮」同一动作（`==文字==`）。
                                        (
                                            "highlight",
                                            "高亮",
                                            "高亮 (Cmd/Ctrl+Shift+H)：给选中文字加 ==…== 底色",
                                            Command::Highlight,
                                        ),
                                        (
                                            "line_break",
                                            "换行",
                                            "换行：段落和表格单元格直接断行，标题/引用/列表插入 <br>",
                                            Command::LineBreak,
                                        ),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }

                                    for (icon, label, hover, cmd) in [
                                        (
                                            "list",
                                            "无序列表",
                                            "无序列表 (Cmd/Ctrl+Option+U)",
                                            Command::Bullet,
                                        ),
                                        (
                                            "ordered_list",
                                            "有序列表",
                                            "有序列表 (Cmd/Ctrl+Option+O)",
                                            Command::Ordered,
                                        ),
                                        (
                                            "task_list",
                                            "任务列表",
                                            "任务列表 (Cmd/Ctrl+Option+X)",
                                            Command::Task,
                                        ),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }

                                    // 引用是开关：双击第二击会抵消，直接忽略。
                                    let r = toolbar_box(
                                        ui,
                                        "quote",
                                        "引用",
                                        "引用块 (Cmd/Ctrl+Option+Q)",
                                    );
                                    if r.clicked() && !r.double_clicked() {
                                        chosen = Some(Command::Quote);
                                    }
                                }

                                if insert {
                                    let r = toolbar_box(
                                        ui,
                                        "image",
                                        "图片",
                                        "插入图片 (Cmd+Ctrl+I，macOS)；也可 Cmd/Ctrl+V 粘贴剪贴板图片",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Image);
                                    }
                                    let r = toolbar_box(
                                        ui,
                                        "link",
                                        "超链接",
                                        "插入超链接 (Cmd/Ctrl+K)",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Link);
                                    }
                                    let r = toolbar_box(
                                        ui,
                                        "anchor",
                                        "锚点",
                                        "插入锚点：跳到本文或其它文件的某个标题（生成通用 Markdown 链接)",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Anchor);
                                    }
                                    let r = toolbar_box(
                                        ui,
                                        "video",
                                        "视频",
                                        "插入 B 站视频：预览是播放器卡片，导出 HTML 后可直接播放",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Video);
                                    }
                                    let r = toolbar_box(
                                        ui,
                                        "file",
                                        "文件",
                                        "插入文件（PDF/Word/Excel…）：可选本地文件或粘贴远程链接，预览是附件卡片",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Attachment);
                                    }

                                    let r = toolbar_box(
                                        ui,
                                        "mermaid",
                                        "Mermaid",
                                        "插入 Mermaid 图表模板",
                                    );
                                    egui::Popup::menu(&r).show(|ui| {
                                        egui::ScrollArea::vertical().max_height(460.0).show(
                                            ui,
                                            |ui| {
                                                for (label, template) in MERMAID_TEMPLATES {
                                                    if ui.button(*label).clicked() {
                                                        chosen_tpl = Some(*template);
                                                        ui.close();
                                                    }
                                                }
                                            },
                                        );
                                    });
                                }

                                // 原「插入」下拉里的七项全部展开，只放在「插入」选项卡里。
                                if insert {
                                    for (icon, label, hover, cmd) in [
                                        (
                                            "table",
                                            "表格",
                                            "插入表格 (Cmd/Ctrl+Option+T)",
                                            Command::Table,
                                        ),
                                        (
                                            "rule",
                                            "分隔线",
                                            "插入分隔线 (Cmd/Ctrl+Option+-)",
                                            Command::Rule,
                                        ),
                                        (
                                            "warning",
                                            "警告",
                                            "插入警告框：`> [!WARNING]` 引用块，预览为蓝色信息圈 + 左色条",
                                            Command::WarningBox,
                                        ),
                                        (
                                            "tip",
                                            "提示",
                                            "插入提示框：`> [!TIP]` 引用块，预览为绿色灯泡 + 左色条",
                                            Command::TipBox,
                                        ),
                                        (
                                            "chart",
                                            "图表",
                                            "插入 Mermaid 图表模板",
                                            Command::Mermaid,
                                        ),
                                        (
                                            "flowchart",
                                            "流程图",
                                            "插入流程图模板",
                                            Command::Flowchart,
                                        ),
                                        ("footnote", "脚注", "插入脚注", Command::Footnote),
                                        ("toc", "目录", "插入目录 [TOC]", Command::Toc),
                                        (
                                            "upload",
                                            "上传图片",
                                            "上传本地图片并插入",
                                            Command::UploadImages,
                                        ),
                                        (
                                            "html",
                                            "HTML 内嵌",
                                            "插入 HTML 内嵌：span 改颜色字号、div 做背景提示框、hr 分割线、br 换行",
                                            Command::HtmlEmbed,
                                        ),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                }

                                // 「工具」页：PDF 导出、Pandoc 导出，以及两个比对占位入口。
                                if tools {
                                    let r = toolbar_box(
                                        ui,
                                        "pdf",
                                        "PDF 导出",
                                        "把当前文档打印成 PDF（自动检测 Chrome / Edge）",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::ExportPdf);
                                    }

                                    let hover = "选择导出格式与保存位置（Word / PPT / HTML / PDF 等）";
                                    let r = toolbar_box(ui, "pandoc", "Pandoc 导出", hover);
                                    if r.clicked() {
                                        chosen = Some(Command::ExportWithPandoc);
                                    }

                                    // 比对业务还没接进来：只保留按钮外观，点击不执行任何命令。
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

                                    let r = toolbar_box(
                                        ui,
                                        "code",
                                        "YFM",
                                        "YAML Front Matter：在文档开头插入 --- 围栏",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::FrontMatter);
                                    }

                                    // 「查找和替换」从「开始」页迁到这里：它是文档级操作，
                                    // 和导出 / 比对 / Front Matter 一样属于「工具」范畴。
                                    let r = toolbar_box(
                                        ui,
                                        "search",
                                        "查找和替换",
                                        "查找和替换 (Cmd/Ctrl+F；替换 Ctrl+H)",
                                    );
                                    if r.clicked() {
                                        chosen = Some(Command::Find);
                                    }
                                }

                                // 「高级」页：原快照 / 关系图 / 统计 3 个，加上从已隐藏的
                                // 「代码和公式」页迁来的 6 个（行内/块公式、公式代码块、
                                // 行内/块代码、代码组），共 9 个盒子。
                                if advanced {
                                    for (icon, label, cmd) in [
                                        ("snapshot", "快照", Command::Snapshot),
                                        ("graph", "关系图", Command::Graph),
                                        ("stats", "统计", Command::Stats),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, label);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                    for (icon, label, hover, cmd) in [
                                        (
                                            "formula",
                                            "行内公式",
                                            "插入行内公式 $...$",
                                            Command::InlineMath,
                                        ),
                                        (
                                            "formula",
                                            "公式块",
                                            "插入公式块 $$...$$ (Cmd/Ctrl+Option+B)",
                                            Command::Math,
                                        ),
                                        (
                                            "formula",
                                            "代码块公式",
                                            "插入 ```math 公式代码块",
                                            Command::MathCode,
                                        ),
                                        (
                                            "code",
                                            "行内代码",
                                            "插入行内代码 `...` (Cmd/Ctrl+Shift+`)",
                                            Command::Code,
                                        ),
                                        (
                                            "code",
                                            "代码块",
                                            "插入代码块 ``` (Cmd/Ctrl+Option+C)",
                                            Command::CodeBlock,
                                        ),
                                        (
                                            "code",
                                            "代码组",
                                            "插入多语言代码组",
                                            Command::CodeGroup,
                                        ),
                                    ] {
                                        let r = toolbar_box(ui, icon, label, hover);
                                        if r.clicked() {
                                            chosen = Some(cmd);
                                        }
                                    }
                                }
                            },
                        );
                    });
            },
        );
        let clicked =
            upper_clicked || chosen.is_some() || chosen_tpl.is_some() || placeholder_clicked;
        if let Some(c) = chosen {
            self.execute(c, ctx);
        }
        if let Some(tpl) = chosen_tpl {
            editor::insert_template(&mut self.doc, &mut self.editor, tpl);
        }
        self.restore_editor_focus(clicked, surfaces_before);
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().interaction.selectable_labels = false;
        if self.config.show_sidebar_header {
            ui.horizontal(|ui| {
                // 只显示当前页签名（文件 / 大纲），切换入口在底部状态栏。
                let name = match self.side_tab {
                    SideTab::Files => "文件",
                    SideTab::Outline => "大纲",
                };
                ui.label(RichText::new(name).small().strong().color(self.theme.text));
                // 大纲页签：一键展开 / 折叠全部
                if self.side_tab == SideTab::Outline {
                    if ui.small_button("展开").clicked() {
                        self.outline_folded.clear();
                    }
                    if ui
                        .small_button("折叠")
                        .on_hover_text("折叠所有含小节的标题")
                        .clicked()
                    {
                        for (i, item) in self.outline.iter().enumerate() {
                            if self
                                .outline
                                .get(i + 1)
                                .is_some_and(|n| n.level > item.level)
                            {
                                self.outline_folded.insert(i);
                            }
                        }
                    }
                }
            });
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
                sidebar::outline_panel(
                    ui,
                    &self.outline,
                    &self.theme,
                    &mut actions,
                    &self.outline_folded,
                    &mut fold_toggles,
                );
                for i in fold_toggles {
                    if !self.outline_folded.insert(i) {
                        self.outline_folded.remove(&i);
                    }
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
            }
        }
    }

    pub(super) fn statusbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.style_mut().interaction.selectable_labels = false;
        ui.style_mut().spacing.item_spacing.x = 4.0;
        let st = self.stats_cache.clone();
        let mut chosen: Option<Command> = None;
        ui.horizontal(|ui| {
            // 状态栏入口：点「文件」显示文件树，点「大纲」显示大纲。
            let files_on = self.config.show_sidebar && self.side_tab == SideTab::Files;
            let files_txt = if files_on {
                RichText::new("文件").strong().color(self.theme.accent)
            } else {
                RichText::new("文件").color(self.theme.dim)
            };
            if ui
                .selectable_label(files_on, files_txt)
                .on_hover_cursor(egui::CursorIcon::Default)
                .clicked()
            {
                let (show, tab, show_outline) =
                    sidebar_click(self.config.show_sidebar, self.side_tab, SideTab::Files);
                self.config.show_sidebar = show;
                self.side_tab = tab;
                self.config.show_outline = show_outline;
                self.config.save();
            }

            let outline_on = self.config.show_sidebar && self.side_tab == SideTab::Outline;
            let outline_txt = if outline_on {
                RichText::new("大纲").strong().color(self.theme.accent)
            } else {
                RichText::new("大纲").color(self.theme.dim)
            };
            if ui
                .selectable_label(outline_on, outline_txt)
                .on_hover_cursor(egui::CursorIcon::Default)
                .clicked()
            {
                let (show, tab, show_outline) =
                    sidebar_click(self.config.show_sidebar, self.side_tab, SideTab::Outline);
                self.config.show_sidebar = show;
                self.side_tab = tab;
                self.config.show_outline = show_outline;
                self.config.save();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} 字 · {} 字符 · {} 行 · 约 {} 分钟",
                        st.words, st.chars, st.lines, st.reading_min
                    ))
                    .color(self.theme.dim),
                );
                if self.pandoc.is_busy() || self.pdf.is_busy() {
                    ui.spinner();
                }
                if !self.status.is_empty() {
                    ui.label(RichText::new(&self.status).color(self.theme.accent));
                }
                if self.doc.dirty {
                    ui.label(RichText::new("未保存").color(Color32::from_rgb(200, 120, 60)));
                }
                ui.label(
                    RichText::new(format!(
                        "块 {}/{}",
                        self.editor.active + 1,
                        self.doc.blocks.len(),
                    ))
                    .color(self.theme.dim),
                );
                // 主题按钮：显示当前主题，点击在浅色 / 深色之间切换。
                let theme_txt = RichText::new(self.theme.kind.name()).color(self.theme.accent);
                if ui
                    .selectable_label(false, theme_txt)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("点击切换浅色 / 深色主题")
                    .clicked()
                {
                    chosen = Some(Command::ThemeNext);
                }
                ui.separator();
                for (label, active, cmd) in [
                    ("打字机", self.config.typewriter, Command::ToggleTypewriter),
                    ("专注", self.config.focus_mode, Command::ToggleFocus),
                    ("源码", self.config.source_mode, Command::ToggleSource),
                ] {
                    let txt = if active {
                        RichText::new(label).strong().color(self.theme.accent)
                    } else {
                        RichText::new(label).color(self.theme.dim)
                    };
                    if ui
                        .selectable_label(active, txt)
                        .on_hover_cursor(egui::CursorIcon::Default)
                        .clicked()
                    {
                        chosen = Some(cmd);
                    }
                }
            });
        });
        if let Some(c) = chosen {
            self.execute(c, ctx);
        }
    }
}
