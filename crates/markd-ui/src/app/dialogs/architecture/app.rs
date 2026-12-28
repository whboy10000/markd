use super::*;

impl MarkdApp {
    /// 打开架构图编辑器。与思维导图 / Git 图一致，默认就是可拖出主窗口的独立窗口。
    pub(crate) fn open_architecture_dialog(&mut self) {
        let seq = self.architecture_dialog.open_seq.wrapping_add(1);
        let icon_cache = std::mem::take(&mut self.architecture_dialog.icon_cache);
        let recent_colors = std::mem::take(&mut self.architecture_dialog.recent_colors);
        let format_brush = self.architecture_dialog.format_brush.take();
        let shape_tool = self.architecture_dialog.shape_tool;
        let connector_tool = self.architecture_dialog.connector_tool;
        let active_tool = self.architecture_dialog.active_tool;
        let auto_wrap = self.architecture_dialog.auto_wrap;
        let text_auto_size = self.architecture_dialog.text_auto_size;
        let style_preset = self.architecture_dialog.style_preset;
        let insert_kind = self.architecture_dialog.insert_kind.take();
        let insert_text = std::mem::take(&mut self.architecture_dialog.insert_text);
        let insert_template = self.architecture_dialog.insert_template.take();
        let watermark = std::mem::take(&mut self.architecture_dialog.watermark);
        let (size_view_unit, size_view_precision, size_remember) =
            if self.architecture_dialog.size_remember {
                (
                    self.architecture_dialog.size_view_unit,
                    self.architecture_dialog.size_view_precision,
                    true,
                )
            } else {
                (0, 1, false)
            };
        let size_lock_aspect = self.architecture_dialog.size_lock_aspect;
        let library_width = {
            let w = self.architecture_dialog.library_width;
            if w <= 0.0 {
                ARCH_LIB_W
            } else {
                w.clamp(ARCH_LIB_W_MIN, ARCH_LIB_W_MAX)
            }
        };
        self.architecture_dialog = ArchitectureDialog {
            icon_cache,
            recent_colors,
            recent_fonts: Vec::new(),
            default_font_family: "阿里巴巴普惠体".to_string(),
            format_brush,
            shape_tool,
            connector_tool,
            active_tool,
            auto_wrap,
            text_auto_size,
            style_preset,
            insert_kind,
            insert_text,
            insert_template,
            watermark,
            timeline_dialog: None,
            comment_dialog: None,
            annotation_dialog: None,
            vertical_text_dialog: None,
            replace_color_dialog: None,
            theme_category: 0,
            vector_text_dialog: None,
            library_force_smart_open: false,
            table_dialog: None,
            template_dialog: false,
            template_state: Default::default(),
            export_dialog: None,
            canvas_size_dialog: false,
            canvas_size_w: 1123.0,
            canvas_size_h: 794.0,
            canvas_watermark_dialog: false,
            canvas_watermark_draft: markd_ui_architecture::CanvasWatermark::default(),
            latex_dialog: None,
            link_dialog: None,
            chart_dialog: None,
            finance_dialog: false,
            map_dialog: None,
            image_notice: None,
            notice_seen: None,
            notice_at: None,
            image_menu_open: false,
            image_task: None,
            image_upload_task: None,
            size_view_unit,
            size_view_precision,
            size_remember,
            size_lock_aspect,
            open: true,
            detached: true,
            open_seq: seq,
            graph: markd_ui_architecture::ArchitectureGraph::new(),
            canvas: markd_ui_architecture::ArchitectureCanvas::default(),
            ribbon_tab: 0,
            drawer_open: false,
            target_block: None,
            mermaid_text: String::new(),
            drag_preset: None,
            library_open: false,
            library_width,
        };
    }

