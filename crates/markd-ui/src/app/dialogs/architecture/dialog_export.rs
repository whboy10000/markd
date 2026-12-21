use super::*;
use markd_ui_architecture::{
    ArchitectureCanvas, ArchitectureGraph, ArchitectureStyle, HtmlExportOptions, ImageFormat,
    ImageOptions, OfficeExportOptions, SvgExportOptions,
};

/// 导出功能区里的 11 个导出类型（与截图一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExportKind {
    Png,
    Jpg,
    Pos,
    Visio,
    Word,
    Ppt,
    Html,
    Pdf,
    Svg,
    Selection,
    HdPng,
}

impl ExportKind {
    pub(crate) const ALL: [ExportKind; 11] = [
        ExportKind::Png,
        ExportKind::Jpg,
        ExportKind::Pos,
        ExportKind::Visio,
        ExportKind::Word,
        ExportKind::Ppt,
        ExportKind::Html,
        ExportKind::Pdf,
        ExportKind::Svg,
        ExportKind::Selection,
        ExportKind::HdPng,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            ExportKind::Png => "PNG",
            ExportKind::Jpg => "JPG",
            ExportKind::Pos => "POS文件",
            ExportKind::Visio => "VISIO文件",
            ExportKind::Word => "Word (.docx)",
            ExportKind::Ppt => "PPT (.pptx)",
            ExportKind::Html => "HTML",
            ExportKind::Pdf => "高清PDF",
            ExportKind::Svg => "SVG",
            ExportKind::Selection => "导出所选图形",
            ExportKind::HdPng => "高清PNG",
        }
    }

    pub(crate) fn glyph(self) -> &'static str {
        match self {
            ExportKind::Png | ExportKind::Jpg => "exp-image",
            ExportKind::Pos => "exp-pos",
            ExportKind::Visio => "exp-visio",
            ExportKind::Word => "exp-word",
            ExportKind::Ppt => "exp-ppt",
            ExportKind::Html => "exp-html",
            ExportKind::Pdf => "exp-pdf",
            ExportKind::Svg => "exp-svg",
            ExportKind::Selection => "exp-selection",
            ExportKind::HdPng => "exp-hd-image",
        }
    }

    fn default_file_name(self, selection_is_svg: bool) -> &'static str {
        match self {
            ExportKind::Png => "architecture.png",
            ExportKind::Jpg => "architecture.jpg",
            ExportKind::Pos => "architecture.pos",
            ExportKind::Visio => "architecture.vsdx",
            ExportKind::Word => "architecture.docx",
            ExportKind::Ppt => "architecture.pptx",
            ExportKind::Html => "architecture.html",
            ExportKind::Pdf => "architecture.pdf",
            ExportKind::Svg => "architecture.svg",
            ExportKind::Selection => {
                if selection_is_svg {
                    "selection.svg"
                } else {
                    "selection.png"
                }
            }
            ExportKind::HdPng => "architecture-hd.png",
        }
    }

    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            ExportKind::Png | ExportKind::HdPng => ("PNG", &["png"]),
            ExportKind::Jpg => ("JPG", &["jpg", "jpeg"]),
            ExportKind::Pos => ("POS", &["pos"]),
            ExportKind::Visio => ("Visio", &["vsdx"]),
            ExportKind::Word => ("Word", &["docx"]),
            ExportKind::Ppt => ("PowerPoint", &["pptx"]),
            ExportKind::Html => ("HTML", &["html"]),
            ExportKind::Pdf => ("PDF", &["pdf"]),
            ExportKind::Svg => ("SVG", &["svg"]),
            ExportKind::Selection => ("图形", &["svg", "png"]),
        }
    }
}

/// 导出所选图形的输出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionFormat {
    Svg,
    Png,
}

/// PDF 纸张预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PdfPage {
    Auto,
    A4,
    A3,
    A5,
    B5,
    Letter,
}

