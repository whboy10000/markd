//! Mermaid 工作室独立窗口：分类浏览 + V13 配置选项卡 + 实时生成代码。

use super::*;
use crate::mermaid::STUDIO_TITLE;

impl MarkdApp {
    /// 打开 Mermaid 工作室（新建模式，与架构图一致默认使用独立 viewport）。
    pub(crate) fn open_mermaid_dialog(&mut self) {
        self.mermaid_dialog.open_seq = self.mermaid_dialog.open_seq.wrapping_add(1);
        self.mermaid_dialog.open = true;
        self.mermaid_dialog.detached = true;
        self.mermaid_dialog.target_block = None;
        self.mermaid_dialog.studio.editing = false;
    }

    /// 编辑文档里已有的 Mermaid 块：把当前代码载入工作室编辑态。
    pub(crate) fn open_mermaid_dialog_for(&mut self, idx: usize) {
        let Some(crate::ast::Block::Diagram { kind, code, .. }) = self.doc.blocks.get(idx) else {
            return;
        };
        if *kind != crate::ast::DiagramKind::Mermaid {
            return;
        }
        let code = code.clone();
        self.mermaid_dialog.open_seq = self.mermaid_dialog.open_seq.wrapping_add(1);
        self.mermaid_dialog.open = true;
        self.mermaid_dialog.detached = true;
        self.mermaid_dialog.target_block = Some(idx);
        self.mermaid_dialog.studio = crate::mermaid::MermaidStudio::for_edit(&code);
    }

    /// 绘制 Mermaid 工作室。`detached` 保留为内部/测试开关：测试可临时置 false
    /// 在主 ctx 上跑嵌入窗口并检查形状。
    pub(crate) fn show_mermaid_dialog(&mut self, ctx: &egui::Context) {
        if !self.mermaid_dialog.open {
            return;
        }
        let seq = self.mermaid_dialog.open_seq;
        let detached = self.mermaid_dialog.detached;
        let mut open_flag = self.mermaid_dialog.open;
        let mut close_child = false;
        let mut close_self = false;
        let mut insert: Option<String> = None;
        let mut save: Option<String> = None;
        let theme = self.theme.clone();

        {
            let studio = &mut self.mermaid_dialog.studio;
            let icons = &mut self.icons;
            let mut content = |ui: &mut egui::Ui| {
                let resp = studio.show(ui, &theme, icons);
                if resp.close {
                    close_self = true;
                }
                if let Some(tpl) = resp.insert {
                    insert = Some(tpl);
                }
                if let Some(src) = resp.save {
                    save = Some(src);
                }
            };

            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_mermaid_viewport");
                let builder = egui::ViewportBuilder::default()
                    .with_title(STUDIO_TITLE)
                    .with_inner_size([1180.0, 720.0])
                    .with_min_inner_size([920.0, 560.0])
                    .with_resizable(true);
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    let info = vctx.input(|i| i.viewport().clone());
                    // 子 viewport 的关闭请求必须从 vctx 读；从主 ctx 读会把主窗口关闭误判到这里。
                    if info.close_requested() {
                        close_child = true;
                        return;
                    }
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        theme.bg,
                    );
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::new()
                                .fill(theme.bg)
                                .inner_margin(egui::Margin::same(10)),
                        )
                        .show(vctx, |ui| content(ui));
                });
            } else {
                egui::Window::new(STUDIO_TITLE)
                    .id(egui::Id::NULL.with("markd_mermaid").with(seq))
                    .open(&mut open_flag)
                    .default_size(egui::vec2(1180.0, 720.0))
                    .min_size(egui::vec2(920.0, 560.0))
                    .resizable(true)
                    .collapsible(false)
                    .show(ctx, |ui| content(ui));
                close_self |= !open_flag;
            }
        }

        if let Some(tpl) = insert {
            crate::editor::insert_template(&mut self.doc, &mut self.editor, &tpl);
            self.on_changed();
            close_self = true;
        }
        if let Some(src) = save {
            let source = normalize_mermaid_source(&src);
            if let Some(idx) = self.mermaid_dialog.target_block {
                if matches!(
                    self.doc.blocks.get(idx),
                    Some(crate::ast::Block::Diagram {
                        kind: crate::ast::DiagramKind::Mermaid,
                        ..
                    })
                ) {
                    self.doc.record();
                    self.doc.edit_block(idx, &source);
                    self.on_changed();
                    self.status = "Mermaid 图已更新".to_string();
                } else {
                    crate::editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                    self.on_changed();
                    self.status = "原 Mermaid 块已经不在了，改为插入新的一块".to_string();
                }
            } else {
                crate::editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                self.on_changed();
                self.status = "已插入 Mermaid 图".to_string();
            }
            close_self = true;
        }
        if close_child || close_self {
            self.mermaid_dialog.open = false;
            self.mermaid_dialog.detached = false;
            self.mermaid_dialog.target_block = None;
            self.mermaid_dialog.studio.editing = false;
        }
    }
}

/// 编辑窗口保存的源码可能被用户删掉外层围栏；没有围栏时按 mermaid 块补全。
fn normalize_mermaid_source(src: &str) -> String {
    let trimmed = src.trim();
    if trimmed.starts_with("```") {
        trimmed.to_string()
    } else {
        format!("```mermaid\n{}\n```", trimmed.trim_end_matches('\n'))
    }
}