    /// 编辑文档里已有的 architecture 块：把 @node/@edge 还原成 SlotMap 图。
    pub(crate) fn open_architecture_dialog_for(&mut self, idx: usize) {
        let Some(crate::ast::Block::Diagram { kind, code, .. }) = self.doc.blocks.get(idx) else {
            return;
        };
        if *kind != crate::ast::DiagramKind::Architecture {
            return;
        }
        let code = code.clone();
        let graph = markd_ui_architecture::ArchitectureGraph::from_source(&code);
        let mermaid_text = graph.to_mermaid();
        let seq = self.architecture_dialog.open_seq.wrapping_add(1);
        let icon_cache = std::mem::take(&mut self.architecture_dialog.icon_cache);
        let recent_colors = std::mem::take(&mut self.architecture_dialog.recent_colors);
        let format_brush = self.architecture_dialog.format_brush.take();
        let shape_tool = self.architecture_dialog.shape_tool;
        let connector_tool = self.architecture_dialog.connector_tool;
        let active_tool = self.architecture_dialog.active_tool;
        let auto_wrap = self.architecture_dialog.auto_wrap;
        let text_auto_size = self.architecture_dialog.text_auto_size;
        let style_preset = self.architecture_dialog.style_preset;
        let insert_kind = self.architecture_dialog.insert_kind.take();
        let insert_text = std::mem::take(&mut self.architecture_dialog.insert_text);
        let insert_template = self.architecture_dialog.insert_template.take();
        let watermark = std::mem::take(&mut self.architecture_dialog.watermark);
        let (size_view_unit, size_view_precision, size_remember) =
            if self.architecture_dialog.size_remember {
                (
                    self.architecture_dialog.size_view_unit,
                    self.architecture_dialog.size_view_precision,
                    true,
                )
            } else {
                (0, 1, false)
            };
        let size_lock_aspect = self.architecture_dialog.size_lock_aspect;
        let library_width = {
            let w = self.architecture_dialog.library_width;
            if w <= 0.0 {
                ARCH_LIB_W
            } else {
                w.clamp(ARCH_LIB_W_MIN, ARCH_LIB_W_MAX)
            }
        };
        self.architecture_dialog = ArchitectureDialog {
            icon_cache,
            recent_colors,
            recent_fonts: Vec::new(),
            default_font_family: "阿里巴巴普惠体".to_string(),
            format_brush,
            shape_tool,
            connector_tool,
            active_tool,
            auto_wrap,
            text_auto_size,
            style_preset,
            insert_kind,
            insert_text,
            insert_template,
            watermark,
            timeline_dialog: None,
            comment_dialog: None,
            annotation_dialog: None,
            vertical_text_dialog: None,
            replace_color_dialog: None,
            theme_category: 0,
            vector_text_dialog: None,
            library_force_smart_open: false,
            table_dialog: None,
            template_dialog: false,
            template_state: Default::default(),
            export_dialog: None,
            canvas_size_dialog: false,
            canvas_size_w: 1123.0,
            canvas_size_h: 794.0,
            canvas_watermark_dialog: false,
            canvas_watermark_draft: markd_ui_architecture::CanvasWatermark::default(),
            latex_dialog: None,
            link_dialog: None,
            chart_dialog: None,
            finance_dialog: false,
            map_dialog: None,
            image_notice: None,
            notice_seen: None,
            notice_at: None,
            image_menu_open: false,
            image_task: None,
            image_upload_task: None,
            size_view_unit,
            size_view_precision,
            size_remember,
            size_lock_aspect,
            open: true,
            detached: true,
            open_seq: seq,
            graph,
            canvas: markd_ui_architecture::ArchitectureCanvas::default(),
            ribbon_tab: 0,
            drawer_open: false,
            target_block: Some(idx),
            mermaid_text,
            drag_preset: None,
            library_open: false,
            library_width,
        };
    }

    /// 确认：把画布里的节点/边写成 ```architecture 围栏，新建块插入文档，已有块原地替换。
    pub(crate) fn confirm_architecture_dialog(&mut self) {
        let body = self.architecture_dialog.graph.to_source();
        if body.trim().is_empty() {
            self.status = "架构图至少需要一个节点".to_string();
            return;
        }
        let source = format!("```architecture\n{body}\n```");
        if let Some(idx) = self.architecture_dialog.target_block {
            if matches!(
                self.doc.blocks.get(idx),
                Some(crate::ast::Block::Diagram {
                    kind: crate::ast::DiagramKind::Architecture,
                    ..
                })
            ) {
                self.doc.record();
                self.doc.edit_block(idx, &source);
                self.editor.active = idx;
                self.on_changed();
                self.status = "架构图已更新".to_string();
            } else {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                self.on_changed();
                self.status = "原架构图块已经不在了，改为插入新的一块".to_string();
            }
        } else {
            editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
            self.on_changed();
            self.status = "已插入架构图：点右上「编辑」可继续改".to_string();
        }
        self.architecture_dialog.open = false;
    }