impl PdfPage {
    const ALL: [PdfPage; 6] = [
        PdfPage::Auto,
        PdfPage::A4,
        PdfPage::A3,
        PdfPage::A5,
        PdfPage::B5,
        PdfPage::Letter,
    ];

    fn label(self) -> &'static str {
        match self {
            PdfPage::Auto => "自动（随图）",
            PdfPage::A4 => "A4",
            PdfPage::A3 => "A3",
            PdfPage::A5 => "A5",
            PdfPage::B5 => "B5",
            PdfPage::Letter => "Letter",
        }
    }

    /// 纵向纸张尺寸（毫米）。
    fn portrait_mm(self) -> Option<(f32, f32)> {
        match self {
            PdfPage::Auto => None,
            PdfPage::A4 => Some((210.0, 297.0)),
            PdfPage::A3 => Some((297.0, 420.0)),
            PdfPage::A5 => Some((148.0, 210.0)),
            PdfPage::B5 => Some((176.0, 250.0)),
            PdfPage::Letter => Some((215.9, 279.4)),
        }
    }
}

/// 导出配置弹窗的编辑状态。
#[derive(Clone, Debug)]
pub(crate) struct ExportDialogState {
    pub kind: ExportKind,
    pub scale: f32,
    pub quality: u8,
    pub transparent: bool,
    pub padding: f32,
    pub embed_source: bool,
    pub title: String,
    pub page: PdfPage,
    pub landscape: bool,
    pub margin_mm: f32,
    pub selection_format: SelectionFormat,
}

impl ExportDialogState {
    pub(crate) fn for_kind(kind: ExportKind) -> Self {
        let mut state = Self {
            kind,
            scale: 2.0,
            quality: 92,
            transparent: false,
            padding: 24.0,
            embed_source: true,
            title: "架构图".to_string(),
            page: PdfPage::A4,
            landscape: true,
            margin_mm: 10.0,
            selection_format: SelectionFormat::Svg,
        };
        match kind {
            ExportKind::Png | ExportKind::Jpg => state.scale = 2.0,
            ExportKind::HdPng | ExportKind::Word | ExportKind::Ppt | ExportKind::Visio => {
                state.scale = 3.0;
                if kind == ExportKind::Ppt {
                    state.title.clear();
                }
            }
            ExportKind::Svg => state.transparent = false,
            ExportKind::Selection => state.padding = 12.0,
            _ => {}
        }
        state
    }
}

/// 当前画布是否有可导出的选中内容（节点 / 连线 / 分组）。
pub(crate) fn has_export_selection(canvas: &ArchitectureCanvas, graph: &ArchitectureGraph) -> bool {
    if !canvas.selected_nodes.is_empty() || canvas.selected_edge.is_some() {
        return true;
    }
    canvas
        .selected_group
        .and_then(|g| graph.group(g))
        .is_some_and(|g| !g.members.is_empty())
}

/// 把画布当前选中的节点 / 连线 / 分组收集成独立子图。
fn selected_subgraph(graph: &ArchitectureGraph, canvas: &ArchitectureCanvas) -> ArchitectureGraph {
    let mut nodes: Vec<markd_ui_architecture::NodeId> =
        canvas.selected_nodes.iter().copied().collect();
    if let Some(group) = canvas.selected_group.and_then(|g| graph.group(g)) {
        nodes.extend(group.members.iter().copied());
    }
    let mut seen = std::collections::HashSet::new();
    nodes.retain(|id| seen.insert(*id));
    graph.selection_subgraph(&nodes, canvas.selected_edge.as_ref())
}