    /// 绘制架构图编辑器。
    ///
    /// `detached` 保留为内部/测试开关：测试要看主 ctx 的形状时临时置 false，
    /// 正常入口一律走独立 viewport，和思维导图的打开体验一致。
    pub(crate) fn show_architecture_dialog(&mut self, ctx: &egui::Context) {
        if !self.architecture_dialog.open {
            return;
        }
        let seq = self.architecture_dialog.open_seq;
        let detached = self.architecture_dialog.detached;
        let mut open_flag = self.architecture_dialog.open;
        let mut close_child = false;
        let mut close_self = false;
        let mut confirm_self = false;
        let mut export_status: Option<String> = None;
        let mut open_url: Option<String> = None;
        let pdf_engine = crate::pdf::resolve_engine(&self.config.pdf_browser_path);
        let mut style = markd_ui_architecture::ArchitectureStyle::from_theme(
            self.theme.bg,
            self.theme.panel,
            self.theme.text,
            self.theme.dim,
            self.theme.accent,
            self.theme.border,
            self.theme.kind.is_dark(),
        );
        if let Some(theme) = self
            .architecture_dialog
            .graph
            .theme_id()
            .and_then(markd_ui_architecture::arch_theme_by_id)
        {
            style.apply_theme(theme);
        }
        {
            let d = &mut self.architecture_dialog;
            let mut content = |ui: &mut egui::Ui| {
                let dialog_rect = ui.max_rect();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("架构图").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("✕").size(15.0)).frame(false),
                            )
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            close_self = true;
                        }
                        let confirm_label = if d.target_block.is_some() {
                            "更新架构图"
                        } else {
                            "插入架构图"
                        };
                        if ui.button(confirm_label).clicked() {
                            confirm_self = true;
                        }
                    });
                });
                ui.separator();

                // Ribbon 跨整个窗口：标签居中在上，功能按钮在下。
                // 不用 horizontal_centered：它会吃掉整行可用高度，后面的按钮拿不到高度。
                ui.horizontal(|ui| {
                    let tabs_width = 5.0 * 54.0;
                    ui.add_space((ui.available_width() - tabs_width).max(0.0) * 0.5);
                    for (i, label) in [
                        (0usize, "开始"),
                        (1usize, "插入"),
                        (2usize, "样式"),
                        (3usize, "画布"),
                        (4usize, "导出"),
                    ] {
                        if ui.selectable_label(d.ribbon_tab == i, label).clicked() {
                            d.ribbon_tab = i;
                        }
                    }
                });
                ui.separator();
                d.draw_ribbon(ui, &style, &mut export_status, &self.config);
                ui.separator();

                // 先在外层量一次工作区尺寸：Horizontal 里 available_height 会被前一个子 UI 消耗，
                // 右侧抽屉若在那里再取 available_height 会得到 0，整块都不画。
                let workspace_w = ui.available_width().max(900.0);
                let workspace_h = (ui.available_height() - ARCH_STATUS_H - 6.0).max(420.0);
                let lib_w = if d.library_open {
                    if d.library_width <= 0.0 {
                        ARCH_LIB_W
                    } else {
                        d.library_width.clamp(ARCH_LIB_W_MIN, ARCH_LIB_W_MAX)
                    }
                } else {
                    ARCH_EDGE_W
                };
                let drawer_w = if d.drawer_open {
                    ARCH_DRAWER_W
                } else {
                    ARCH_EDGE_W
                };
                let split_w = if d.library_open {
                    ARCH_LIB_SPLIT_W
                } else {
                    0.0
                };
                let left_w = (workspace_w - lib_w - drawer_w - split_w - 18.0).max(360.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(lib_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if !d.library_open {
                                if ui
                                    .add_sized(
                                        egui::vec2(ARCH_EDGE_W - 4.0, 28.0),
                                        egui::Button::new("›").frame(false),
                                    )
                                    .on_hover_text("展开图形库")
                                    .clicked()
                                {
                                    d.library_open = true;
                                }
                                return;
                            }
                            ui.horizontal(|ui| {
                                ui.strong("图形库");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("‹").on_hover_text("收起图形库").clicked()
                                        {
                                            d.library_open = false;
                                        }
                                    },
                                );
                            });
                            ui.separator();
                            d.draw_shape_library(ui, &style);
                        },
                    );
                    // 图形库与画布之间的可拖动分隔条：左右拖动调整图形库宽度。
                    if d.library_open {
                        let (split_rect, split_resp) = ui.allocate_exact_size(
                            egui::vec2(ARCH_LIB_SPLIT_W, workspace_h),
                            egui::Sense::drag(),
                        );
                        let split_color = if split_resp.hovered() || split_resp.dragged() {
                            style.selection
                        } else {
                            style.line
                        };
                        ui.painter().rect_filled(split_rect, 0.0, split_color);
                        if split_resp.hovered() || split_resp.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }
                        if split_resp.dragged() {
                            let w = if d.library_width <= 0.0 {
                                ARCH_LIB_W
                            } else {
                                d.library_width
                            };
                            d.library_width = (w + split_resp.drag_delta().x)
                                .clamp(ARCH_LIB_W_MIN, ARCH_LIB_W_MAX);
                        }
                    } else {
                        ui.separator();
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(left_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            // 中间大画布：整块剩余区域交给新 crate 的 Canvas。
                            let canvas_w = ui.available_width().max(320.0);
                            let canvas_h = ui.available_height().max(240.0);
                            let (canvas_rect, _) = ui.allocate_exact_size(
                                egui::vec2(canvas_w, canvas_h),
                                egui::Sense::hover(),
                            );
                            let mut canvas_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(canvas_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            d.canvas.ghost = d.drag_preset.map(|item| {
                                markd_ui_architecture::NodeGhost {
                                    shape: item.shape,
                                    glyph: item.glyph,
                                    size: item.size,
                                    style: preset_style(item),
                                }
                            });
                            let canvas_response = d.canvas.show(
                                &mut canvas_ui,
                                &mut d.graph,
                                &style,
                                &mut d.icon_cache,
                            );
                            if canvas_response.open_style_panel {
                                d.ribbon_tab = 2;
                            }
                            if let Some(url) = canvas_response.open_url {
                                open_url = Some(url);
                            }
                            if !d.watermark.trim().is_empty() {
                                canvas_ui.painter().text(
                                    canvas_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &d.watermark,
                                    egui::FontId::proportional(48.0),
                                    egui::Color32::from_gray(150).gamma_multiply(0.55),
                                );
                            }

                        },
                    );

                    ui.separator();

                    // 右侧抽屉：与思维导图右侧样式栏同款，可收起让画布占满。
                    ui.allocate_ui_with_layout(
                        egui::vec2(drawer_w, workspace_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if !d.drawer_open {
                                if ui
                                    .add_sized(
                                        egui::vec2(ARCH_EDGE_W - 4.0, 28.0),
                                        egui::Button::new("‹").frame(false),
                                    )
                                    .on_hover_text("展开快捷功能")
                                    .clicked()
                                {
                                    d.drawer_open = true;
                                }
                                return;
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("architecture_drawer_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.strong("快捷功能");
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("›")
                                                    .on_hover_text("收起快捷功能")
                                                    .clicked()
                                                {
                                                    d.drawer_open = false;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();

                                    match d.ribbon_tab {
                                0 => {
                                    ui.label("模板（替换当前图，可撤销）");
                                    for template in markd_ui_architecture::TemplateKind::all() {
                                        if ui.button(template.label()).clicked() {
                                            d.canvas.apply_template(&mut d.graph, template);
                                        }
                                    }
                                    ui.separator();
                                    ui.label(
                                        egui::RichText::new("连线：从节点圆点拖到另一个节点")
                                            .small()
                                            .weak(),
                                    );
                                    ui.label(
                                        egui::RichText::new("移动：拖节点；平移：拖空白处")
                                            .small()
                                            .weak(),
                                    );
                                }
                                1 => {
                                    ui.label("图形库已移到画布左侧");
                                    if ui.button("展开左侧图形库").clicked() {
                                        d.library_open = true;
                                    }
                                }
                                2 => {
                                    ui.label("样式面板（作用于选中节点）");
                                    let ids: Vec<_> =
                                        d.canvas.selected_nodes.iter().copied().collect();
                                    let first =
                                        ids.first().and_then(|id| d.graph.node(*id)).cloned();
                                    if let Some(node) = first {
                                        let old = node.style;
                                        let mut ov = old.clone();
                                        let mut history_pushed = false;

                                        let mut fill =
                                            ov.fill.unwrap_or_else(|| style.fill(node.shape));
                                        let fill_out = markd_ui_color_picker::color_button_rgba(
                                            ui,
                                            ("arch_style_fill",),
                                            &picker_theme(ui),
                                            &mut fill,
                                        );
                                        if fill_out.changed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.fill = Some(fill);

                                        let mut stroke =
                                            ov.stroke.unwrap_or_else(|| style.stroke(node.shape));
                                        let stroke_out = markd_ui_color_picker::color_button_rgba(
                                            ui,
                                            ("arch_style_stroke",),
                                            &picker_theme(ui),
                                            &mut stroke,
                                        );
                                        if stroke_out.changed && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.stroke = Some(stroke);

                                        let mut radius =
                                            ov.corner_radius.unwrap_or(style.corner_radius);
                                        let response = ui.add(
                                            egui::Slider::new(&mut radius, 0.0..=36.0).text("圆角"),
                                        );
                                        if response.drag_started() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.corner_radius = Some(radius);

                                        let mut shadow = ov.shadow.unwrap_or(style.shadow);
                                        let shadow_out = markd_ui_color_picker::color_button_rgba(
                                            ui,
                                            ("arch_style_shadow",),
                                            &picker_theme(ui),
                                            &mut shadow,
                                        );
                                        if shadow_out.changed && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.shadow = Some(shadow);

                                        let mut font = ov.font_size.unwrap_or(style.font_size);
                                        let response = ui.add(
                                            egui::Slider::new(&mut font, 10.0..=28.0).text("字号"),
                                        );
                                        if response.drag_started() && !history_pushed {
                                            d.canvas.push_history(&d.graph);
                                            history_pushed = true;
                                        }
                                        ov.font_size = Some(font);

                                        if ov != old {
                                            if !history_pushed {
                                                d.canvas.push_history(&d.graph);
                                            }
                                            for id in ids {
                                                if let Some(node) = d.graph.node_mut(id) {
                                                    node.style = ov.clone();
                                                }
                                            }
                                        }
                                    } else {
                                        ui.label(
                                            egui::RichText::new(
                                                "先选中节点，再调填充/描边/圆角/阴影/字号",
                                            )
                                            .small()
                                            .weak(),
                                        );
                                    }

                                    ui.separator();
                                    ui.label("格式刷");
                                    ui.horizontal(|ui| {
                                        if ui.button("取样式").clicked() {
                                            d.canvas.copy_style_from_selection(&d.graph);
                                        }
                                        if ui.button("刷样式").clicked() {
                                            d.canvas.apply_style_brush(&mut d.graph);
                                        }
                                        if ui.button("清样式").clicked() {
                                            d.canvas.clear_node_style(&mut d.graph);
                                        }
                                    });
                                }
                                3 => {
                                    ui.label("画布设置");
                                    ui.label(
                                        egui::RichText::new(
                                            "画布大小 / 背景颜色 / 显示网格 / 网格大小 / 显示跨线 / 显示打印分隔线 / 水印设置 / 风格配色",
                                        )
                                        .small()
                                        .weak(),
                                    );
                                    ui.separator();
                                    if ui.button("画布大小…").clicked() {
                                        d.open_canvas_size_dialog();
                                    }
                                    let mut show_grid = d.canvas.show_grid;
                                    if ui.checkbox(&mut show_grid, "显示网格").changed() {
                                        d.canvas.show_grid = show_grid;
                                    }
                                    let cross_on = !matches!(
                                        d.graph.jump_logic(),
                                        markd_ui_architecture::JumpLogic::None
                                    );
                                    let mut show_cross = cross_on;
                                    if ui.checkbox(&mut show_cross, "显示跨线").changed() {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_jump_logic(if show_cross {
                                            markd_ui_architecture::JumpLogic::Earlier
                                        } else {
                                            markd_ui_architecture::JumpLogic::None
                                        });
                                    }
                                    let mut show_breaks = d.canvas.show_print_breaks;
                                    if ui.checkbox(&mut show_breaks, "显示打印分隔线").changed() {
                                        d.canvas.show_print_breaks = show_breaks;
                                    }
                                    if ui.button("水印设置…").clicked() {
                                        d.open_canvas_watermark_dialog();
                                    }
                                }
                                4 => {
                                    ui.label("文件导出");
                                    let svg = d.graph.to_svg(&style, true);
                                    if ui.button("导出 SVG（内嵌源码）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.svg")
                                            .add_filter("SVG", &["svg"])
                                            .save_file()
                                        {
                                            export_status = Some(match std::fs::write(&path, svg.as_bytes()) {
                                                Ok(()) => format!("已导出 SVG：{}", path.display()),
                                                Err(err) => format!("导出 SVG 失败：{err}"),
                                            });
                                        }
                                    }
                                    if ui.button("导出 PNG（2x）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.png")
                                            .add_filter("PNG", &["png"])
                                            .save_file()
                                        {
                                            let result = markd_ui_architecture::export_png(&svg, 2.0)
                                                .and_then(|bytes| std::fs::write(&path, bytes).ok());
                                            export_status = Some(match result {
                                                Some(()) => format!("已导出 PNG：{}", path.display()),
                                                None => "导出 PNG 失败：无法渲染".to_string(),
                                            });
                                        }
                                    }
                                    if ui.button("导出 PDF").clicked() {
                                        if let Some(engine) = pdf_engine.as_ref() {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .set_file_name("architecture.pdf")
                                                .add_filter("PDF", &["pdf"])
                                                .save_file()
                                            {
                                                let html = format!(
                                                    "<!doctype html><meta charset=\"utf-8\"><style>body{{margin:0}}svg{{display:block}}</style>{svg}"
                                                );
                                                let request = crate::pdf::PdfRequest {
                                                    source: html,
                                                    title: "架构图".to_string(),
                                                    target: path.clone(),
                                                    base_dir: None,
                                                    engine: engine.to_string_lossy().into_owned(),
                                                    options: crate::pdf::PdfOptions::plain(),
                                                };
                                                export_status = Some(
                                                    match crate::pdf::convert(request, || false) {
                                                        Ok(_) => format!("已导出 PDF：{}", path.display()),
                                                        Err(err) => format!("导出 PDF 失败：{err}"),
                                                    },
                                                );
                                            }
                                        } else {
                                            export_status =
                                                Some("未找到 PDF 引擎，请在设置里指定浏览器".to_string());
                                        }
                                    }
                                    if ui.button("导出源码（.md）").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_file_name("architecture.md")
                                            .add_filter("Markdown", &["md"])
                                            .save_file()
                                        {
                                            let source = format!(
                                                "```architecture\n{}\n```\n",
                                                d.graph.to_source()
                                            );
                                            export_status = Some(
                                                match std::fs::write(&path, source.as_bytes()) {
                                                    Ok(()) => format!("已导出源码：{}", path.display()),
                                                    Err(err) => format!("导出源码失败：{err}"),
                                                },
                                            );
                                        }
                                    }

                                    ui.separator();
                                    ui.label("Mermaid 互转");
                                    ui.add_sized(
                                        egui::vec2(190.0, 160.0),
                                        egui::TextEdit::multiline(&mut d.mermaid_text)
                                            .desired_rows(8)
                                            .hint_text("flowchart LR ..."),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.button("从 Mermaid 导入").clicked() {
                                            d.canvas.push_history(&d.graph);
                                            d.graph = markd_ui_architecture::ArchitectureGraph::from_mermaid(
                                                &d.mermaid_text,
                                            );
                                            d.canvas.clear_selection();
                                        }
                                        if ui.button("导出 Mermaid").clicked() {
                                            d.mermaid_text = d.graph.to_mermaid();
                                        }
                                    });
                                }
                                _ => {
                                    ui.label("未知页签");
                                }
                            }

                            ui.separator();
                            ui.label("选中节点");
                            let rename_request = d.canvas.take_rename_request();
                            if let Some(id) = d.canvas.selected {
                                let mut gained_focus = false;
                                if let Some(node) = d.graph.node_mut(id) {
                                    let response = ui.text_edit_singleline(&mut node.text);
                                    gained_focus = response.gained_focus();
                                    if rename_request == Some(id) {
                                        response.request_focus();
                                    }
                                }
                                if gained_focus {
                                    d.canvas.push_history(&d.graph);
                                }

                                if let Some(node) = d.graph.node(id).cloned() {
                                    ui.label("属性面板");
                                    let mut shape = node.shape;
                                    egui::ComboBox::from_label("形状")
                                        .selected_text(shape.label())
                                        .show_ui(ui, |ui| {
                                            for s in markd_ui_architecture::NodeShape::all() {
                                                ui.selectable_value(&mut shape, s, s.label());
                                            }
                                        });
                                    if shape != node.shape {
                                        d.canvas.push_history(&d.graph);
                                        if let Some(n) = d.graph.node_mut(id) {
                                            n.shape = shape;
                                        }
                                    }

                                    // 超链接节点：可在此修改跳转地址（单击画布上的节点即打开）。
                                    if let Some(mut link) = node.link.clone() {
                                        ui.label("链接地址");
                                        let resp = ui.text_edit_singleline(&mut link);
                                        if resp.gained_focus() {
                                            d.canvas.push_history(&d.graph);
                                        }
                                        if resp.changed() {
                                            if let Some(n) = d.graph.node_mut(id) {
                                                n.link = Some(link);
                                            }
                                        }
                                        if ui.button("在浏览器中打开").clicked() {
                                            let url =
                                                markd_ui_architecture::normalize_link_url(
                                                    node.link.as_deref().unwrap_or(""),
                                                );
                                            if !url.is_empty() {
                                                open_url = Some(url);
                                            }
                                        }
                                    }

                                    // 图表节点：显示类型并提供编辑弹窗入口（双击节点同样打开）。
                                    if let Some(chart) = &node.chart {
                                        ui.label("图表");
                                        ui.label(format!("类型：{}", chart.kind.label()));
                                        if ui.button("编辑图表…").clicked() {
                                            d.chart_dialog = Some(
                                                ChartDialogState::from_node(id, chart),
                                            );
                                        }
                                    }

                                    // 智能图形：按类型显示「段数/行数/层数」等数量控件。
                                    if let Some(glyph) = node.glyph
                                        && let Some(mut count) = glyph.smart_count()
                                    {
                                        let label = glyph.smart_count_label();
                                        let changed = ui
                                            .add(
                                                egui::DragValue::new(&mut count)
                                                    .range(2..=12)
                                                    .speed(0.12)
                                                    .prefix(label),
                                            )
                                            .changed();
                                        if changed {
                                            d.canvas.push_history(&d.graph);
                                            if let Some(n) = d.graph.node_mut(id) {
                                                n.glyph = Some(glyph.with_smart_count(count));
                                            }
                                        }
                                    }

                                    let (mut x, mut y) = (node.pos.x, node.pos.y);
                                    let (mut w, mut h) = (node.size.x, node.size.y);
                                    let mut drag_history = false;
                                    ui.horizontal(|ui| {
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut x).speed(1.0).prefix("X "))
                                            .drag_started();
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut y).speed(1.0).prefix("Y "))
                                            .drag_started();
                                    });
                                    ui.horizontal(|ui| {
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut w).speed(1.0).prefix("宽 "))
                                            .drag_started();
                                        drag_history |= ui
                                            .add(egui::DragValue::new(&mut h).speed(1.0).prefix("高 "))
                                            .drag_started();
                                    });
                                    if drag_history {
                                        d.canvas.push_history(&d.graph);
                                    }
                                    if x != node.pos.x
                                        || y != node.pos.y
                                        || w != node.size.x
                                        || h != node.size.y
                                    {
                                        if let Some(n) = d.graph.node_mut(id) {
                                            n.pos = egui::vec2(x, y);
                                            n.size = egui::vec2(w.max(48.0), h.max(32.0));
                                        }
                                    }

                                    ui.horizontal(|ui| {
                                        if ui.button("编辑样式").clicked() {
                                            d.ribbon_tab = 2;
                                        }
                                        if ui.button("复制节点").clicked() {
                                            if d.canvas.copy_selection(&d.graph) {
                                                let text = d.canvas.selected_text(&d.graph);
                                                markd_ui_architecture::copy_text_to_system(
                                                    ui.ctx(), &text,
                                                );
                                            }
                                        }
                                    });
                                }
                                if ui.button("删除选中").clicked() {
                                    d.canvas.delete_selected_node(&mut d.graph);
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("点画布上的节点后可改名或删除")
                                        .small()
                                        .weak(),
                                );
                            }

                            ui.separator();
                            ui.label("多选排版");
                            let selected_ids: Vec<_> =
                                d.canvas.selected_nodes.iter().copied().collect();
                            ui.horizontal(|ui| {
                                for (label, mode) in [
                                    ("左对齐", markd_ui_architecture::AlignMode::Left),
                                    ("居中对齐", markd_ui_architecture::AlignMode::CenterX),
                                    ("右对齐", markd_ui_architecture::AlignMode::Right),
                                    ("顶对齐", markd_ui_architecture::AlignMode::Top),
                                    ("垂直居中", markd_ui_architecture::AlignMode::CenterY),
                                    ("底对齐", markd_ui_architecture::AlignMode::Bottom),
                                ] {
                                    if ui
                                        .add_enabled(
                                            selected_ids.len() >= 2,
                                            egui::Button::new(label),
                                        )
                                        .clicked()
                                    {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.align_nodes(&selected_ids, mode);
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        selected_ids.len() >= 3,
                                        egui::Button::new("水平等距"),
                                    )
                                    .clicked()
                                {
                                    d.canvas.push_history(&d.graph);
                                    d.graph.distribute_nodes(&selected_ids, true);
                                }
                                if ui
                                    .add_enabled(
                                        selected_ids.len() >= 3,
                                        egui::Button::new("垂直等距"),
                                    )
                                    .clicked()
                                {
                                    d.canvas.push_history(&d.graph);
                                    d.graph.distribute_nodes(&selected_ids, false);
                                }
                            });

                            ui.separator();
                            ui.label("选中连线");
                            let edge_pair = d.canvas.selected_edge.as_ref().map(|e| (e.from, e.to));
                            if let Some((from, to)) = edge_pair {
                                if let Some(mut edge) = d
                                    .graph
                                    .edges()
                                    .iter()
                                    .find(|e| e.from == from && e.to == to)
                                    .cloned()
                                {
                                    let mut style = edge.style;
                                    egui::ComboBox::from_label("走线")
                                        .selected_text(style.label())
                                        .show_ui(ui, |ui| {
                                            for s in markd_ui_architecture::EdgeStyle::all() {
                                                ui.selectable_value(&mut style, s, s.label());
                                            }
                                        });
                                    if style != edge.style {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_style(from, to, style);
                                        edge.style = style;
                                    }

                                    let mut arrow = edge.arrow;
                                    egui::ComboBox::from_label("箭头")
                                        .selected_text(arrow.label())
                                        .show_ui(ui, |ui| {
                                            for a in markd_ui_architecture::ArrowEnd::all() {
                                                ui.selectable_value(&mut arrow, a, a.label());
                                            }
                                        });
                                    if arrow != edge.arrow {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_arrow(from, to, arrow);
                                        edge.arrow = arrow;
                                    }

                                    let mut avoid = edge.avoid_obstacles;
                                    if ui.checkbox(&mut avoid, "自动绕开节点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.set_edge_avoid_obstacles(from, to, avoid);
                                        edge.avoid_obstacles = avoid;
                                    }

                                    let before_label = edge.label.clone();
                                    let mut label_gained_focus = false;
                                    ui.horizontal(|ui| {
                                        ui.label("标签");
                                        label_gained_focus =
                                            ui.text_edit_singleline(&mut edge.label).gained_focus();
                                    });
                                    if label_gained_focus {
                                        d.canvas.push_history(&d.graph);
                                    }
                                    if edge.label != before_label {
                                        d.graph.set_edge_label(from, to, edge.label.clone());
                                    }
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("加拐点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        let mid = d
                                            .graph
                                            .edges()
                                            .iter()
                                            .find(|e| e.from == from && e.to == to)
                                            .and_then(|e| {
                                                markd_ui_architecture::edge_route(&d.graph, e)
                                            })
                                            .map(|r| {
                                                markd_ui_architecture::route_midpoint(&r).to_vec2()
                                            });
                                        if let Some(mid) = mid {
                                            d.graph.add_waypoint(from, to, mid);
                                        }
                                    }
                                    if ui.button("清拐点").clicked() {
                                        d.canvas.push_history(&d.graph);
                                        d.graph.clear_waypoints(from, to);
                                    }
                                });
                            } else {
                                ui.label("点画布上的连线后可改样式、标签与拐点");
                            }
                            let has_edge = d.canvas.selected_edge.is_some();
                                    if ui
                                        .add_enabled(has_edge, egui::Button::new("删除选中连线"))
                                        .clicked()
                                    {
                                        d.canvas.delete_selected_edge(&mut d.graph);
                                    }
                                });
                        },
                    );
                });

                ui.separator();
                d.draw_status_bar(ui);

                // 图标从侧栏拖出，松手时按画布世界坐标落点；落在抽屉上则取消。
                if let Some(item) = d.drag_preset {
                    let released = ui.ctx().input(|i| i.pointer.primary_released());
                    if released {
                        let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
                        if let (Some(rect), Some(p)) = (d.canvas.last_rect, pointer) {
                            if rect.contains(p) {
                                let world = d.canvas.screen_to_world(rect.min, p);
                                d.canvas.note_drop(p, ui.ctx().input(|i| i.time));
                                if let Some(name) = item.bpmn {
                                    d.canvas.add_bpmn_preset_at(
                                        &mut d.graph,
                                        world,
                                        item.text,
                                        item.shape,
                                        item.size,
                                        preset_style(item),
                                        name,
                                    );
                                } else if let Some(name) = item.dataviz {
                                    d.canvas.add_dataviz_preset_at(
                                        &mut d.graph,
                                        world,
                                        item.text,
                                        item.shape,
                                        item.size,
                                        preset_style(item),
                                        name,
                                    );
                                } else {
                                    d.canvas.add_preset_at(
                                        &mut d.graph,
                                        world,
                                        item.text,
                                        item.shape,
                                        item.size,
                                        preset_style(item),
                                        item.glyph,
                                    );
                                }
                            }
                        }
                        d.drag_preset = None;
                        d.canvas.ghost = None;
                    }
                }
                // 拖拽浮层：跨侧栏与画布显示"拎起"的缓动预览，营造拖到画布的过程感。
                d.draw_drag_overlay(ui.ctx());
                d.draw_insert_modal(ui.ctx());
                d.draw_table_modal(ui.ctx());
                d.draw_template_modal(ui.ctx());
                if let Some(id) = d.canvas.take_formula_edit_request() {
                    d.open_formula_editor(id);
                }
                d.draw_latex_modal(ui.ctx());
                d.draw_link_modal(ui.ctx());
                if let Some(id) = d.canvas.take_chart_edit_request() {
                    d.open_chart_editor(id);
                }
                d.draw_chart_modal(ui.ctx(), &style);
                d.draw_finance_modal(ui.ctx(), &style);
                if let Some(id) = d.canvas.take_map_edit_request() {
                    d.open_map_editor(id);
                }
                d.draw_map_modal(ui.ctx(), &style);
                d.draw_timeline_modal(ui.ctx());
                d.draw_vector_text_modal(ui.ctx());
                d.draw_comment_modal(ui.ctx());
                d.draw_annotation_modal(ui.ctx());
                d.draw_vertical_text_modal(ui.ctx());
                d.draw_replace_color_modal(ui.ctx(), &style);
                d.draw_canvas_size_modal(ui.ctx());
                d.draw_canvas_watermark_modal(ui.ctx());
                d.draw_export_modal(ui.ctx(), &style, pdf_engine.as_deref(), &mut export_status);
                // 模板应用、导出完成、快捷操作等提示统一走底部轻提示，1.5 秒自动消失。
                d.draw_notice_toast(ui.ctx(), dialog_rect);
            };

            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_architecture_viewport");
                let builder = egui::ViewportBuilder::default()
                    .with_title("架构图")
                    .with_inner_size([1100.0, 680.0])
                    .with_min_inner_size([860.0, 520.0])
                    .with_resizable(true);
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    let info = vctx.input(|i| i.viewport().clone());
                    // 子 viewport 的关闭请求必须从 vctx 读；从主 ctx 读会把主窗口关闭误判到这里。
                    if info.close_requested() {
                        close_child = true;
                        return;
                    }
                    // 原生子窗口默认清屏色是黑的，先铺一层底色避免边缘黑边。
                    let bg = vctx.style().visuals.window_fill;
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        bg,
                    );
                    egui::CentralPanel::default().show(vctx, |ui| content(ui));
                });
            } else {
                egui::Window::new("架构图")
                    .id(egui::Id::NULL.with("markd_architecture").with(seq))
                    .open(&mut open_flag)
                    .default_size(egui::vec2(1100.0, 680.0))
                    .min_size(egui::vec2(860.0, 520.0))
                    .resizable(true)
                    .collapsible(false)
                    .show(ctx, |ui| content(ui));
                close_self = !open_flag;
            }
        }
        if let Some(url) = open_url {
            // 与正文里的链接同口径：http(s)/mailto 交给系统默认浏览器，状态栏给出反馈。
            self.open_link(&url);
        }
        if let Some(msg) = export_status {
            self.status = msg;
        }
        if confirm_self {
            self.confirm_architecture_dialog();
        }
        if close_child || close_self {
            self.architecture_dialog.open = false;
            self.architecture_dialog.detached = false;
        }
    }
}