/// 把 SVG 根元素改成自适应容器尺寸，用于 PDF 打印排版。
fn fit_svg_for_print(svg: &str) -> String {
    let Some(start) = svg.find("<svg") else {
        return svg.to_string();
    };
    let Some(rel_end) = svg[start..].find('>') else {
        return svg.to_string();
    };
    let end = start + rel_end;
    let head = &svg[start..=end];
    let view_box = head
        .find("viewBox=\"")
        .and_then(|i| {
            let rest = &head[i + 9..];
            rest.find('"').map(|j| &rest[..j])
        })
        .unwrap_or("0 0 320 200");
    let new_head = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100%\" height=\"100%\" viewBox=\"{view_box}\" preserveAspectRatio=\"xMidYMid meet\">"
    );
    format!("{}{}", &svg[..start], new_head) + &svg[end + 1..]
}

/// 生成 PDF 用的打印 HTML：固定纸张尺寸、页边距，图按比例居中缩放。
fn build_pdf_html(svg: &str, state: &ExportDialogState) -> String {
    let (w_px, h_px) = markd_ui_architecture::svg_dimensions(svg);
    let margin = state.margin_mm.clamp(0.0, 60.0);
    let (page_w, page_h) = match state.page.portrait_mm() {
        Some((w, h)) => {
            if state.landscape {
                (h, w)
            } else {
                (w, h)
            }
        }
        None => {
            // 自动：按图的逻辑像素换算成毫米（96 DPI）加页边距。
            let mm_w = w_px * 25.4 / 96.0 + margin * 2.0;
            let mm_h = h_px * 25.4 / 96.0 + margin * 2.0;
            (mm_w.max(40.0), mm_h.max(40.0))
        }
    };
    let fitted = fit_svg_for_print(svg);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title><style>@page{{size:{page_w:.2}mm {page_h:.2}mm;margin:0}}html,body{{margin:0;padding:0;background:#fff}}body{{width:{page_w:.2}mm;height:{page_h:.2}mm;box-sizing:border-box;padding:{margin:.2}mm;display:flex;align-items:center;justify-content:center;overflow:hidden}}svg{{display:block}}</style></head><body>{fitted}</body></html>",
        html_escape(state.title.trim())
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 生成导出文件字节并写入用户选择的路径；返回状态文案。
/// 返回 None 表示用户在保存对话框里点了取消。
fn run_export(
    state: &ExportDialogState,
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    canvas: &ArchitectureCanvas,
    pdf_engine: Option<&std::path::Path>,
) -> Option<Result<String, String>> {
    let kind = state.kind;
    let selection_is_svg = matches!(state.selection_format, SelectionFormat::Svg);
    let (filter_name, exts) = kind.filter();
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(kind.default_file_name(selection_is_svg))
        .add_filter(filter_name, exts)
        .save_file()
    else {
        return None;
    };

    let build: Result<Vec<u8>, String> = match kind {
        ExportKind::Png | ExportKind::Jpg | ExportKind::HdPng => {
            let format = if kind == ExportKind::Jpg {
                ImageFormat::Jpeg
            } else {
                ImageFormat::Png
            };
            let opts = ImageOptions {
                scale: state.scale,
                transparent: state.transparent,
                padding: state.padding,
                quality: state.quality,
            };
            markd_ui_architecture::export_image(graph, style, format, &opts)
                .ok_or_else(|| "导出失败：无法渲染图像".to_string())
        }
        ExportKind::Svg => Ok(graph
            .to_svg_with(
                style,
                SvgExportOptions {
                    embed_source: state.embed_source,
                    padding: state.padding,
                    transparent: state.transparent,
                },
            )
            .into_bytes()),
        ExportKind::Html => Ok(markd_ui_architecture::export_html(
            graph,
            style,
            &HtmlExportOptions {
                title: state.title.clone(),
                padding: state.padding,
                embed_source: state.embed_source,
                transparent: state.transparent,
            },
        )
        .into_bytes()),
        ExportKind::Pos => Ok(markd_ui_architecture::export_pos(graph, style).into_bytes()),
        ExportKind::Word | ExportKind::Ppt | ExportKind::Visio => {
            let opts = OfficeExportOptions {
                title: state.title.clone(),
                scale: state.scale,
                padding: state.padding,
            };
            let bytes = match kind {
                ExportKind::Word => markd_ui_architecture::export_docx(graph, style, &opts),
                ExportKind::Ppt => markd_ui_architecture::export_pptx(graph, style, &opts),
                _ => markd_ui_architecture::export_vsdx(graph, style, &opts),
            };
            bytes.ok_or_else(|| "导出失败：无法生成文档".to_string())
        }
        ExportKind::Pdf => {
            let Some(engine) = pdf_engine else {
                return Some(Err(
                    "未找到 PDF 引擎，请在设置里指定浏览器".to_string()
                ));
            };
            let svg = graph.to_svg_with(
                style,
                SvgExportOptions {
                    embed_source: false,
                    padding: state.padding,
                    transparent: false,
                },
            );
            let html = build_pdf_html(&svg, state);
            let title = if state.title.trim().is_empty() {
                "架构图".to_string()
            } else {
                state.title.trim().to_string()
            };
            let request = crate::pdf::PdfRequest {
                source: html,
                title,
                target: path.clone(),
                base_dir: None,
                engine: engine.to_string_lossy().into_owned(),
            };
            return Some(match crate::pdf::convert(request, || false) {
                Ok(_) => Ok(format!("已导出 {}：{}", kind.label(), path.display())),
                Err(err) => Err(format!("导出 PDF 失败：{err}")),
            });
        }
        ExportKind::Selection => {
            let sub = selected_subgraph(graph, canvas);
            if sub.node_count() == 0 {
                return Some(Err("请先选中要导出的图形".to_string()));
            }
            if selection_is_svg {
                Ok(sub
                    .to_svg_with(
                        style,
                        SvgExportOptions {
                            embed_source: false,
                            padding: state.padding,
                            transparent: state.transparent,
                        },
                    )
                    .into_bytes())
            } else {
                let opts = ImageOptions {
                    scale: state.scale,
                    transparent: state.transparent,
                    padding: state.padding,
                    quality: state.quality,
                };
                markd_ui_architecture::export_image(&sub, style, ImageFormat::Png, &opts)
                    .ok_or_else(|| "导出失败：无法渲染所选图形".to_string())
            }
        }
    };

    Some(match build.and_then(|bytes| {
        std::fs::write(&path, bytes).map_err(|err| format!("写入失败：{err}"))
    }) {
        Ok(()) => Ok(format!("已导出 {}：{}", kind.label(), path.display())),
        Err(err) => Err(err),
    })
}

impl ArchitectureDialog {
    /// 点击导出页按钮：打开对应格式的导出配置弹窗。
    pub(crate) fn open_export_dialog(&mut self, kind: ExportKind) {
        self.export_dialog = Some(ExportDialogState::for_kind(kind));
    }

    /// 导出配置弹窗：按格式显示可调属性，确认后选择保存路径并导出。
    pub(crate) fn draw_export_modal(
        &mut self,
        ctx: &egui::Context,
        style: &ArchitectureStyle,
        pdf_engine: Option<&std::path::Path>,
        export_status: &mut Option<String>,
    ) {
        let Some(mut state) = self.export_dialog.take() else {
            return;
        };
        let mut window_open = true;
        let mut confirm = false;
        let mut cancel = false;
        let kind = state.kind;
        let graph_svg = self.graph.to_svg_with(
            style,
            SvgExportOptions {
                embed_source: false,
                padding: state.padding,
                transparent: false,
            },
        );
        let (svg_w, svg_h) = markd_ui_architecture::svg_dimensions(&graph_svg);
        let selection_is_svg = matches!(state.selection_format, SelectionFormat::Svg);
        let selection_count = if kind == ExportKind::Selection {
            selected_subgraph(&self.graph, &self.canvas).node_count()
        } else {
            0
        };

        egui::Window::new(format!("导出 {}", kind.label()))
            .id(egui::Id::NULL.with("markd_architecture_export_modal"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .min_width(400.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("导出属性 · {}", kind.label()))
                        .strong()
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(6.0);

                let scale_row = |ui: &mut egui::Ui, scale: &mut f32| {
                    ui.horizontal(|ui| {
                        ui.label("图片倍率");
                        for (v, label) in [(1.0_f32, "1x"), (2.0, "2x"), (3.0, "3x"), (4.0, "4x")] {
                            if ui.selectable_label((*scale - v).abs() < 0.05, label).clicked() {
                                *scale = v;
                            }
                        }
                    });
                };

                match kind {
                    ExportKind::Png | ExportKind::HdPng | ExportKind::Jpg => {
                        scale_row(ui, &mut state.scale);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label("边距");
                            ui.add(
                                egui::DragValue::new(&mut state.padding)
                                    .range(0.0..=200.0)
                                    .speed(1.0)
                                    .suffix(" px"),
                            );
                        });
                        if kind == ExportKind::Jpg {
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.label("图片质量");
                                ui.add(egui::Slider::new(&mut state.quality, 30..=100));
                            });
                            ui.label(
                                egui::RichText::new("JPG 不支持透明背景，透明区域会铺成白色。")
                                    .small()
                                    .weak(),
                            );
                        } else {
                            ui.add_space(2.0);
                            ui.checkbox(&mut state.transparent, "透明背景");
                        }
                        let px_w = ((svg_w + state.padding * 2.0 - 48.0) * state.scale).max(1.0) as u32;
                        let px_h = ((svg_h + state.padding * 2.0 - 48.0) * state.scale).max(1.0) as u32;
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!("预计输出尺寸：约 {px_w} × {px_h} px"))
                                .small()
                                .weak(),
                        );
                    }
                    ExportKind::Svg => {
                        ui.horizontal(|ui| {
                            ui.label("边距");
                            ui.add(
                                egui::DragValue::new(&mut state.padding)
                                    .range(0.0..=200.0)
                                    .speed(1.0)
                                    .suffix(" px"),
                            );
                        });
                        ui.add_space(2.0);
                        ui.checkbox(&mut state.transparent, "透明背景（不绘制底色）");
                        ui.add_space(2.0);
                        ui.checkbox(&mut state.embed_source, "内嵌 Markdown 源码（可在 Markd 中重新导入）");
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "矢量尺寸：{:.0} × {:.0}",
                                svg_w + state.padding * 2.0,
                                svg_h + state.padding * 2.0
                            ))
                            .small()
                            .weak(),
                        );
                    }
                    ExportKind::Html => {
                        ui.horizontal(|ui| {
                            ui.label("页面标题");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.title)
                                    .hint_text("架构图")
                                    .desired_width(240.0),
                            );
                        });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label("边距");
                            ui.add(
                                egui::DragValue::new(&mut state.padding)
                                    .range(0.0..=200.0)
                                    .speed(1.0)
                                    .suffix(" px"),
                            );
                        });
                        ui.add_space(2.0);
                        ui.checkbox(&mut state.transparent, "透明背景");
                        ui.checkbox(&mut state.embed_source, "内嵌 Markdown 源码");
                    }
                    ExportKind::Pdf => {
                        ui.horizontal(|ui| {
                            ui.label("页面标题");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.title)
                                    .hint_text("架构图")
                                    .desired_width(240.0),
                            );
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("纸张大小");
                            egui::ComboBox::from_id_salt("arch_export_pdf_page")
                                .selected_text(state.page.label())
                                .width(130.0)
                                .show_ui(ui, |ui| {
                                    for page in PdfPage::ALL {
                                        ui.selectable_value(&mut state.page, page, page.label());
                                    }
                                });
                        });
                        ui.add_space(2.0);
                        if state.page != PdfPage::Auto {
                            ui.horizontal(|ui| {
                                ui.label("纸张方向");
                                ui.selectable_value(&mut state.landscape, true, "横向");
                                ui.selectable_value(&mut state.landscape, false, "纵向");
                            });
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label("页边距");
                            ui.add(
                                egui::DragValue::new(&mut state.margin_mm)
                                    .range(0.0..=40.0)
                                    .speed(0.5)
                                    .suffix(" mm"),
                            );
                        });
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(
                                "通过系统/内置浏览器引擎打印为矢量高清 PDF，与画布导出 SVG 一致。",
                            )
                            .small()
                            .weak(),
                        );
                    }
                    ExportKind::Word | ExportKind::Ppt | ExportKind::Visio => {
                        ui.horizontal(|ui| {
                            ui.label("文档标题");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.title)
                                    .hint_text("留空则不添加标题")
                                    .desired_width(240.0),
                            );
                        });
                        ui.add_space(4.0);
                        scale_row(ui, &mut state.scale);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label("边距");
                            ui.add(egui::DragValue::new(&mut state.padding)
                                .range(0.0..=200.0)
                                .speed(1.0)
                                .suffix(" px"));
                        });
                        ui.add_space(2.0);
                        let hint = match kind {
                            ExportKind::Word => "生成 .docx 文档，图片居中置入，可直接在 Word 中继续编辑。",
                            ExportKind::Ppt => "生成单页 .pptx 幻灯片，架构图按比例居中铺满页面。",
                            _ => "生成单页 .vsdx 文档，架构图嵌入页面作为矢量图预览。",
                        };
                        ui.label(egui::RichText::new(hint).small().weak());
                    }
                    ExportKind::Pos => {
                        ui.label(
                            egui::RichText::new(
                                "POS 文件是 Markd 专用格式（.pos），包含架构图源码与 SVG 预览，可完整保留节点、样式与主题。",
                            )
                            .small()
                            .weak(),
                        );
                    }
                    ExportKind::Selection => {
                        ui.label(
                            egui::RichText::new(format!(
                                "当前选中 {selection_count} 个节点（含连线/分组内节点）"
                            ))
                            .small()
                            .weak(),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("导出格式");
                            ui.selectable_value(
                                &mut state.selection_format,
                                SelectionFormat::Svg,
                                "SVG（矢量）",
                            );
                            ui.selectable_value(
                                &mut state.selection_format,
                                SelectionFormat::Png,
                                "PNG（位图）",
                            );
                        });
                        if selection_is_svg {
                            ui.add_space(2.0);
                            ui.checkbox(&mut state.transparent, "透明背景");
                        } else {
                            ui.add_space(2.0);
                            scale_row(ui, &mut state.scale);
                            ui.checkbox(&mut state.transparent, "透明背景");
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label("边距");
                            ui.add(
                                egui::DragValue::new(&mut state.padding)
                                    .range(0.0..=200.0)
                                    .speed(1.0)
                                    .suffix(" px"),
                            );
                            ui.label(
                                egui::RichText::new("（也可以导出为其他格式）").small().weak(),
                            );
                        });
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let enabled = kind != ExportKind::Selection || selection_count > 0;
                        let export_btn = ui.add_enabled(enabled, egui::Button::new("导出"));
                        if export_btn.clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            });

        if confirm {
            state.padding = state.padding.clamp(0.0, 200.0);
            state.margin_mm = state.margin_mm.clamp(0.0, 40.0);
            state.scale = state.scale.clamp(1.0, 4.0);
            match run_export(
                &state,
                &self.graph,
                style,
                &self.canvas,
                pdf_engine,
            ) {
                Some(Ok(msg)) => {
                    *export_status = Some(msg.clone());
                    self.image_notice = Some(msg);
                    self.export_dialog = None;
                }
                Some(Err(err)) => {
                    *export_status = Some(err);
                    self.export_dialog = Some(state);
                }
                None => {
                    // 保存对话框被取消：留在配置弹窗里。
                    self.export_dialog = Some(state);
                }
            }
        } else if cancel || !window_open {
            self.export_dialog = None;
        } else {
            self.export_dialog = Some(state);
        }
    }
}
